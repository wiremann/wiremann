pub mod commands;
pub mod events;
pub mod handlers;
pub mod state;
use crate::cacher::ImageKind;
use crate::controller::commands::{
    CacherCommand, ImageProcessorCommand, LyricsCommand, SystemIntegrationCommand,
};
use crate::controller::events::{
    CacherEvent, ImageProcessorEvent, LyricsEvent, SystemIntegrationEvent,
};
use crate::controller::events::{LibraryMutationId, ScanId, ScanResult};
use crate::controller::state::{AlbumId, ArtistId, PlaylistId};
use crate::controller::state::{MetricsSession, TrackListenMetrics};
use crate::controller::state::{
    MusicSourceRemovalError, MusicSourceRemovalPreview, PlaybackStatus, TrackUpsertOutcome,
};
use crate::controller::state::{Track, TrackId};
use crate::settings::{
    MusicSourceRemovalJournalEntry, SettingsError, SettingsStore, normalize_music_source_path,
};
use crate::ui::components::toasts::scanning_status::ScanningStatus;
use crate::ui::components::toasts::{ToastKind, ToastPhase};
use crate::ui::helpers::{drop_images_from_app, duration_to_slider};
use crate::ui::theme::DominantColors;
use crate::ui::wiremann::Wiremann;
use crate::{
    controller::state::AppState, errors::ControllerError, ui::components::image_cache::ImageCache,
};
use commands::{AudioCommand, ScannerCommand};
use crossbeam_channel::{Receiver, Sender};
use events::{AudioEvent, ScannerEvent};
use gpui::{App, Entity, Global, Rgba, rgb};
use okmain::rgb::Rgb;
use rand::rng;
use rand::seq::{IteratorRandom, SliceRandom};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use std::{path::Path, path::PathBuf, sync::Arc};
use thiserror::Error;
use tracing::info;
use uuid::Uuid;

#[derive(Clone)]
pub struct Controller {
    pub state: Entity<AppState>,

    // Audio channel
    pub audio_tx: Sender<AudioCommand>,
    pub audio_rx: Receiver<AudioEvent>,

    // Scanner channel
    pub scanner_tx: Sender<ScannerCommand>,
    pub scanner_rx: Receiver<ScannerEvent>,

    // Cacher channel
    pub cacher_tx: Sender<CacherCommand>,
    pub cacher_rx: Receiver<CacherEvent>,

    // Image processor channel
    pub image_processor_tx: Sender<ImageProcessorCommand>,
    pub image_processor_rx: Receiver<ImageProcessorEvent>,

    // System integration channel
    pub system_integration_tx: Sender<SystemIntegrationCommand>,
    pub system_integration_rx: Receiver<SystemIntegrationEvent>,

    // Lyrics manager channel
    pub lyrics_manager_tx: Sender<LyricsCommand>,
    pub lyrics_manager_rx: Receiver<LyricsEvent>,

    scan_results: Arc<Mutex<HashMap<ScanId, ScanResultAccumulator>>>,
    active_scan: Arc<Mutex<Option<ScanId>>>,
    pending_scan_paths: Arc<Mutex<VecDeque<PathBuf>>>,
    active_scan_paths: Arc<Mutex<HashMap<ScanId, PathBuf>>>,
    active_track_imports: Arc<Mutex<HashMap<PathBuf, usize>>>,
    pending_music_source_removals:
        Arc<Mutex<HashMap<LibraryMutationId, PendingMusicSourceRemoval>>>,
    pending_music_source_paths: Arc<Mutex<Vec<PathBuf>>>,
    library_revision: Arc<AtomicU64>,
}

#[derive(Clone, Debug)]
pub struct MusicSourceRemovalReceipt {
    pub mutation_id: LibraryMutationId,
    pub preview: MusicSourceRemovalPreview,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MusicSourceScanState {
    Idle,
    Queued,
    RemovalPending,
    Scanning {
        discovering: bool,
        discovered: usize,
        processed: usize,
        total: usize,
    },
}

#[derive(Debug, Error)]
pub enum MusicSourceError {
    #[error(transparent)]
    Settings(#[from] SettingsError),
    #[error(transparent)]
    Path(#[from] std::io::Error),
    #[error(transparent)]
    Removal(#[from] MusicSourceRemovalError),
    #[error("music source is not registered: {0}")]
    NotRegistered(PathBuf),
    #[error("scanner is unavailable")]
    ScannerUnavailable,
    #[error("a scan is in progress for a folder that overlaps {0}; retry after it completes")]
    ScanInProgress(PathBuf),
    #[error("a source removal is pending recovery for {0}")]
    RemovalInProgress(PathBuf),
    #[error("database worker is unavailable")]
    CacherUnavailable,
}

#[derive(Clone)]
struct PendingMusicSourceRemoval {
    operation_id: String,
    source: PathBuf,
}

#[derive(Default)]
struct ScanResultAccumulator {
    result: ScanResult,
    discovered: HashSet<TrackId>,
    new: HashSet<TrackId>,
    updated: HashSet<TrackId>,
    complete: bool,
}

impl ScanResultAccumulator {
    fn new(scan_id: ScanId, source_path: PathBuf) -> Self {
        Self {
            result: ScanResult {
                scan_id,
                source_path: Some(source_path),
                ..ScanResult::default()
            },
            ..Self::default()
        }
    }

    fn record_track(&mut self, id: TrackId, outcome: TrackUpsertOutcome) {
        if self.discovered.insert(id) {
            self.result.discovered_tracks.push(id);
        } else {
            self.result.files_sharing_track_ids += 1;
        }
        match outcome {
            TrackUpsertOutcome::New if self.new.insert(id) => self.result.new_tracks.push(id),
            TrackUpsertOutcome::Updated if !self.new.contains(&id) && self.updated.insert(id) => {
                self.result.updated_tracks.push(id);
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ListenStats {
    pub total_play_time: Duration,
    pub total_plays: u64,
    pub total_skips: u64,
    pub total_tracks_listened: u64,
    pub first_listen: Option<u64>,
    pub last_listen: Option<u64>,
    pub top_tracks: Vec<(TrackId, TrackListenMetrics)>,
    pub top_artists: Vec<(ArtistId, u32)>,
    pub top_albums: Vec<(AlbumId, u32)>,
}

impl Controller {
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        state: Entity<AppState>,
        audio_tx: Sender<AudioCommand>,
        audio_rx: Receiver<AudioEvent>,
        scanner_tx: Sender<ScannerCommand>,
        scanner_rx: Receiver<ScannerEvent>,
        cacher_tx: Sender<CacherCommand>,
        cacher_rx: Receiver<CacherEvent>,
        image_processor_tx: Sender<ImageProcessorCommand>,
        image_processor_rx: Receiver<ImageProcessorEvent>,
        system_integration_tx: Sender<SystemIntegrationCommand>,
        system_integration_rx: Receiver<SystemIntegrationEvent>,
        lyrics_manager_tx: Sender<LyricsCommand>,
        lyrics_manager_rx: Receiver<LyricsEvent>,
        pending_music_source_paths: Vec<PathBuf>,
    ) -> Self {
        Controller {
            state,
            audio_tx,
            audio_rx,
            scanner_tx,
            scanner_rx,
            cacher_tx,
            cacher_rx,
            image_processor_tx,
            image_processor_rx,
            system_integration_tx,
            system_integration_rx,
            lyrics_manager_tx,
            lyrics_manager_rx,
            scan_results: Arc::new(Mutex::new(HashMap::new())),
            active_scan: Arc::new(Mutex::new(None)),
            pending_scan_paths: Arc::new(Mutex::new(VecDeque::new())),
            active_scan_paths: Arc::new(Mutex::new(HashMap::new())),
            active_track_imports: Arc::new(Mutex::new(HashMap::new())),
            pending_music_source_removals: Arc::new(Mutex::new(HashMap::new())),
            pending_music_source_paths: Arc::new(Mutex::new(pending_music_source_paths)),
            library_revision: Arc::new(AtomicU64::new(0)),
        }
    }

    fn next_library_revision(&self) -> u64 {
        self.library_revision.fetch_add(1, Ordering::Relaxed) + 1
    }

    #[must_use]
    pub fn library_revision(&self) -> u64 {
        self.library_revision.load(Ordering::Acquire)
    }

    fn persist_library_state(&self, cx: &App) {
        let revision = self.next_library_revision();
        let state = self.state.read(cx).library.clone();
        let _ = self
            .cacher_tx
            .send(CacherCommand::WriteLibraryState { revision, state });
    }

    fn persist_scan_library_state(&self, scan_id: ScanId, cx: &App) -> bool {
        let revision = self.next_library_revision();
        let state = self.state.read(cx).library.clone();
        self.cacher_tx
            .send(CacherCommand::PersistScanLibrary {
                scan_id,
                revision,
                state,
            })
            .is_ok()
    }

    #[must_use]
    pub fn take_scan_result(&self, scan_id: ScanId) -> Option<ScanResult> {
        let mut results = self.scan_results.lock().unwrap();
        if !results.get(&scan_id)?.complete {
            return None;
        }
        results.remove(&scan_id).map(|scan| scan.result)
    }

    fn persist_queue_state(&self, cx: &mut App, state: crate::controller::state::QueueState) {
        if self.state.read(cx).startup_complete {
            let _ = self.cacher_tx.send(CacherCommand::WriteQueueState(state));
            return;
        }

        let queued = state.clone();
        self.state.update(cx, |this, _| {
            this.pending_queue_write = Some(queued);
            tracing::info!(
                action = "startup_buffered_queue_write",
                queue_len = this
                    .pending_queue_write
                    .as_ref()
                    .map_or(0, |q| q.tracks.len()),
                "startup not complete; buffering queue write"
            );
        });
    }

    fn persist_playback_state(&self, cx: &mut App, state: crate::controller::state::PlaybackState) {
        if self.state.read(cx).startup_complete {
            let _ = self
                .cacher_tx
                .send(CacherCommand::WritePlaybackState(state));
            return;
        }

        let queued = state.clone();
        self.state.update(cx, |this, _| {
            this.pending_playback_write = Some(queued);
            tracing::info!(
                action = "startup_buffered_playback_write",
                current = ?this.pending_playback_write.as_ref().and_then(|s| s.current),
                index = this.pending_playback_write.as_ref().map_or(0, |s| s.current_index),
                "startup not complete; buffering playback write"
            );
        });
    }

    fn flush_pending_initial_state(&self, cx: &mut App) {
        let (pending_queue, pending_playback) = {
            let mut pending_queue = None;
            let mut pending_playback = None;
            self.state.update(cx, |this, _| {
                this.startup_complete = true;
                pending_queue = this.pending_queue_write.take();
                pending_playback = this.pending_playback_write.take();
            });
            (pending_queue, pending_playback)
        };

        if let Some(queue) = pending_queue {
            let _ = self.cacher_tx.send(CacherCommand::WriteQueueState(queue));
        }
        if let Some(playback) = pending_playback {
            let _ = self
                .cacher_tx
                .send(CacherCommand::WritePlaybackState(playback));
        }
    }

    pub fn load_audio(&self, id: &TrackId, cx: &App) {
        let state = self.state.read(cx);
        if let Some(track) = state.library.tracks.get(id)
            && let Some(source) = track.get_valid_source()
        {
            self.audio_tx
                .send(AudioCommand::Load(*id, source.path.clone()))
                .ok();
            self.image_processor_tx
                .send(ImageProcessorCommand::GetCurrentAlbumArt(
                    *id,
                    source.path.clone(),
                ))
                .ok();
        }
    }

    pub fn load_queue_current(&self, cx: &App) {
        self.load_queue_current_with_mode(cx, true);
    }

    pub fn load_queue_current_paused(&self, cx: &App) {
        self.load_queue_current_with_mode(cx, false);
    }

    fn load_queue_current_with_mode(&self, cx: &App, autoplay: bool) {
        let state = self.state.read(cx);

        info!(
            current_index = state.playback.current_index,
            queue_len = state.queue.tracks.len(),
            "load_queue_current called"
        );

        if let Some(track_id) = state.queue.get_id(state.playback.current_index)
            && let Some(track) = state.library.tracks.get(&track_id)
            && let Some(source) = track.get_valid_source()
        {
            info!(?track_id, path = ?source.path, "load_queue_current sending commands");
            let command = if autoplay {
                AudioCommand::Load(track_id, source.path.clone())
            } else {
                AudioCommand::LoadPaused(track_id, source.path.clone())
            };
            self.audio_tx.send(command).ok();
            self.image_processor_tx
                .send(ImageProcessorCommand::GetCurrentAlbumArt(
                    track_id,
                    source.path.clone(),
                ))
                .ok();
        } else {
            info!("load_queue_current: condition failed — check index/track/exists");
        }
    }

    pub fn get_pos(&self) {
        let _ = self.audio_tx.send(AudioCommand::GetPosition);
    }

    pub fn scan_dir(&self, path: &Path) {
        let _ = self.queue_directory_scan(path);
    }

    fn queue_directory_scan(&self, path: &Path) -> Result<(), MusicSourceError> {
        let path = normalize_music_source_path(path)?;
        if let Some(source) = self.pending_source_removal() {
            return Err(MusicSourceError::RemovalInProgress(source));
        }
        self.pending_scan_paths
            .lock()
            .unwrap()
            .push_back(path.clone());
        if self
            .scanner_tx
            .send(ScannerCommand::ScanDir(path.clone()))
            .is_err()
        {
            let mut pending = self.pending_scan_paths.lock().unwrap();
            if let Some(index) = pending.iter().rposition(|queued| queued == &path) {
                pending.remove(index);
            }
            return Err(MusicSourceError::ScannerUnavailable);
        }
        Ok(())
    }

    pub fn registered_music_sources(&self, cx: &App) -> Vec<PathBuf> {
        cx.global::<SettingsStore>()
            .registered_music_sources()
            .to_vec()
    }

    pub fn music_source_scan_state(&self, path: &Path, cx: &App) -> MusicSourceScanState {
        if self.pending_source_removal().is_some() {
            return MusicSourceScanState::RemovalPending;
        }
        if self
            .active_scan_paths
            .lock()
            .unwrap()
            .values()
            .any(|active_path| active_path == path)
        {
            let status = cx.global::<ScanningStatus>().0.read(cx);
            return MusicSourceScanState::Scanning {
                discovering: status.is_discovering,
                discovered: status.discovered,
                processed: status.processed,
                total: status.total,
            };
        }
        if self
            .pending_scan_paths
            .lock()
            .unwrap()
            .iter()
            .any(|queued_path| queued_path == path)
        {
            MusicSourceScanState::Queued
        } else {
            MusicSourceScanState::Idle
        }
    }

    pub fn register_music_source(
        &self,
        path: &Path,
        cx: &mut App,
    ) -> Result<bool, MusicSourceError> {
        if let Some(source) = self.first_pending_source_removal() {
            return Err(MusicSourceError::RemovalInProgress(source));
        }
        let path = normalize_music_source_path(path)?;
        let inserted = cx
            .global_mut::<SettingsStore>()
            .register_music_source(&path)?;
        if !inserted {
            return Ok(false);
        }
        if let Err(error) = self.queue_directory_scan(&path) {
            cx.global_mut::<SettingsStore>()
                .remove_music_source(&path)?;
            return Err(error);
        }
        Ok(inserted)
    }

    pub fn rescan_music_source(&self, path: &Path, cx: &App) -> Result<(), MusicSourceError> {
        let path = normalize_music_source_path(path)?;
        if !self.registered_music_sources(cx).contains(&path) {
            return Err(MusicSourceError::NotRegistered(path));
        }
        self.queue_directory_scan(&path)
    }

    pub fn rescan_all_music_sources(&self, cx: &App) -> Result<usize, MusicSourceError> {
        if let Some(source) = self.first_pending_source_removal() {
            return Err(MusicSourceError::RemovalInProgress(source));
        }
        let sources = self.registered_music_sources(cx);
        for source in &sources {
            self.queue_directory_scan(source)?;
        }
        Ok(sources.len())
    }

    pub fn preview_music_source_removal(
        &self,
        path: &Path,
        cx: &App,
    ) -> Result<MusicSourceRemovalPreview, MusicSourceError> {
        if let Some(source) = self.first_pending_source_removal() {
            return Err(MusicSourceError::RemovalInProgress(source));
        }
        let path = normalize_music_source_path(path)?;
        let sources = self.registered_music_sources(cx);
        self.state
            .read(cx)
            .library
            .preview_music_source_removal(&path, &sources)
            .map_err(Into::into)
    }

    pub fn remove_music_source(
        &self,
        preview: &MusicSourceRemovalPreview,
        cx: &mut App,
    ) -> Result<MusicSourceRemovalReceipt, MusicSourceError> {
        if let Some(source) = self.first_pending_source_removal() {
            return Err(MusicSourceError::RemovalInProgress(source));
        }
        let sources = self.registered_music_sources(cx);
        let previous_state = self.state.read(cx).clone();
        let mut removed_library = previous_state.library.clone();
        let current_preview = removed_library.remove_music_source(preview, &sources)?;
        if self.source_has_pending_scan(&current_preview.source) {
            return Err(MusicSourceError::ScanInProgress(
                current_preview.source.clone(),
            ));
        }
        let mutation_id = LibraryMutationId(Uuid::new_v4());
        let operation_id = mutation_id.0.to_string();
        let removed_tracks = previous_state
            .library
            .tracks
            .keys()
            .filter(|id| !removed_library.tracks.contains_key(id))
            .copied()
            .collect::<HashSet<_>>();
        let mut removed_state = previous_state.clone();
        removed_state.library = removed_library;
        removed_state.remove_deleted_tracks(&removed_tracks);
        let journal_entry = MusicSourceRemovalJournalEntry {
            operation_id: operation_id.clone(),
            source: current_preview.source.clone(),
            registered_roots: sources.clone(),
            removed_track_ids: removed_tracks.iter().map(|id| id.0).collect(),
        };
        if !cx
            .global_mut::<SettingsStore>()
            .begin_music_source_removal(journal_entry)?
        {
            return Err(MusicSourceError::RemovalInProgress(
                current_preview.source.clone(),
            ));
        }
        self.pending_music_source_paths
            .lock()
            .unwrap()
            .push(current_preview.source.clone());

        let revision = self.next_library_revision();
        let command = CacherCommand::PersistLibraryMutation {
            mutation_id,
            revision,
            state: removed_state.library.clone(),
            queue: removed_state.queue.clone(),
            favorites: removed_state.favorites.clone(),
            playback: removed_state.playback.clone(),
        };
        if self.cacher_tx.send(command).is_err() {
            let message = "database worker is unavailable; removal remains pending until recovery"
                .to_string();
            let mut settings = cx.global::<SettingsStore>().clone();
            settings.recovery_error = Some(message);
            cx.set_global(settings);
            self.state.update(cx, |_, cx| cx.notify());
            return Err(MusicSourceError::CacherUnavailable);
        }

        let stop_playback = removed_state.playback.current != previous_state.playback.current;
        self.state.update(cx, |state, cx| {
            *state = removed_state.clone();
            cx.notify();
        });
        if stop_playback {
            let _ = self.audio_tx.send(AudioCommand::Stop);
        }
        self.pending_music_source_removals.lock().unwrap().insert(
            mutation_id,
            PendingMusicSourceRemoval {
                operation_id,
                source: current_preview.source.clone(),
            },
        );

        Ok(MusicSourceRemovalReceipt {
            mutation_id,
            preview: current_preview,
        })
    }

    fn pending_source_removal(&self) -> Option<PathBuf> {
        self.first_pending_source_removal()
    }

    fn first_pending_source_removal(&self) -> Option<PathBuf> {
        self.pending_music_source_paths
            .lock()
            .unwrap()
            .first()
            .cloned()
    }

    fn source_has_pending_scan(&self, source: &Path) -> bool {
        let overlaps = |scan_path: &Path| match normalize_music_source_path(scan_path) {
            Ok(scan_path) => scan_path.starts_with(source) || source.starts_with(&scan_path),
            Err(_) => true,
        };
        self.active_scan_paths
            .lock()
            .unwrap()
            .values()
            .any(|path| overlaps(path))
            || self
                .pending_scan_paths
                .lock()
                .unwrap()
                .iter()
                .any(|path| overlaps(path))
            || self
                .active_track_imports
                .lock()
                .unwrap()
                .keys()
                .any(|path| overlaps(path))
    }

    pub fn create_playlist(
        &self,
        name: impl Into<Arc<str>>,
        tracks: impl IntoIterator<Item = TrackId>,
        cx: &mut App,
    ) -> PlaylistId {
        let id = self.state.update(cx, |this, cx| {
            let id = this.library.create_playlist(name, tracks);
            cx.notify();
            id
        });

        self.persist_library_state(cx);

        id
    }

    pub fn add_tracks_to_playlist(
        &self,
        id: PlaylistId,
        tracks: impl IntoIterator<Item = TrackId>,
        cx: &mut App,
    ) -> Option<usize> {
        let added = self.state.update(cx, |this, cx| {
            let added = this.library.add_tracks_to_playlist(id, tracks);
            if added.is_some_and(|count| count > 0) {
                cx.notify();
            }
            added
        });

        if added.is_some_and(|count| count > 0) {
            self.persist_library_state(cx);
        }

        added
    }

    pub fn delete_playlist(&self, id: PlaylistId, cx: &mut App) {
        self.state.update(cx, |this, cx| {
            this.library.delete_playlist(id);

            if this.playback.current_playlist == Some(id) {
                this.playback.current_playlist = None;
                this.playback.current = None;
                this.playback.current_index = 0;
                this.playback.status = PlaybackStatus::Stopped;
                this.queue.tracks.clear();
                this.queue.order.clear();
            }

            cx.notify();
        });

        let _ = self.audio_tx.send(AudioCommand::Stop);

        tracing::info!(
            action = "WriteLibraryState",
            tracks = self.state.read(cx).library.tracks.len(),
            "enqueuing WriteLibraryState"
        );
        self.persist_library_state(cx);
        let playback = self.state.read(cx).playback.clone();
        tracing::info!(action = "WritePlaybackState", current = ?playback.current, index = playback.current_index, "enqueuing WritePlaybackState");
        self.persist_playback_state(cx, playback);
        let queue = self.state.read(cx).queue.clone();
        tracing::info!(
            action = "WriteQueueState",
            queue_len = queue.tracks.len(),
            "enqueuing WriteQueueState"
        );
        self.persist_queue_state(cx, queue);
    }

    pub fn load_playlist(&self, id: PlaylistId, cx: &mut App) {
        self.state.update(cx, |this, cx| {
            if let Some(playlist) = this.library.playlists.get(&id) {
                this.playback.current_playlist = Some(playlist.id);
                this.queue.tracks.clone_from(&playlist.tracks);
                this.queue.order = (0..playlist.tracks.len()).collect();
                this.playback.current_index = 0;
                this.playback.shuffling = false;
                this.playback.repeat = false;

                cx.notify();
            }
        });

        self.load_queue_current(cx);
        let state = self.state.read(cx).queue.clone();
        tracing::info!(
            action = "WriteQueueState",
            queue_len = state.tracks.len(),
            "enqueuing WriteQueueState (load_playlist)"
        );
        self.persist_queue_state(cx, state);
    }

    pub fn load_album(&self, id: AlbumId, cx: &mut App) {
        self.state.update(cx, |this, cx| {
            if let Some(album) = this.library.albums.get(&id) {
                this.playback.current_playlist = None;
                this.queue.tracks.clone_from(&album.tracks);
                this.queue.order = (0..album.tracks.len()).collect();
                this.playback.current_index = 0;
                this.playback.shuffling = false;
                this.playback.repeat = false;

                cx.notify();
            }
        });

        self.load_queue_current(cx);
        let state = self.state.read(cx).queue.clone();
        tracing::info!(
            action = "WriteQueueState",
            queue_len = state.tracks.len(),
            "enqueuing WriteQueueState (load_album)"
        );
        self.persist_queue_state(cx, state);
    }

    pub fn load_artist(&self, id: ArtistId, cx: &mut App) {
        self.state.update(cx, |this, cx| {
            if let Some(artist) = this.library.artists.get(&id) {
                this.playback.current_playlist = None;
                this.queue.tracks.clone_from(&artist.tracks);
                this.queue.order = (0..artist.tracks.len()).collect();
                this.playback.current_index = 0;
                this.playback.shuffling = false;
                this.playback.repeat = false;

                cx.notify();
            }
        });

        self.load_queue_current(cx);
        let state = self.state.read(cx).queue.clone();
        tracing::info!(
            action = "WriteQueueState",
            queue_len = state.tracks.len(),
            "enqueuing WriteQueueState (load_artist)"
        );
        self.persist_queue_state(cx, state);
    }

    pub fn load_track(&self, track_id: TrackId, cx: &mut App) {
        self.state.update(cx, |this, _| {
            let queue = &mut this.queue;

            let insert_pos = this.playback.current_index + 1;

            if !queue.tracks.contains(&track_id) {
                if queue.tracks.is_empty() {
                    queue.tracks.push(track_id);
                } else {
                    queue.tracks.insert(insert_pos, track_id);
                }

                queue.order = (0..queue.tracks.len()).collect();

                this.playback.current_index = insert_pos;
            }

            this.playback.current = Some(track_id);

            if let Some(idx) = this.queue.get_index(track_id) {
                this.playback.current_index = idx;
            }

            this.playback.current_playlist = None;
        });

        self.load_queue_current(cx);
        let state = self.state.read(cx).queue.clone();
        tracing::info!(
            action = "WriteQueueState",
            queue_len = state.tracks.len(),
            "enqueuing WriteQueueState (load_track)"
        );
        self.persist_queue_state(cx, state);
    }

    pub fn enqueue_tracks(&self, tracks: Vec<TrackId>, cx: &mut App) -> usize {
        let added = self.state.update(cx, |state, cx| {
            let mut added = 0;
            for id in tracks {
                if !state.library.tracks.contains_key(&id) {
                    continue;
                }
                let index = state.queue.tracks.len();
                state.queue.tracks.push(id);
                state.queue.order.push(index);
                added += 1;
            }
            if added > 0 {
                state.playback.current_playlist = None;
                cx.notify();
            }
            added
        });
        if added > 0 {
            self.persist_queue_state(cx, self.state.read(cx).queue.clone());
        }
        added
    }

    pub fn clear_queue(&self, cx: &mut App) {
        let should_stop = self.state.update(cx, |state, cx| {
            let should_stop = state.playback.current.is_some() || !state.queue.tracks.is_empty();
            state.queue.tracks.clear();
            state.queue.order.clear();
            state.playback.current = None;
            state.playback.current_playlist = None;
            state.playback.current_index = 0;
            state.playback.position = Duration::ZERO;
            state.playback.status = PlaybackStatus::Stopped;
            cx.notify();
            should_stop
        });
        if should_stop {
            let _ = self.audio_tx.send(AudioCommand::Stop);
        }
        let state = self.state.read(cx).clone();
        self.persist_queue_state(cx, state.queue.clone());
        self.persist_playback_state(cx, state.playback.clone());
    }

    pub fn scan_track(&self, path: &Path) {
        if let Some(source) = self.pending_source_removal() {
            tracing::warn!(
                path = %path.display(),
                source = %source.display(),
                "skipping single-track import while source removal is pending"
            );
            return;
        }
        *self
            .active_track_imports
            .lock()
            .unwrap()
            .entry(path.to_path_buf())
            .or_default() += 1;
        if self
            .scanner_tx
            .send(ScannerCommand::ScanTrack(path.to_path_buf()))
            .is_err()
        {
            self.finish_track_import(path);
            tracing::warn!(path = %path.display(), "scanner unavailable for single-track import");
        }
    }

    fn finish_track_import(&self, path: &Path) {
        let mut imports = self.active_track_imports.lock().unwrap();
        if let Some(count) = imports.get_mut(path) {
            *count -= 1;
            if *count == 0 {
                imports.remove(path);
            }
        }
    }

    pub fn play(&self) {
        let _ = self.audio_tx.send(AudioCommand::Play);
    }

    pub fn pause(&self) {
        let _ = self.audio_tx.send(AudioCommand::Pause);
    }

    pub fn stop(&self) {
        let _ = self.audio_tx.send(AudioCommand::Stop);
    }

    pub fn set_repeat(&self, cx: &mut App) {
        self.state.update(cx, |this, _| {
            this.playback.repeat = !this.playback.repeat;
        });
        let state = self.state.read(cx).playback.clone();
        tracing::info!(action = "WritePlaybackState", current = ?state.current, index = state.current_index, "enqueuing WritePlaybackState (set_repeat)");
        self.persist_playback_state(cx, state);
    }

    pub fn set_mute(&self, cx: &mut App) {
        self.state.update(cx, |this, _| {
            this.playback.mute = !this.playback.mute;

            let _ = self
                .audio_tx
                .send(AudioCommand::SetVolume(if this.playback.mute {
                    0.0
                } else {
                    this.playback.volume
                }));
        });
        let state = self.state.read(cx).playback.clone();
        tracing::info!(action = "WritePlaybackState", current = ?state.current, index = state.current_index, "enqueuing WritePlaybackState (set_mute)");
        self.persist_playback_state(cx, state);
    }

    pub fn set_volume(&self, vol: f32, cx: &mut App) {
        self.state.update(cx, |this, _| {
            this.playback.volume = vol;
        });

        let muted = self.state.read(cx).playback.mute;

        let _ = self
            .audio_tx
            .send(AudioCommand::SetVolume(if muted { 0.0 } else { vol }));

        let state = self.state.read(cx).playback.clone();
        tracing::info!(action = "WritePlaybackState", current = ?state.current, index = state.current_index, volume = state.volume, mute = state.mute, "enqueuing WritePlaybackState (set_volume)");
        self.persist_playback_state(cx, state);
    }

    pub fn set_shuffle(&self, cx: &mut App) {
        self.state.update(cx, |this, _| {
            this.playback.shuffling = !this.playback.shuffling;

            if this.queue.tracks.is_empty() {
                return;
            }

            let current = this.queue.order[this.playback.current_index];

            if this.playback.shuffling {
                let mut rng = rng();
                this.queue.order = (0..this.queue.tracks.len()).collect();

                this.queue.order.shuffle(&mut rng);

                if let Some(pos) = this.queue.order.iter().position(|&x| x == current) {
                    this.queue.order.swap(0, pos);
                }

                this.playback.current_index = 0;
            } else {
                this.queue.order = (0..this.queue.tracks.len()).collect();

                this.playback.current_index = current;
            }
        });

        let state = self.state.read(cx).clone();
        tracing::info!(
            action = "WriteQueueState",
            queue_len = state.queue.tracks.len(),
            "enqueuing WriteQueueState (set_shuffle)"
        );
        self.persist_queue_state(cx, state.queue.clone());
        tracing::info!(action = "WritePlaybackState", current = ?state.playback.current, index = state.playback.current_index, "enqueuing WritePlaybackState (set_shuffle)");
        self.persist_playback_state(cx, state.playback.clone());
    }

    pub fn next(&self, cx: &mut App) {
        self.state.update(cx, |this, _| {
            this.playback.current_index =
                (this.playback.current_index + 1).clamp(0, this.library.tracks.len());
        });

        self.load_queue_current(cx);

        let state = self.state.read(cx).clone();
        tracing::info!(
            action = "WriteQueueState",
            queue_len = state.queue.tracks.len(),
            "enqueuing WriteQueueState (next)"
        );
        self.persist_queue_state(cx, state.queue.clone());
        tracing::info!(action = "WritePlaybackState", current = ?state.playback.current, index = state.playback.current_index, "enqueuing WritePlaybackState (next)");
        self.persist_playback_state(cx, state.playback.clone());
    }
    pub fn prev(&self, cx: &mut App) {
        self.state.update(cx, |this, _| {
            this.playback.current_index = this.playback.current_index.saturating_sub(1);
        });

        self.load_queue_current(cx);

        let state = self.state.read(cx).clone();
        tracing::info!(
            action = "WriteQueueState",
            queue_len = state.queue.tracks.len(),
            "enqueuing WriteQueueState (prev)"
        );
        self.persist_queue_state(cx, state.queue.clone());
        tracing::info!(action = "WritePlaybackState", current = ?state.playback.current, index = state.playback.current_index, "enqueuing WritePlaybackState (prev)");
        self.persist_playback_state(cx, state.playback.clone());
    }

    pub fn seek(&self, pos: Duration) {
        let _ = self.audio_tx.send(AudioCommand::Seek(pos));
    }

    pub fn check_track_ended(&self) {
        let _ = self.audio_tx.send(AudioCommand::CheckTrackEnded);
    }

    pub fn load_cached_app_state(&self) {
        let _ = self.cacher_tx.send(CacherCommand::GetAppState);
    }

    pub fn request_track_thumbnails(&self, track_ids: &[TrackId], cx: &mut App) {
        self.request_track_thumbnails_of_kind(track_ids, ImageKind::ThumbnailSmall, cx);
    }

    fn request_track_thumbnails_of_kind(
        &self,
        track_ids: &[TrackId],
        kind: ImageKind,
        cx: &mut App,
    ) {
        let mut cache_ids = Vec::with_capacity(track_ids.len());
        let scan_candidates = {
            let mut candidates = Vec::with_capacity(track_ids.len());
            let state = self.state.read(cx);
            let tracks = &state.library.tracks;

            for tid in track_ids {
                if let Some(track) = tracks.get(tid) {
                    if let Some(image_id) = track.image_id {
                        cache_ids.push(image_id);
                    } else if let Some(source) = track.get_valid_source() {
                        candidates.push((track.id, source.path.clone()));
                    }
                }
            }
            candidates
        };

        let mut scan_jobs = HashSet::with_capacity(scan_candidates.len());
        let image_cache = cx.global_mut::<ImageCache>();
        for (track_id, path) in scan_candidates {
            if image_cache.pending_tracks.insert((track_id, kind)) {
                scan_jobs.insert((track_id, path));
            }
        }

        image_cache.request(cache_ids, &self.cacher_tx, kind);
        if !scan_jobs.is_empty() {
            self.image_processor_tx
                .send(ImageProcessorCommand::GetThumbnails(scan_jobs, kind))
                .ok();
        }
    }

    pub fn request_playlist_thumbnails(&self, playlist_ids: &[PlaylistId], cx: &mut App) {
        let mut cache_ids = Vec::new();
        let mut playlist_jobs = Vec::new();

        {
            let state = self.state.read(cx);
            let playlists = &state.library.playlists;

            for pid in playlist_ids {
                if let Some(playlist) = playlists.get(pid) {
                    if let Some(image_id) = playlist.image_id {
                        cache_ids.push(image_id);
                    } else {
                        let thumb_tracks = pick_playlist_thumbnail_tracks(
                            &state.library.tracks,
                            &playlist.tracks,
                            4,
                        );

                        if thumb_tracks.len() >= 4 {
                            playlist_jobs.push((*pid, thumb_tracks));
                        }
                    }
                }
            }
        }

        let cache = cx.global_mut::<ImageCache>();
        for (id, tracks) in playlist_jobs {
            if cache.pending_playlists.insert(id) {
                let _ = self
                    .image_processor_tx
                    .send(ImageProcessorCommand::PlaylistThumbnail { id, tracks });
            }
        }
        cache.request(cache_ids, &self.cacher_tx, ImageKind::Playlist);
    }

    pub fn request_album_thumbnails(&self, album_ids: &[AlbumId], cx: &mut App) {
        let mut cache_ids = Vec::new();
        let mut track_ids = Vec::new();

        let state = self.state.read(cx);
        let albums = &state.library.albums;
        let tracks = &state.library.tracks;

        for aid in album_ids {
            if let Some(album) = albums.get(aid) {
                if let Some(image_id) = album.image_id {
                    cache_ids.push(image_id);
                } else if let Some(image_id) = album
                    .tracks
                    .iter()
                    .find_map(|id| tracks.get(id).and_then(|t| t.image_id))
                {
                    cache_ids.push(image_id);
                } else if let Some(track_id) = album.tracks.first() {
                    track_ids.push(*track_id);
                }
            }
        }

        cx.global_mut::<ImageCache>().request(
            cache_ids,
            &self.cacher_tx,
            ImageKind::ThumbnailLarge,
        );
        self.request_track_thumbnails_of_kind(&track_ids, ImageKind::ThumbnailLarge, cx);
    }

    pub fn request_artist_thumbnails(&self, artist_ids: &[ArtistId], cx: &mut App) {
        let mut cache_ids = Vec::new();
        let mut track_ids = Vec::new();

        let state = self.state.read(cx);
        let artists = &state.library.artists;
        let tracks = &state.library.tracks;

        for aid in artist_ids {
            if let Some(artist) = artists.get(aid) {
                if let Some(image_id) = artist.image_id {
                    cache_ids.push(image_id);
                } else if let Some(track_id) = artist.tracks.first()
                    && let Some(track) = tracks.get(track_id)
                {
                    if let Some(image_id) = track.image_id {
                        cache_ids.push(image_id);
                    } else {
                        track_ids.push(*track_id);
                    }
                }
            }
        }

        cx.global_mut::<ImageCache>().request(
            cache_ids,
            &self.cacher_tx,
            ImageKind::ThumbnailLarge,
        );
        self.request_track_thumbnails_of_kind(&track_ids, ImageKind::ThumbnailLarge, cx);
    }

    pub fn get_lyrics(
        &self,
        id: TrackId,
        title: &str,
        artist: &str,
        album: &str,
        duration: Duration,
        cx: &App,
    ) {
        let settings = &cx.global::<SettingsStore>().settings;
        if !settings.lyrics.fetch_online || !settings.privacy.allow_online_lookups {
            return;
        }
        let providers = settings.lyrics.enabled_providers();
        self.lyrics_manager_tx
            .send(LyricsCommand::GetLyrics {
                id,
                title: title.to_string(),
                artist: artist.to_string(),
                album: album.to_string(),
                duration,
                providers,
            })
            .ok();
    }

    pub fn is_favorite(&self, id: TrackId, cx: &App) -> bool {
        self.state.read(cx).is_favorite(id)
    }

    pub fn toggle_favorite(&self, id: TrackId, cx: &mut App) {
        self.state.update(cx, |this, _| {
            this.toggle_favorite(id);
        });

        let favorites = self.state.read(cx).favorites.clone();
        let _ = self
            .cacher_tx
            .send(CacherCommand::WriteFavorites(favorites));
    }

    pub fn reveal_in_folder(&self, id: TrackId, cx: &App) {
        let Some(path) = self
            .state
            .read(cx)
            .library
            .track(id)
            .and_then(|track| track.get_valid_source())
            .map(|source| source.path.clone())
        else {
            return;
        };

        reveal_in_os(&path);
    }

    fn now_secs() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }

    pub fn finalize_metrics_session(&self, cx: &mut App, completed: bool) {
        if !cx
            .global::<SettingsStore>()
            .settings
            .privacy
            .collect_listening_statistics
        {
            self.state.update(cx, |state, cx| {
                state.metrics_session = None;
                cx.notify();
            });
            return;
        }
        let should_send = self.state.update(cx, |this, _| {
            let Some(session) = this.metrics_session.take() else {
                return false;
            };

            let metrics = this.metrics.tracks.entry(session.track_id).or_default();

            if session.played > Duration::ZERO {
                metrics.play_time += session.played;
            }

            let duration = this
                .library
                .tracks
                .get(&session.track_id)
                .map_or_else(Duration::default, |t| t.duration);

            if !completed && duration > Duration::ZERO && session.played * 5 < duration * 4 {
                metrics.skip_count += 1;
            }

            true
        });

        if should_send {
            let metrics = self.state.read(cx).metrics.clone();
            let _ = self.cacher_tx.send(CacherCommand::WriteMetrics(metrics));
        }
    }

    pub fn start_metrics_session(&self, track_id: TrackId, cx: &mut App) {
        if !cx
            .global::<SettingsStore>()
            .settings
            .privacy
            .collect_listening_statistics
        {
            return;
        }
        self.state.update(cx, |this, _| {
            let now = Self::now_secs();

            let metrics = this.metrics.tracks.entry(track_id).or_default();
            metrics.play_count += 1;
            metrics.first_played.get_or_insert(now);
            metrics.last_played = Some(now);

            this.metrics_session = Some(MetricsSession {
                track_id,
                last_position: Duration::ZERO,
                played: Duration::ZERO,
            });
        });

        let metrics = self.state.read(cx).metrics.clone();
        let _ = self.cacher_tx.send(CacherCommand::WriteMetrics(metrics));
    }

    pub fn clear_listening_history(&self, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            state.metrics = crate::controller::state::ListenMetrics::default();
            state.metrics_session = None;
            cx.notify();
        });
        if let Err(error) = self.cacher_tx.send(CacherCommand::ClearListeningHistory) {
            tracing::error!(%error, "failed to queue listening history clear");
        }
    }

    pub fn top_tracks(&self, cx: &App, limit: usize) -> Vec<TrackId> {
        let state = self.state.read(cx);

        let mut ranked = state
            .metrics
            .tracks
            .iter()
            .filter(|(id, _)| state.library.tracks.contains_key(id))
            .map(|(id, m)| {
                (
                    *id,
                    m.play_count,
                    m.play_time.as_secs(),
                    m.last_played.unwrap_or(0),
                )
            })
            .collect::<Vec<_>>();

        ranked.sort_by_key(|entry| {
            (
                std::cmp::Reverse(entry.1),
                std::cmp::Reverse(entry.2),
                std::cmp::Reverse(entry.3),
            )
        });

        ranked
            .into_iter()
            .take(limit)
            .map(|(id, _, _, _)| id)
            .collect()
    }

    pub fn recently_played(&self, cx: &App, limit: usize) -> Vec<TrackId> {
        let state = self.state.read(cx);

        let mut ranked = state
            .metrics
            .tracks
            .iter()
            .filter(|(id, m)| state.library.tracks.contains_key(id) && m.last_played.is_some())
            .map(|(id, m)| (*id, m.last_played.unwrap_or(0)))
            .collect::<Vec<_>>();

        ranked.sort_by_key(|entry| std::cmp::Reverse(entry.1));

        ranked.into_iter().take(limit).map(|(id, _)| id).collect()
    }

    pub fn top_artists(&self, cx: &App, limit: usize) -> Vec<ArtistId> {
        let state = self.state.read(cx);

        let mut agg = HashMap::<ArtistId, u32>::new();

        for (id, m) in &state.metrics.tracks {
            if let Some(track) = state.library.tracks.get(id) {
                for artist_id in &track.artists {
                    *agg.entry(*artist_id).or_default() += m.play_count;
                }
            }
        }

        let mut ranked = agg
            .into_iter()
            .map(|(id, plays)| {
                let name = state
                    .library
                    .artists
                    .get(&id)
                    .map_or_else(String::new, |a| a.name.to_string());
                (id, plays, name)
            })
            .collect::<Vec<_>>();

        // Break ties by name so equal play counts render in a stable order
        // instead of flickering (the aggregate map is rebuilt every render).
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));

        ranked
            .into_iter()
            .take(limit)
            .map(|(id, _, _)| id)
            .collect()
    }

    pub fn listen_stats(&self, cx: &App) -> ListenStats {
        let state = self.state.read(cx);

        let mut summary = ListenStats::default();

        let mut artist_totals = HashMap::<ArtistId, u32>::new();
        let mut album_totals = HashMap::<AlbumId, u32>::new();

        let mut top_tracks = Vec::new();

        for (id, m) in &state.metrics.tracks {
            let Some(track) = state.library.tracks.get(id) else {
                continue;
            };

            summary.total_plays += u64::from(m.play_count);
            summary.total_skips += u64::from(m.skip_count);
            summary.total_play_time += m.play_time;

            if m.play_count > 0 {
                summary.total_tracks_listened += 1;
            }

            if let Some(first) = m.first_played {
                summary.first_listen = Some(match summary.first_listen {
                    Some(prev) => prev.min(first),
                    None => first,
                });
            }

            if let Some(last) = m.last_played {
                summary.last_listen = Some(match summary.last_listen {
                    Some(prev) => prev.max(last),
                    None => last,
                });
            }

            top_tracks.push((*id, m.clone()));

            for artist_id in &track.artists {
                *artist_totals.entry(*artist_id).or_default() += m.play_count;
            }

            *album_totals.entry(track.album).or_default() += m.play_count;
        }

        top_tracks.sort_by(|a, b| {
            b.1.play_count
                .cmp(&a.1.play_count)
                .then(b.1.play_time.cmp(&a.1.play_time))
                .then(b.1.last_played.cmp(&a.1.last_played))
        });
        summary.top_tracks = top_tracks.into_iter().take(10).collect();

        let mut top_artists = artist_totals
            .into_iter()
            .map(|(id, plays)| {
                let name = state
                    .library
                    .artists
                    .get(&id)
                    .map_or_else(String::new, |a| a.name.to_string());
                (id, plays, name)
            })
            .collect::<Vec<_>>();
        top_artists.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
        summary.top_artists = top_artists
            .into_iter()
            .take(10)
            .map(|(id, plays, _)| (id, plays))
            .collect();

        let mut top_albums = album_totals
            .into_iter()
            .map(|(id, plays)| {
                let name = state
                    .library
                    .albums
                    .get(&id)
                    .map_or_else(String::new, |a| a.name.to_string());
                (id, plays, name)
            })
            .collect::<Vec<_>>();
        top_albums.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
        summary.top_albums = top_albums
            .into_iter()
            .take(10)
            .map(|(id, plays, _)| (id, plays))
            .collect();

        summary
    }
}

impl Global for Controller {}

fn reveal_in_os(path: &std::path::Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer.exe")
            .arg("/select,")
            .arg(path)
            .spawn();
    }

    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn();
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(folder) = path.parent() {
            let _ = std::process::Command::new("xdg-open").arg(folder).spawn();
        }
    }
}

#[must_use]
pub fn pick_playlist_thumbnail_tracks<S: ::std::hash::BuildHasher>(
    library_tracks: &HashMap<TrackId, Arc<Track>, S>,
    playlist_tracks: &[TrackId],
    count: usize,
) -> Vec<PathBuf> {
    let mut rng = rand::rng();
    let mut chosen = Vec::with_capacity(count);
    let mut albums = HashSet::with_capacity(count);

    let candidates = playlist_tracks.iter().copied().sample(&mut rng, count * 3);

    for id in candidates {
        if let Some(track) = library_tracks.get(&id)
            && albums.insert(track.album)
            && let Some(source) = track.get_valid_source()
        {
            chosen.push(source.path.clone());
        }

        if chosen.len() == count {
            return chosen;
        }
    }

    if chosen.len() < count {
        for id in playlist_tracks {
            if chosen.len() == count {
                break;
            }

            if let Some(track) = library_tracks.get(id)
                && albums.insert(track.album)
                && let Some(source) = track.get_valid_source()
            {
                chosen.push(source.path.clone());
            }
        }
    }

    chosen
}
