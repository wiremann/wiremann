pub mod metadata;
use crate::app::AppPaths;
use crate::cacher::CachedTrackSource;
use crate::controller::state::TrackSource;
use crate::controller::state::{Playlist, PlaylistId, PlaylistSource};
use crate::scanner::metadata::ScannedTrack;
use crate::settings::AudioFileType;
use crate::{
    controller::{commands::ScannerCommand, events::ScannerEvent, state::TrackId},
    errors::ScannerError,
};
use crossbeam_channel::{Receiver, Sender, select, tick};
use dashmap::DashMap;
use std::cmp::PartialEq;
use std::collections::BTreeSet;
use std::collections::{HashMap, VecDeque};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tracing::{info, trace};
use uuid::Uuid;
use walkdir::WalkDir;

pub struct Scanner {
    pub tx: Sender<ScannerEvent>,
    pub rx: Receiver<ScannerCommand>,

    state: State,
    queue: VecDeque<(PathBuf, Option<PlaylistId>)>,

    app_paths: AppPaths,

    scan_progress: Arc<ScanProgress>,
    scan_record: ScanRecord,
    file_types: BTreeSet<AudioFileType>,
}

#[derive(PartialEq)]
enum State {
    Idle,
    Scanning,
}

struct ScanProgress {
    discovery_done: AtomicBool,
    total: AtomicUsize,
    processed: AtomicUsize,
    metadata_reads: AtomicUsize,
    metadata_elapsed_us: AtomicUsize,
    started_at: Mutex<Option<Instant>>,
}

type ScanRecord = Arc<DashMap<TrackSource, TrackId>>;

impl Scanner {
    #[must_use]
    pub fn new(
        app_paths: AppPaths,
        file_types: BTreeSet<AudioFileType>,
    ) -> (Self, Sender<ScannerCommand>, Receiver<ScannerEvent>) {
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
        let (event_tx, event_rx) = crossbeam_channel::unbounded();

        let scanner = Scanner {
            tx: event_tx,
            rx: cmd_rx,

            state: State::Idle,
            queue: VecDeque::new(),

            app_paths,

            scan_progress: Arc::new(ScanProgress {
                discovery_done: AtomicBool::new(false),
                total: AtomicUsize::new(0),
                processed: AtomicUsize::new(0),
                metadata_reads: AtomicUsize::new(0),
                metadata_elapsed_us: AtomicUsize::new(0),
                started_at: Mutex::new(None),
            }),
            scan_record: Arc::new(DashMap::new()),
            file_types,
        };

        (scanner, cmd_tx, event_rx)
    }

    #[allow(clippy::missing_errors_doc)]
    pub fn run(&mut self, metadata_workers: usize) -> Result<(), ScannerError> {
        let (worker_tx, worker_rx) = crossbeam_channel::bounded(64);

        self.spawn_metadata_workers(&worker_rx, metadata_workers);

        loop {
            match self.rx.recv()? {
                ScannerCommand::SetFileTypes(file_types) => self.file_types = file_types,
                ScannerCommand::ScanDir(path) => {
                    self.queue.push_back((path, None));

                    if self.state == State::Idle
                        && let Some((path, playlist)) = self.queue.pop_front()
                    {
                        self.state = State::Scanning;
                        self.scan_folder(path, playlist, &worker_tx);
                    }
                }
                ScannerCommand::ScanDirRescan { path, playlist } => {
                    self.queue.push_back((path, Some(playlist)));

                    if self.state == State::Idle
                        && let Some((path, playlist)) = self.queue.pop_front()
                    {
                        self.state = State::Scanning;
                        self.scan_folder(path, playlist, &worker_tx);
                    }
                }
                ScannerCommand::StartNextScan => {
                    self.state = State::Idle;
                    self.write_scan_record();

                    if self.state == State::Idle
                        && let Some((path, playlist)) = self.queue.pop_front()
                    {
                        self.state = State::Scanning;
                        self.scan_folder(path, playlist, &worker_tx);
                    }
                }
                ScannerCommand::ScanTrack(path) => {
                    worker_tx.send((path, None)).ok();
                }
            }
        }
    }

    fn spawn_metadata_workers(
        &self,
        worker_rx: &Receiver<(PathBuf, Option<PlaylistId>)>,
        workers: usize,
    ) {
        let ticker = tick(Duration::from_millis(128));

        for _ in 0..workers {
            let worker_rx = worker_rx.clone();
            let scan_progress = self.scan_progress.clone();
            let tx = self.tx.clone();
            let scan_record = self.scan_record.clone();
            let ticker = ticker.clone();

            std::thread::spawn(move || {
                info!("scanner metadata worker started");
                let mut new: Vec<(ScannedTrack, Option<PlaylistId>)> = Vec::with_capacity(32);
                let mut existing: HashMap<PlaylistId, Vec<TrackId>> = HashMap::with_capacity(32);

                loop {
                    select! {
                        recv(worker_rx) -> job => {
                            if let Ok((path, pid)) = job {
                                let start = std::time::Instant::now();
                                trace!(thread_id = ?std::thread::current().id(), worker = "scanner", "received job {}", path.display());
                                Self::handle_job(
                                    path.as_path(),
                                    pid,
                                    &scan_record,
                                    &scan_progress,
                                    &tx,
                                    &mut existing,
                                    &mut new,
                                );
                                trace!(thread_id = ?std::thread::current().id(), worker = "scanner", elapsed_ms = ?start.elapsed().as_millis(), "finished job {}", path.display());
                            }
                        }

                        recv(ticker) -> _ => {
                            Self::flush_batches(&tx, &mut existing, &mut new);
                        }
                    }
                }
            });
        }
    }

    fn handle_job(
        path: &Path,
        pid: Option<PlaylistId>,
        scan_record: &ScanRecord,
        scan_progress: &ScanProgress,
        tx: &Sender<ScannerEvent>,
        existing: &mut HashMap<PlaylistId, Vec<TrackId>>,
        new: &mut Vec<(ScannedTrack, Option<PlaylistId>)>,
    ) {
        let start = Instant::now();

        let Ok(ts) = TrackSource::generate(path) else {
            scan_progress.processed.fetch_add(1, Ordering::Relaxed);
            trace!(thread_id = ?std::thread::current().id(), worker = "scanner", elapsed_ms = ?start.elapsed().as_millis(), "handle_job early return: invalid TrackSource: {}", path.display());
            return;
        };

        if let Some(entry) = scan_record.get(&ts) {
            if let Some(pid) = pid {
                let batch = existing.entry(pid).or_default();
                batch.push(*entry.value());

                if batch.len() >= 32 {
                    let to_send = std::mem::take(batch);
                    tx.send(ScannerEvent::InsertTracksIntoPlaylist(pid, to_send))
                        .ok();
                }

                scan_progress.processed.fetch_add(1, Ordering::Relaxed);
            } else {
                // Track was already recorded by an earlier scan and there is no
                // playlist to update. It must still count towards `processed`,
                // otherwise `processed` never reaches `total` and the scan never
                // emits ScanFinished.
                scan_progress.processed.fetch_add(1, Ordering::Relaxed);
            }
        } else {
            let read_start = Instant::now();
            if let Ok(track) = metadata::read_metadata(ts.clone()) {
                let id = track.id;
                new.push((track, pid));

                if new.len() >= 32 {
                    let to_send = std::mem::take(new);
                    tx.send(ScannerEvent::UpsertTracks(to_send)).ok();
                }

                scan_record.insert(ts, id);

                scan_progress.metadata_reads.fetch_add(1, Ordering::Relaxed);
                scan_progress
                    .metadata_elapsed_us
                    .fetch_add(read_start.elapsed().as_micros() as usize, Ordering::Relaxed);
            }

            scan_progress.processed.fetch_add(1, Ordering::Relaxed);
        }

        let processed = scan_progress.processed.load(Ordering::Relaxed);
        let total = scan_progress.total.load(Ordering::Relaxed);

        if processed.is_multiple_of(16) || processed == total {
            tx.send(ScannerEvent::Processed { processed, total }).ok();
        }
        if processed == total && scan_progress.discovery_done.load(Ordering::Acquire) {
            let reads = scan_progress.metadata_reads.load(Ordering::Relaxed);
            let meta_us = scan_progress.metadata_elapsed_us.load(Ordering::Relaxed);
            let started = scan_progress.started_at.lock().unwrap();
            info!(
                total,
                processed,
                metadata_reads = reads,
                metadata_total_ms = meta_us / 1000,
                metadata_avg_ms = if reads > 0 {
                    meta_us.checked_div(reads).unwrap_or(0) / 1000
                } else {
                    0
                },
                scan_elapsed_ms = started.map_or(0, |t| t.elapsed().as_millis()),
                "scan complete"
            );
            tx.send(ScannerEvent::ScanFinished).ok();
        }

        trace!(thread_id = ?std::thread::current().id(), worker = "scanner", elapsed_ms = ?start.elapsed().as_millis(), "handle_job finished: {}", path.display());
    }

    fn flush_batches(
        tx: &Sender<ScannerEvent>,
        existing: &mut HashMap<PlaylistId, Vec<TrackId>>,
        new: &mut Vec<(ScannedTrack, Option<PlaylistId>)>,
    ) {
        for (pid, batch) in existing.iter_mut() {
            if !batch.is_empty() {
                let to_send = std::mem::take(batch);

                tx.send(ScannerEvent::InsertTracksIntoPlaylist(*pid, to_send))
                    .ok();
            }
        }

        if !new.is_empty() {
            let to_send = std::mem::take(new);

            tx.send(ScannerEvent::UpsertTracks(to_send)).ok();
        }
    }

    fn scan_folder(
        &self,
        path: PathBuf,
        playlist_id: Option<PlaylistId>,
        worker_tx: &Sender<(PathBuf, Option<PlaylistId>)>,
    ) {
        self.scan_progress.total.store(0, Ordering::Relaxed);
        self.scan_progress.processed.store(0, Ordering::Relaxed);
        self.scan_progress
            .metadata_reads
            .store(0, Ordering::Relaxed);
        self.scan_progress
            .metadata_elapsed_us
            .store(0, Ordering::Relaxed);
        self.scan_progress
            .discovery_done
            .store(false, Ordering::Release);
        *self.scan_progress.started_at.lock().unwrap() = Some(Instant::now());

        self.read_scan_record();

        self.tx.send(ScannerEvent::ScanStarted).ok();

        let file_types = self.file_types.clone();

        if path.is_dir() {
            let playlist_id = playlist_id.unwrap_or_else(|| PlaylistId(Uuid::new_v4()));

            let playlist = Playlist {
                id: playlist_id,
                name: path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Unnamed Playlist")
                    .to_string()
                    .into(),
                source: PlaylistSource::Folder,
                folder_path: Some(path.clone()),
                tracks: Vec::new(),
                duration: Duration::from_secs(0),
                image_id: None,
            };

            let _ = self.tx.send(ScannerEvent::InsertPlaylist(playlist));

            let scan_progress = self.scan_progress.clone();
            let worker_tx = worker_tx.clone();
            let tx = self.tx.clone();

            std::thread::spawn(move || {
                let mut discovered = 0usize;

                for entry in WalkDir::new(&path)
                    .into_iter()
                    .filter_map(Result::ok)
                    .filter(|e| {
                        e.path()
                            .extension()
                            .and_then(OsStr::to_str)
                            .is_some_and(|ext| is_supported_audio_extension(ext, &file_types))
                    })
                {
                    if discovered.is_multiple_of(16) {
                        tx.send(ScannerEvent::Discovered(discovered)).ok();
                    }

                    // send to workers as soon as we discover the file so they can run in parallel
                    let _ = worker_tx.send((entry.path().to_path_buf(), Some(playlist_id)));

                    discovered += 1;
                }

                scan_progress.total.store(discovered, Ordering::Relaxed);

                scan_progress.discovery_done.store(true, Ordering::Release);
            });
        }
    }

    fn write_scan_record(&self) {
        let path = self.app_paths.cache.join("scan_record.bin");

        let map: HashMap<CachedTrackSource, [u8; 16]> = self
            .scan_record
            .iter()
            .map(|entry| (entry.key().into(), entry.value().0))
            .collect();

        let bytes = bitcode::encode(&map);
        std::fs::write(path, bytes).unwrap();
    }

    fn read_scan_record(&self) {
        let path = self.app_paths.cache.join("scan_record.bin");

        let file = std::fs::read(path).ok();

        if let Some(bytes) = file {
            let raw: HashMap<CachedTrackSource, [u8; 16]> =
                bitcode::decode(&bytes).unwrap_or_default();

            let map: HashMap<TrackSource, TrackId> =
                raw.iter().map(|(k, v)| (k.into(), TrackId(*v))).collect();

            self.scan_record.clear();

            for (k, v) in map {
                self.scan_record.insert(k, v);
            }
        }
    }
}

fn is_supported_audio_extension(extension: &str, file_types: &BTreeSet<AudioFileType>) -> bool {
    file_types
        .iter()
        .any(|file_type| file_type.extension().eq_ignore_ascii_case(extension))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanner_respects_selected_formats_case_insensitively() {
        let formats = BTreeSet::from([AudioFileType::Flac, AudioFileType::Aac]);

        assert!(is_supported_audio_extension("FLAC", &formats));
        assert!(is_supported_audio_extension("aac", &formats));
        assert!(!is_supported_audio_extension("mp3", &formats));
    }

    #[test]
    fn scanner_with_no_formats_accepts_no_extensions() {
        assert!(!is_supported_audio_extension("mp3", &BTreeSet::new()));
    }
}
