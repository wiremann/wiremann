pub mod metadata;
use crate::app::AppPaths;
use crate::cacher::CachedTrackSource;
use crate::controller::state::TrackSource;
use crate::settings::AudioFileType;
use crate::{
    controller::{
        commands::ScannerCommand,
        events::{ScanError, ScanId, ScannedTrackBatchItem, ScannerEvent},
        state::TrackId,
    },
    errors::ScannerError,
};
use crossbeam_channel::{Receiver, Sender};
use dashmap::DashMap;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::ffi::OsStr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tracing::{error, info, trace};
use uuid::Uuid;
use walkdir::WalkDir;

pub struct Scanner {
    pub tx: Sender<ScannerEvent>,
    pub rx: Receiver<ScannerCommand>,

    state: State,
    queue: VecDeque<PathBuf>,

    app_paths: AppPaths,

    scan_record: Arc<DashMap<TrackSource, TrackId>>,
    file_types: BTreeSet<AudioFileType>,
}

#[derive(PartialEq)]
enum State {
    Idle,
    Scanning,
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
            scan_record: Arc::new(DashMap::new()),
            file_types,
        };

        (scanner, cmd_tx, event_rx)
    }

    #[allow(clippy::missing_errors_doc)]
    pub fn run(&mut self, metadata_workers: usize) -> Result<(), ScannerError> {
        loop {
            match self.rx.recv()? {
                ScannerCommand::SetFileTypes(file_types) => self.file_types = file_types,
                ScannerCommand::ScanDir(path) => {
                    self.queue.push_back(path);
                    self.start_queued_scan(metadata_workers);
                }
                ScannerCommand::StartNextScan => {
                    self.state = State::Idle;
                    self.write_scan_record();
                    self.start_queued_scan(metadata_workers);
                }
                ScannerCommand::ScanTrack(path) => self.scan_track(path),
            }
        }
    }

    fn start_queued_scan(&mut self, metadata_workers: usize) {
        if self.state != State::Idle {
            return;
        }

        let Some(path) = self.queue.pop_front() else {
            return;
        };
        self.state = State::Scanning;
        self.read_scan_record();

        let scan_id = ScanId(Uuid::new_v4());
        let tx = self.tx.clone();
        let file_types = self.file_types.clone();
        let scan_record = self.scan_record.clone();
        let worker_path = path.clone();

        let _ = self.tx.send(ScannerEvent::ScanStarted {
            scan_id,
            path: path.clone(),
        });
        let spawn = std::thread::Builder::new()
            .name(format!("scan-{}", scan_id.0))
            .spawn(move || {
                let outcome = catch_unwind(AssertUnwindSafe(|| {
                    scan_directory(
                        scan_id,
                        &worker_path,
                        &file_types,
                        &scan_record,
                        &tx,
                        metadata_workers,
                    )
                }));
                if outcome.is_err() {
                    error!(scan_id = ?scan_id, path = %worker_path.display(), "scan worker panicked");
                    let _ = tx.send(ScannerEvent::ScanWorkFinished {
                        scan_id,
                        errors: vec![ScanError {
                            path: Some(worker_path),
                            message: "scan worker failed unexpectedly".to_string(),
                        }],
                    });
                }
            });

        if let Err(error) = spawn {
            let _ = self.tx.send(ScannerEvent::ScanWorkFinished {
                scan_id,
                errors: vec![ScanError {
                    path: Some(path),
                    message: error.to_string(),
                }],
            });
        }
    }

    fn scan_track(&self, path: PathBuf) {
        let tx = self.tx.clone();
        let scan_record = self.scan_record.clone();
        let worker_path = path.clone();
        let spawn = std::thread::Builder::new()
            .name("scan-track".to_string())
            .spawn(move || {
                let result = catch_unwind(AssertUnwindSafe(|| {
                    scan_file(&worker_path, &scan_record)
                }));
                match result {
                    Ok(Ok(item)) => {
                        let _ = tx.send(ScannerEvent::UpsertTracks {
                            scan_id: None,
                            tracks: vec![item],
                        });
                    }
                    Ok(Err(error)) => {
                        trace!(%error, path = %worker_path.display(), "single-track import failed");
                    }
                    Err(_) => {
                        error!(path = %worker_path.display(), "single-track import worker panicked");
                    }
                }
                let _ = tx.send(ScannerEvent::TrackImportFinished { path: worker_path });
            });
        if let Err(error) = spawn {
            error!(%error, path = %path.display(), "could not start single-track import");
            let _ = self.tx.send(ScannerEvent::TrackImportFinished { path });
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
        if let Err(error) = std::fs::write(path, bytes) {
            error!(%error, "could not persist scanner cache");
        }
    }

    fn read_scan_record(&self) {
        let path = self.app_paths.cache.join("scan_record.bin");
        if let Ok(bytes) = std::fs::read(path) {
            let raw: HashMap<CachedTrackSource, [u8; 16]> =
                bitcode::decode(&bytes).unwrap_or_default();
            self.scan_record.clear();
            for (source, id) in raw {
                self.scan_record.insert((&source).into(), TrackId(id));
            }
        }
    }
}

fn scan_directory(
    scan_id: ScanId,
    path: &Path,
    file_types: &BTreeSet<AudioFileType>,
    scan_record: &ScanRecord,
    tx: &Sender<ScannerEvent>,
    workers: usize,
) {
    let started_at = Instant::now();
    let mut files = Vec::new();
    let mut errors = Vec::new();
    let mut files_found = 0;

    if !path.is_dir() {
        errors.push(ScanError {
            path: Some(path.to_path_buf()),
            message: "scan path is not a readable directory".to_string(),
        });
    } else {
        for entry in WalkDir::new(path) {
            match entry {
                Ok(entry) if entry.file_type().is_file() => {
                    if let Some(file_type) = entry
                        .path()
                        .extension()
                        .and_then(OsStr::to_str)
                        .and_then(find_audio_file_type)
                    {
                        files_found += 1;
                        if file_types.contains(&file_type) {
                            files.push(entry.into_path());
                            if files.len().is_multiple_of(16) {
                                let _ = tx.send(ScannerEvent::Discovered {
                                    scan_id,
                                    discovered: files.len(),
                                });
                            }
                        } else {
                            errors.push(ScanError {
                                path: Some(entry.into_path()),
                                message: format!(
                                    "Skipped because .{} scanning is disabled in Library settings",
                                    file_type.extension()
                                ),
                            });
                        }
                    }
                }
                Ok(_) => {}
                Err(error) => errors.push(ScanError {
                    path: error.path().map(Path::to_path_buf),
                    message: error.to_string(),
                }),
            }
        }
    }

    let _ = tx.send(ScannerEvent::ScanFilesFound {
        scan_id,
        count: files_found,
    });
    let total = files.len();
    let _ = tx.send(ScannerEvent::Discovered {
        scan_id,
        discovered: total,
    });

    process_scan_files(
        scan_id,
        path,
        files,
        errors,
        scan_record,
        tx,
        started_at,
        workers,
    );
}

fn process_scan_files(
    scan_id: ScanId,
    root: &Path,
    files: Vec<PathBuf>,
    mut errors: Vec<ScanError>,
    scan_record: &ScanRecord,
    tx: &Sender<ScannerEvent>,
    started_at: Instant,
    workers: usize,
) {
    let total = files.len();
    let mut batch = Vec::with_capacity(32);
    let (job_tx, job_rx) = crossbeam_channel::unbounded::<(usize, PathBuf)>();
    let (result_tx, result_rx) =
        crossbeam_channel::unbounded::<(usize, Result<ScannedTrackBatchItem, String>)>();
    let worker_count = workers.max(1).min(total.max(1));

    for _ in 0..worker_count {
        let job_rx = job_rx.clone();
        let result_tx = result_tx.clone();
        let scan_record = scan_record.clone();
        let _ = std::thread::Builder::new()
            .name("scan-metadata".to_string())
            .spawn(move || {
                while let Ok((index, path)) = job_rx.recv() {
                    let result = catch_unwind(AssertUnwindSafe(|| scan_file(&path, &scan_record)))
                        .map_err(|_| "metadata worker failed unexpectedly".to_string())
                        .and_then(|result| result.map_err(|error| error.to_string()));
                    if result_tx.send((index, result)).is_err() {
                        break;
                    }
                }
            });
    }
    drop(result_tx);

    for (index, file) in files.iter().enumerate() {
        if job_tx.send((index, file.clone())).is_err() {
            errors.push(ScanError {
                path: Some(file.clone()),
                message: "metadata workers stopped before processing the file".to_string(),
            });
            break;
        }
    }
    drop(job_tx);
    drop(job_rx);

    let mut pending = BTreeMap::new();
    let mut completed = 0usize;
    let mut next_index = 0usize;
    while completed < total {
        let Ok((index, result)) = result_rx.recv() else {
            errors.push(ScanError {
                path: Some(root.to_path_buf()),
                message: "metadata workers stopped before completing the scan".to_string(),
            });
            break;
        };
        pending.insert(index, result);
        completed += 1;

        while let Some(result) = pending.remove(&next_index) {
            let file = &files[next_index];
            match result {
                Ok(item) => batch.push(item),
                Err(message) => errors.push(ScanError {
                    path: Some(file.clone()),
                    message,
                }),
            }

            if batch.len() >= 32 {
                let tracks = std::mem::take(&mut batch);
                if tx
                    .send(ScannerEvent::UpsertTracks {
                        scan_id: Some(scan_id),
                        tracks,
                    })
                    .is_err()
                {
                    errors.push(ScanError {
                        path: Some(file.clone()),
                        message: "controller disconnected before scan batch was delivered"
                            .to_string(),
                    });
                }
            }

            next_index += 1;
            if next_index.is_multiple_of(16) || next_index == total {
                let _ = tx.send(ScannerEvent::Processed {
                    scan_id,
                    processed: next_index,
                    total,
                });
            }
        }
    }

    if !batch.is_empty()
        && tx
            .send(ScannerEvent::UpsertTracks {
                scan_id: Some(scan_id),
                tracks: batch,
            })
            .is_err()
    {
        errors.push(ScanError {
            path: Some(root.to_path_buf()),
            message: "controller disconnected before final scan batch was delivered".to_string(),
        });
    }

    info!(
        scan_id = ?scan_id,
        discovered = total,
        errors = errors.len(),
        elapsed_ms = started_at.elapsed().as_millis(),
        "scan work finished"
    );
    let _ = tx.send(ScannerEvent::ScanWorkFinished { scan_id, errors });
}

fn scan_file(path: &Path, scan_record: &ScanRecord) -> Result<ScannedTrackBatchItem, ScannerError> {
    let source = TrackSource::generate(path)?;
    let cached_id = scan_record.get(&source).map(|entry| *entry.value());

    // Read metadata on cache hits as well: the controller must validate the ID
    // against its current library, and metadata may have changed since the cache
    // entry was written.
    let track = metadata::read_metadata(source.clone())?;
    scan_record.insert(source, track.id);

    Ok(ScannedTrackBatchItem { track, cached_id })
}

fn find_audio_file_type(extension: &str) -> Option<AudioFileType> {
    AudioFileType::ALL
        .iter()
        .copied()
        .find(|file_type| file_type.supports_extension(extension))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::AppPaths;
    use crossbeam_channel::unbounded;

    fn temp_dir() -> PathBuf {
        let path = std::env::temp_dir().join(format!("wiremann-scan-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn audio_types() -> BTreeSet<AudioFileType> {
        BTreeSet::from([AudioFileType::Mp3])
    }

    #[test]
    fn recognizes_opus_and_common_audio_extension_aliases() {
        for (extension, expected) in [
            ("opus", AudioFileType::Opus),
            ("aiff", AudioFileType::Aiff),
            ("aif", AudioFileType::Aiff),
            ("mp2", AudioFileType::Mp2),
            ("oga", AudioFileType::Ogg),
            ("wave", AudioFileType::Wav),
            ("m4b", AudioFileType::M4a),
            ("OGG", AudioFileType::Ogg),
        ] {
            assert_eq!(find_audio_file_type(extension), Some(expected));
        }
    }

    #[test]
    fn empty_directory_emits_terminal_event() {
        let path = temp_dir();
        let scan_id = ScanId(Uuid::new_v4());
        let (tx, rx) = unbounded();

        scan_directory(
            scan_id,
            &path,
            &audio_types(),
            &Arc::new(DashMap::new()),
            &tx,
            2,
        );

        let events: Vec<_> = rx.try_iter().collect();
        assert!(
            matches!(events.last(), Some(ScannerEvent::ScanWorkFinished { scan_id: id, errors }) if *id == scan_id && errors.is_empty())
        );
        assert!(events.iter().any(|event| matches!(event, ScannerEvent::Discovered { scan_id: id, discovered: 0 } if *id == scan_id)));
        assert!(events.iter().any(|event| matches!(event, ScannerEvent::ScanFilesFound { scan_id: id, count: 0 } if *id == scan_id)));
        assert!(events.iter().all(|event| matches!(
            event,
            ScannerEvent::Discovered { .. }
                | ScannerEvent::ScanFilesFound { .. }
                | ScannerEvent::Processed { .. }
                | ScannerEvent::ScanWorkFinished { .. }
        )));
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn scan_reports_supported_files_disabled_in_settings() {
        let path = temp_dir();
        std::fs::write(path.join("enabled.mp3"), []).unwrap();
        let disabled = path.join("disabled.flac");
        std::fs::write(&disabled, []).unwrap();
        let scan_id = ScanId(Uuid::new_v4());
        let (tx, rx) = unbounded();

        scan_directory(
            scan_id,
            &path,
            &audio_types(),
            &Arc::new(DashMap::new()),
            &tx,
            2,
        );

        let events: Vec<_> = rx.try_iter().collect();
        assert!(events.iter().any(|event| matches!(
            event,
            ScannerEvent::ScanFilesFound {
                scan_id: id,
                count: 2
            } if *id == scan_id
        )));
        assert!(matches!(
            events.last(),
            Some(ScannerEvent::ScanWorkFinished { scan_id: id, errors })
                if *id == scan_id
                    && errors.len() == 1
                    && errors[0].path.as_deref() == Some(disabled.as_path())
                    && errors[0].message.contains("scanning is disabled")
        ));
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn invalid_directory_emits_error_and_terminal_event() {
        let path = temp_dir().join("missing");
        let scan_id = ScanId(Uuid::new_v4());
        let (tx, rx) = unbounded();

        scan_directory(
            scan_id,
            &path,
            &audio_types(),
            &Arc::new(DashMap::new()),
            &tx,
            2,
        );

        let events: Vec<_> = rx.try_iter().collect();
        assert!(
            matches!(events.last(), Some(ScannerEvent::ScanWorkFinished { scan_id: id, errors }) if *id == scan_id && !errors.is_empty())
        );
    }

    #[test]
    fn metadata_failures_are_reported_and_do_not_block_completion() {
        let path = temp_dir();
        let valid = path.join("working.mp3");
        std::fs::write(&valid, []).unwrap();
        let missing = path.join("removed.mp3");
        let scan_id = ScanId(Uuid::new_v4());
        let (tx, rx) = unbounded();

        process_scan_files(
            scan_id,
            &path,
            vec![valid, missing],
            Vec::new(),
            &Arc::new(DashMap::new()),
            &tx,
            Instant::now(),
            2,
        );

        let events: Vec<_> = rx.try_iter().collect();
        let upsert_index = events
            .iter()
            .position(|event| matches!(event, ScannerEvent::UpsertTracks { scan_id: Some(id), tracks } if *id == scan_id && tracks.len() == 1))
            .unwrap();
        let finished_index = events
            .iter()
            .position(|event| matches!(event, ScannerEvent::ScanWorkFinished { scan_id: id, errors } if *id == scan_id && errors.len() == 1))
            .unwrap();
        assert!(upsert_index < finished_index);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn scan_cache_hits_are_returned_with_freshly_read_metadata() {
        let parent = temp_dir();
        let path = parent.join("cached.mp3");
        std::fs::write(&path, []).unwrap();
        let record = Arc::new(DashMap::new());

        let first = scan_file(&path, &record).unwrap();
        let second = scan_file(&path, &record).unwrap();

        assert_eq!(first.cached_id, None);
        assert_eq!(second.cached_id, Some(second.track.id));
        assert_eq!(first.track.id, second.track.id);
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn duplicate_track_ids_are_delivered_for_controller_deduplication() {
        let path = temp_dir();
        let first = path.join("one").join("same.mp3");
        let second = path.join("two").join("same.mp3");
        std::fs::create_dir_all(first.parent().unwrap()).unwrap();
        std::fs::create_dir_all(second.parent().unwrap()).unwrap();
        std::fs::write(&first, []).unwrap();
        std::fs::write(&second, []).unwrap();
        let scan_id = ScanId(Uuid::new_v4());
        let (tx, rx) = unbounded();

        process_scan_files(
            scan_id,
            &path,
            vec![first, second],
            Vec::new(),
            &Arc::new(DashMap::new()),
            &tx,
            Instant::now(),
            2,
        );

        let events: Vec<_> = rx.try_iter().collect();
        let tracks = events.iter().find_map(|event| match event {
            ScannerEvent::UpsertTracks {
                scan_id: Some(id),
                tracks,
            } if *id == scan_id => Some(tracks),
            _ => None,
        });
        let tracks = tracks.unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].track.id, tracks[1].track.id);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn single_track_import_emits_terminal_event_after_upsert() {
        let parent = temp_dir();
        let path = parent.join("import.mp3");
        std::fs::write(&path, []).unwrap();
        let (scanner, _, events) = Scanner::new(
            AppPaths {
                cache: parent.join("cache"),
                config: parent.join("config"),
                data: parent.join("data"),
                state: parent.join("state"),
            },
            audio_types(),
        );

        scanner.scan_track(path.clone());

        assert!(matches!(
            events.recv_timeout(std::time::Duration::from_secs(2)).unwrap(),
            ScannerEvent::UpsertTracks { scan_id: None, tracks }
                if tracks.len() == 1 && tracks[0].track.source.path == path
        ));
        assert_eq!(
            events
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap(),
            ScannerEvent::TrackImportFinished { path: path.clone() }
        );
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn failed_single_track_import_still_emits_terminal_event() {
        let parent = temp_dir();
        let path = parent.join("missing.mp3");
        let (scanner, _, events) = Scanner::new(
            AppPaths {
                cache: parent.join("cache"),
                config: parent.join("config"),
                data: parent.join("data"),
                state: parent.join("state"),
            },
            audio_types(),
        );

        scanner.scan_track(path.clone());

        assert_eq!(
            events
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap(),
            ScannerEvent::TrackImportFinished { path }
        );
        std::fs::remove_dir_all(parent).unwrap();
    }
}
