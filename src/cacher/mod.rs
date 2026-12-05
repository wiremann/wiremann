pub mod db;
pub mod images;
pub mod io;
pub mod legacy;
pub mod lyrics;
pub mod paths;
pub mod schema;

use crate::app::AppPaths;
use crate::controller::commands::CacherCommand;
use crate::controller::events::CacherEvent;
use crate::errors::CacherError;
use crate::settings::SettingsStore;
use crossbeam_channel::{Receiver, Sender};
use std::path::Path;

pub use db::Db;
pub use io::CacheJob;
pub use schema::{CachedImage, CachedTrackSource, ImageKind};
use tracing::{error, info};

#[derive(Default)]
struct LibraryWriteRevisions {
    highest_seen: u64,
    highest_persisted: u64,
}

impl LibraryWriteRevisions {
    fn should_write(&mut self, revision: u64) -> bool {
        if revision < self.highest_seen {
            return false;
        }
        self.highest_seen = revision;
        true
    }

    fn record_persisted(&mut self, revision: u64) {
        self.highest_persisted = self.highest_persisted.max(revision);
    }

    fn is_persisted(&self, revision: u64) -> bool {
        self.highest_persisted >= revision
    }
}

#[derive(Clone)]
pub struct Cacher {
    pub tx: Sender<CacherEvent>,
    pub rx: Receiver<CacherCommand>,
    app_paths: AppPaths,
}

impl Cacher {
    #[must_use]
    pub fn new(app_paths: AppPaths) -> (Self, Sender<CacherCommand>, Receiver<CacherEvent>) {
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
        let (event_tx, event_rx) = crossbeam_channel::unbounded();

        let cacher = Cacher {
            tx: event_tx,
            rx: cmd_rx,
            app_paths,
        };

        (cacher, cmd_tx, event_rx)
    }

    pub fn run(&self, workers: usize) -> Result<(), CacherError> {
        let (app_state_tx, app_state_rx) = crossbeam_channel::unbounded();
        let (thumb_tx, thumb_rx) = crossbeam_channel::unbounded();
        let (album_art_tx, album_art_rx) = crossbeam_channel::unbounded();
        let (playlist_thumbnail_tx, playlist_thumbnail_rx) = crossbeam_channel::unbounded();

        self.spawn_app_state_worker(app_state_rx);
        self.spawn_thumbnail_workers(&thumb_rx, workers);
        self.spawn_album_art_worker(album_art_rx);
        self.spawn_playlist_thumbnail_worker(playlist_thumbnail_rx);

        loop {
            match self.rx.recv()? {
                CacherCommand::WriteLibraryState { revision, state } => {
                    info!(
                        action = "CacherCommand::WriteLibraryState",
                        revision,
                        tracks = state.tracks.len(),
                        "received command, forwarding to app_state_worker"
                    );
                    let _ = app_state_tx.send(CacheJob::WriteLibraryState { revision, state });
                }
                CacherCommand::PersistScanLibrary {
                    scan_id,
                    revision,
                    state,
                } => {
                    if let Err(error) = app_state_tx.send(CacheJob::PersistScanLibrary {
                        scan_id,
                        revision,
                        state,
                    }) {
                        let scan_id = match error.0 {
                            CacheJob::PersistScanLibrary { scan_id, .. } => scan_id,
                            _ => unreachable!(),
                        };
                        let _ = self.tx.send(CacherEvent::ScanLibraryPersisted {
                            scan_id,
                            error: Some("database worker is unavailable".to_string()),
                        });
                    }
                }
                CacherCommand::PersistLibraryMutation {
                    mutation_id,
                    revision,
                    state,
                    queue,
                    favorites,
                    playback,
                } => {
                    if let Err(error) = app_state_tx.send(CacheJob::PersistLibraryMutation {
                        mutation_id,
                        revision,
                        state,
                        queue,
                        favorites,
                        playback,
                    }) {
                        let mutation_id = match error.0 {
                            CacheJob::PersistLibraryMutation { mutation_id, .. } => mutation_id,
                            _ => unreachable!(),
                        };
                        let _ = self.tx.send(CacherEvent::LibraryMutationPersisted {
                            mutation_id,
                            error: Some("database worker is unavailable".to_string()),
                        });
                    }
                }

                CacherCommand::WritePlaybackState(state) => {
                    info!(action = "CacherCommand::WritePlaybackState", current = ?state.current, index = state.current_index, "received command, forwarding to app_state_worker");
                    let _ = app_state_tx.send(CacheJob::WritePlaybackState(state));
                }
                CacherCommand::WriteQueueState(state) => {
                    info!(
                        action = "CacherCommand::WriteQueueState",
                        queue_len = state.tracks.len(),
                        "received command, forwarding to app_state_worker"
                    );
                    let _ = app_state_tx.send(CacheJob::WriteQueueState(state));
                }
                CacherCommand::WriteFavorites(ids) => {
                    let _ = app_state_tx.send(CacheJob::WriteFavorites(ids));
                }
                CacherCommand::WriteMetrics(metrics) => {
                    let _ = app_state_tx.send(CacheJob::WriteMetrics(metrics));
                }
                CacherCommand::ClearListeningHistory => {
                    let _ = app_state_tx.send(CacheJob::ClearMetrics);
                }
                CacherCommand::ClearArtworkCache => {
                    if let Err(error) = self.clear_artwork_cache() {
                        error!(%error, "failed to clear artwork cache");
                    } else {
                        let _ = self.tx.send(CacherEvent::ArtworkCacheCleared);
                    }
                }
                CacherCommand::ClearLyricsCache => {
                    if let Err(error) = self.clear_cached_lyrics() {
                        error!(%error, "failed to clear lyrics cache");
                    }
                }
                CacherCommand::WriteImage {
                    id,
                    kind,
                    width,
                    height,
                    image,
                } => match kind {
                    ImageKind::AlbumArt => {
                        let _ = album_art_tx.send(CacheJob::WriteImage {
                            id,
                            kind: ImageKind::AlbumArt,
                            width,
                            height,
                            image,
                        });
                    }
                    ImageKind::ThumbnailSmall => {
                        let _ = thumb_tx.send(CacheJob::WriteImage {
                            id,
                            kind: ImageKind::ThumbnailSmall,
                            width,
                            height,
                            image,
                        });
                    }
                    ImageKind::ThumbnailLarge => {
                        let _ = thumb_tx.send(CacheJob::WriteImage {
                            id,
                            kind: ImageKind::ThumbnailLarge,
                            width,
                            height,
                            image,
                        });
                    }
                    ImageKind::Playlist => {
                        let _ = playlist_thumbnail_tx.send(CacheJob::WriteImage {
                            id,
                            kind: ImageKind::Playlist,
                            width,
                            height,
                            image,
                        });
                    }
                },
                CacherCommand::GetAppState => {
                    let _ = app_state_tx.send(CacheJob::LoadAppState);
                }
                CacherCommand::AckAppStateLoaded => {
                    let _ = app_state_tx.send(CacheJob::AckAppState);
                }
                CacherCommand::GetImage(ids, kind) => match kind {
                    ImageKind::ThumbnailSmall => {
                        let _ =
                            thumb_tx.send(CacheJob::LoadThumbnails(ids, ImageKind::ThumbnailSmall));
                    }
                    ImageKind::ThumbnailLarge => {
                        let _ =
                            thumb_tx.send(CacheJob::LoadThumbnails(ids, ImageKind::ThumbnailLarge));
                    }
                    ImageKind::AlbumArt => {
                        for id in ids {
                            let _ = album_art_tx.send(CacheJob::LoadAlbumArt(id));
                        }
                    }
                    ImageKind::Playlist => {
                        for id in ids {
                            let _ = playlist_thumbnail_tx.send(CacheJob::LoadPlaylistThumbnail(id));
                        }
                    }
                },
                CacherCommand::GetLyrics(id) => {
                    if let Ok(lyrics) = self.read_cached_lyrics(id) {
                        self.tx.send(CacherEvent::Lyrics(id, lyrics)).ok();
                    } else {
                        self.tx.send(CacherEvent::MissingLyrics(id)).ok();
                    }
                }
                CacherCommand::WriteLyrics(id, lyrics) => {
                    if let Err(e) = self.write_cached_lyrics(id, &lyrics) {
                        error!(error = ?e, "Error occured while writing cached lyrics");
                    }
                }
            }
        }
    }

    fn spawn_app_state_worker(&self, rx: Receiver<CacheJob>) {
        let cacher = self.clone();

        std::thread::spawn(move || {
            // SQLx is async-first; run a small current-thread runtime inside
            // this worker so every job can await the database directly.
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    error!(error = ?e, "failed to start SQLite runtime");
                    send_recovery_failure_if_pending(&cacher, &e.to_string());
                    fail_pending_scan_jobs(&cacher, &rx, &e.to_string());
                    return;
                }
            };

            let settings = match SettingsStore::load(cacher.app_paths.config.join("settings.ron")) {
                Ok(settings) => settings,
                Err(error) => {
                    let message =
                        format!("could not load settings for source-removal recovery: {error}");
                    let _ = cacher
                        .tx
                        .send(CacherEvent::MusicSourceRecoveryFailed { error: message });
                    fail_pending_scan_jobs(&cacher, &rx, &error.to_string());
                    return;
                }
            };
            let has_pending_removals = settings.has_pending_music_source_removal();

            let db = match rt.block_on(Db::connect(&cacher.app_paths.data, &cacher.app_paths.cache))
            {
                Ok(db) => db,
                Err(e) => {
                    error!(error = ?e, "failed to open database");
                    if has_pending_removals {
                        let _ = cacher.tx.send(CacherEvent::MusicSourceRecoveryFailed {
                            error: format!(
                                "could not open the database to recover source removal: {e}"
                            ),
                        });
                    }
                    fail_pending_scan_jobs(&cacher, &rx, &e.to_string());
                    return;
                }
            };

            if let Err(e) =
                io::migrate_playback_state(&cacher.app_paths.cache, &cacher.app_paths.data)
            {
                error!(error = ?e, "failed to migrate playback state from cache");
                if has_pending_removals {
                    let _ = cacher.tx.send(CacherEvent::MusicSourceRecoveryFailed {
                        error: format!(
                            "could not prepare storage for source-removal recovery: {e}"
                        ),
                    });
                }
                fail_pending_scan_jobs(&cacher, &rx, &e.to_string());
                return;
            }

            let mut recovered_operations = None;
            if settings.has_pending_music_source_removal() {
                let operations = settings.pending_music_source_removals().to_vec();
                match rt.block_on(recover_pending_music_source_removals(
                    &db,
                    &cacher.app_paths.data,
                    &operations,
                )) {
                    Ok(()) => {
                        recovered_operations = Some(operations);
                    }
                    Err(error) => {
                        error!(%error, "source-removal recovery failed");
                        let _ = cacher
                            .tx
                            .send(CacherEvent::MusicSourceRecoveryFailed { error });
                    }
                }
            }

            // Initial load: send AppState to controller immediately so it can
            // apply persisted state before we process any queued writes.
            match rt.block_on(db.load_app_state(&cacher.app_paths.data)) {
                Ok(mut state) => {
                    sanitize_pending_source_removal_state(&mut state, &settings);
                    let _ = cacher.tx.send(CacherEvent::AppState(Box::new(state)));
                    if let Some(operations) = recovered_operations {
                        let _ = cacher
                            .tx
                            .send(CacherEvent::MusicSourceRecoveryCompleted { operations });
                    }
                }
                Err(e) => {
                    error!(error = ?e, "failed to load app state on startup");
                    if recovered_operations.is_some() {
                        let _ = cacher.tx.send(CacherEvent::MusicSourceRecoveryFailed {
                            error: format!(
                                "source removal was applied but application state could not be loaded: {e}; recovery remains journaled"
                            ),
                        });
                    }
                    fail_pending_scan_jobs(&cacher, &rx, &e.to_string());
                    return;
                }
            }

            // Collect any jobs that arrived before controller acknowledged
            // applying the AppState. Keep only the newest write for each category
            // so a stale empty startup queue cannot overwrite a valid restored queue.
            let mut backlog: Vec<CacheJob> = Vec::new();
            loop {
                match rx.recv() {
                    Ok(CacheJob::AckAppState) => break,
                    Ok(job) => backlog.push(job),
                    Err(_) => break,
                }
            }

            // Process snapshots serially in channel order. Coalescing by
            // draining the receiver can discard a non-library job and can let
            // a stale snapshot replace a newer persisted state.
            let mut library_revisions = LibraryWriteRevisions::default();
            let mut process_job = |job: CacheJob| {
                let result: Result<(), CacherError> = match job {
                    CacheJob::WriteLibraryState { revision, state } => {
                        info!(
                            action = "app_state_worker::WriteLibraryState",
                            revision,
                            tracks = state.tracks.len(),
                            "processing WriteLibraryState"
                        );
                        if !library_revisions.should_write(revision) {
                            info!(
                                revision,
                                highest_seen = library_revisions.highest_seen,
                                "skipping stale library snapshot"
                            );
                            Ok(())
                        } else {
                            let result = rt.block_on(db.write_library(&state));
                            if result.is_ok() {
                                library_revisions.record_persisted(revision);
                            }
                            result.map_err(Into::into)
                        }
                    }
                    CacheJob::PersistScanLibrary {
                        scan_id,
                        revision,
                        state,
                    } => {
                        let result = if !library_revisions.should_write(revision) {
                            info!(
                                revision,
                                highest_seen = library_revisions.highest_seen,
                                "scan snapshot already superseded"
                            );
                            if library_revisions.is_persisted(revision) {
                                Ok(())
                            } else {
                                Err(CacherError::IoError(std::io::Error::other(
                                    "scan snapshot superseded by a library write that was not persisted",
                                )))
                            }
                        } else {
                            rt.block_on(db.write_library(&state))
                        };
                        if result.is_ok() {
                            library_revisions.record_persisted(revision);
                        }
                        let error = result.as_ref().err().map(ToString::to_string);
                        let _ = cacher
                            .tx
                            .send(CacherEvent::ScanLibraryPersisted { scan_id, error });
                        result.map_err(Into::into)
                    }
                    CacheJob::PersistLibraryMutation {
                        mutation_id,
                        revision,
                        state,
                        queue,
                        favorites,
                        playback,
                    } => {
                        let library_result = if !library_revisions.should_write(revision) {
                            if library_revisions.is_persisted(revision) {
                                Ok(())
                            } else {
                                Err(CacherError::IoError(std::io::Error::other(
                                    "library mutation superseded by a write that was not persisted",
                                )))
                            }
                        } else {
                            rt.block_on(db.write_library(&state))
                        };
                        if library_result.is_ok() {
                            library_revisions.record_persisted(revision);
                        }
                        let result = library_result
                            .and_then(|()| rt.block_on(db.write_queue(&queue)))
                            .and_then(|()| rt.block_on(db.write_favorites(&favorites)))
                            .and_then(|()| {
                                io::write_playback_state_to_disk(&cacher.app_paths.data, &playback)
                            });
                        let error = result.as_ref().err().map(ToString::to_string);
                        let _ = cacher
                            .tx
                            .send(CacherEvent::LibraryMutationPersisted { mutation_id, error });
                        result.map_err(Into::into)
                    }
                    CacheJob::WriteQueueState(state) => {
                        info!(
                            action = "app_state_worker::WriteQueueState",
                            queue_len = state.tracks.len(),
                            "processing WriteQueueState"
                        );
                        rt.block_on(db.write_queue(&state)).map_err(Into::into)
                    }
                    CacheJob::WriteFavorites(ids) => {
                        info!(
                            action = "app_state_worker::WriteFavorites",
                            count = ids.len(),
                            "processing WriteFavorites"
                        );
                        rt.block_on(db.write_favorites(&ids)).map_err(Into::into)
                    }
                    CacheJob::WriteMetrics(metrics) => {
                        info!(
                            action = "app_state_worker::WriteMetrics",
                            metrics = metrics.tracks.len(),
                            "processing WriteMetrics"
                        );
                        rt.block_on(db.write_metrics(&metrics)).map_err(Into::into)
                    }
                    CacheJob::ClearMetrics => rt.block_on(db.clear_metrics()).map_err(Into::into),
                    CacheJob::WritePlaybackState(state) => {
                        info!(action = "app_state_worker::WritePlaybackState", current = ?state.current, index = state.current_index, "processing WritePlaybackState");
                        io::write_playback_state_to_disk(&cacher.app_paths.data, &state)
                    }
                    CacheJob::LoadAppState => {
                        info!(
                            action = "app_state_worker::LoadAppState",
                            "processing LoadAppState"
                        );
                        let state = rt.block_on(db.load_app_state(&cacher.app_paths.data));
                        match state {
                            Ok(state) => {
                                let _ = cacher.tx.send(CacherEvent::AppState(Box::new(state)));
                                Ok(())
                            }
                            Err(e) => Err(e),
                        }
                    }
                    _ => Ok(()),
                };

                if let Err(err) = result {
                    error!(error = ?err, "Error occurred");
                }
            };

            for job in backlog {
                if has_pending_removals {
                    match job {
                        CacheJob::WriteLibraryState { .. }
                        | CacheJob::WriteQueueState(_)
                        | CacheJob::WriteFavorites(_)
                        | CacheJob::WritePlaybackState(_) => {
                            tracing::warn!(
                                "discarding pre-startup snapshot while source removal recovery is pending"
                            );
                        }
                        CacheJob::PersistScanLibrary { scan_id, .. } => {
                            let _ = cacher.tx.send(CacherEvent::ScanLibraryPersisted {
                                scan_id,
                                error: Some(
                                    "scan persistence was deferred during source-removal recovery"
                                        .to_string(),
                                ),
                            });
                        }
                        CacheJob::PersistLibraryMutation { mutation_id, .. } => {
                            let _ = cacher.tx.send(CacherEvent::LibraryMutationPersisted {
                                mutation_id,
                                error: Some(
                                    "library mutation was deferred during source-removal recovery"
                                        .to_string(),
                                ),
                            });
                        }
                        other => process_job(other),
                    }
                } else {
                    process_job(job);
                }
            }

            // Main processing loop
            loop {
                while let Ok(job) = rx.recv() {
                    process_job(job);
                }
            }
        });
    }

    fn clear_artwork_cache(&self) -> std::io::Result<()> {
        fn remove_artwork_files(directory: &Path) -> std::io::Result<()> {
            let entries = match std::fs::read_dir(directory) {
                Ok(entries) => entries,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(error) => return Err(error),
            };
            for entry in entries {
                let entry = entry?;
                let path = entry.path();
                if path.is_dir() {
                    remove_artwork_files(&path)?;
                } else if path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.ends_with("_art.rgba.zstd"))
                {
                    std::fs::remove_file(path)?;
                }
            }
            Ok(())
        }

        remove_artwork_files(&self.app_paths.cache.join("images"))
    }
}

fn sanitize_pending_source_removal_state(
    state: &mut crate::controller::state::AppState,
    settings: &SettingsStore,
) {
    let removed_ids = settings
        .pending_music_source_removals()
        .iter()
        .flat_map(|operation| operation.removed_track_ids.iter().copied())
        .map(crate::controller::state::TrackId)
        .filter(|id| !state.library.tracks.contains_key(id))
        .collect();
    state.remove_deleted_tracks(&removed_ids);
}

async fn recover_pending_music_source_removals(
    db: &Db,
    data_dir: &Path,
    operations: &[crate::settings::MusicSourceRemovalJournalEntry],
) -> Result<(), String> {
    for operation in operations {
        let removed_ids = db
            .recover_music_source_removal(&operation)
            .await
            .map_err(|error| error.to_string())?;
        let mut state = db
            .load_app_state(data_dir)
            .await
            .map_err(|error| error.to_string())?;
        let previous_playback = state.playback.clone();
        state.remove_deleted_tracks(&removed_ids);
        if state.playback != previous_playback {
            io::write_playback_state_to_disk(data_dir, &state.playback)
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn send_recovery_failure_if_pending(cacher: &Cacher, error: &str) {
    if SettingsStore::load(cacher.app_paths.config.join("settings.ron"))
        .is_ok_and(|settings| settings.has_pending_music_source_removal())
    {
        let _ = cacher.tx.send(CacherEvent::MusicSourceRecoveryFailed {
            error: format!("could not start source-removal recovery: {error}"),
        });
    }
}

fn fail_pending_scan_jobs(cacher: &Cacher, rx: &Receiver<CacheJob>, message: &str) {
    for job in rx.try_iter() {
        match job {
            CacheJob::PersistScanLibrary { scan_id, .. } => {
                let _ = cacher.tx.send(CacherEvent::ScanLibraryPersisted {
                    scan_id,
                    error: Some(message.to_string()),
                });
            }
            CacheJob::PersistLibraryMutation { mutation_id, .. } => {
                let _ = cacher.tx.send(CacherEvent::LibraryMutationPersisted {
                    mutation_id,
                    error: Some(message.to_string()),
                });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod source_removal_recovery_tests {
    use super::*;
    use crate::controller::state::{
        Album, AlbumId, LibraryState, PlaybackState, PlaybackStatus, Playlist, PlaylistId,
        QueueState, Track, TrackId, TrackSource,
    };
    use crate::settings::MusicSourceRemovalJournalEntry;
    use std::{sync::Arc, time::Duration};

    #[test]
    fn recovery_retries_partial_database_mutation_and_is_idempotent() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let root =
                std::env::temp_dir().join(format!("wiremann-recovery-{}", uuid::Uuid::new_v4()));
            let data_dir = root.join("data");
            let cache_dir = root.join("cache");
            let config_dir = root.join("config");
            std::fs::create_dir_all(&data_dir).unwrap();
            std::fs::create_dir_all(&cache_dir).unwrap();
            std::fs::create_dir_all(&config_dir).unwrap();

            let source = root.join("music");
            let nested_source = source.join("rock");
            let settings_path = config_dir.join("settings.ron");
            let mut settings = SettingsStore::load(&settings_path).unwrap();
            settings.register_music_source(&source).unwrap();
            settings.register_music_source(&nested_source).unwrap();

            let parent_track = TrackId([11; 16]);
            let nested_track = TrackId([12; 16]);
            let album_id = AlbumId(19);
            let playlist_id = PlaylistId(uuid::Uuid::new_v4());
            let mut library = LibraryState::default();
            library.albums.insert(
                album_id,
                Arc::new(Album {
                    id: album_id,
                    name: "Mix".into(),
                    artists: Vec::new(),
                    duration: Duration::from_secs(30),
                    tracks: vec![parent_track, nested_track],
                    image_id: None,
                }),
            );
            for (id, path, title) in [
                (parent_track, source.join("song.mp3"), "Parent"),
                (nested_track, nested_source.join("song.mp3"), "Nested"),
            ] {
                library.tracks.insert(
                    id,
                    Arc::new(Track {
                        id,
                        sources: vec![TrackSource {
                            path,
                            size: 10,
                            modified: 20,
                        }],
                        title: title.into(),
                        artists: Vec::new(),
                        album: album_id,
                        duration: Duration::from_secs(15),
                        image_id: None,
                    }),
                );
            }
            library.playlists.insert(
                playlist_id,
                Playlist {
                    id: playlist_id,
                    name: "Keep ordering".into(),
                    duration: Duration::from_secs(30),
                    tracks: vec![nested_track, parent_track],
                    image_id: None,
                },
            );
            let db = Db::connect(&data_dir, &cache_dir).await.unwrap();
            db.write_library(&library).await.unwrap();
            db.write_queue(&QueueState {
                tracks: vec![parent_track, nested_track],
                order: vec![0, 1],
            })
            .await
            .unwrap();
            db.write_favorites(&[parent_track, nested_track])
                .await
                .unwrap();

            let mut playback = PlaybackState::default();
            playback.current = Some(parent_track);
            playback.status = PlaybackStatus::Playing;
            io::write_playback_state_to_disk(&data_dir, &playback).unwrap();

            let operation_id = "recover-parent-removal".to_string();
            settings
                .begin_music_source_removal(MusicSourceRemovalJournalEntry {
                    operation_id: operation_id.clone(),
                    source: source.clone(),
                    registered_roots: vec![source.clone(), nested_source.clone()],
                    removed_track_ids: vec![parent_track.0],
                })
                .unwrap();
            let operations = settings.pending_music_source_removals().to_vec();
            assert_eq!(db.load_library().await.unwrap().tracks.len(), 2);

            sqlx::query(
                "CREATE TRIGGER fail_favorite_insert BEFORE INSERT ON favorites
                     BEGIN SELECT RAISE(ABORT, 'forced recovery failure'); END",
            )
            .execute(db.pool())
            .await
            .unwrap();

            assert!(
                recover_pending_music_source_removals(&db, &data_dir, &operations)
                    .await
                    .is_err()
            );
            assert_eq!(settings.pending_music_source_removals().len(), 1);
            assert_eq!(
                db.load_library()
                    .await
                    .unwrap()
                    .tracks
                    .keys()
                    .copied()
                    .collect::<Vec<_>>(),
                [nested_track]
            );
            assert_eq!(db.load_queue().await.unwrap().tracks, [nested_track]);
            assert_eq!(
                db.load_favorites().await.unwrap(),
                [parent_track, nested_track]
            );
            let mut partial_state = db.load_app_state(&data_dir).await.unwrap();
            sanitize_pending_source_removal_state(&mut partial_state, &settings);
            assert_eq!(partial_state.queue.tracks, [nested_track]);
            assert_eq!(partial_state.favorites, [nested_track]);
            assert_eq!(partial_state.playback.current, None);

            sqlx::query("DROP TRIGGER fail_favorite_insert")
                .execute(db.pool())
                .await
                .unwrap();
            recover_pending_music_source_removals(&db, &data_dir, &operations)
                .await
                .unwrap();
            settings = SettingsStore::load(&settings_path).unwrap();
            recover_pending_music_source_removals(&db, &data_dir, &operations)
                .await
                .unwrap();
            assert!(
                settings
                    .complete_music_source_removal(&operation_id)
                    .unwrap()
            );
            settings = SettingsStore::load(&settings_path).unwrap();

            let loaded = db.load_library().await.unwrap();
            assert_eq!(loaded.tracks.len(), 1);
            assert_eq!(loaded.playlists[&playlist_id].tracks, [nested_track]);
            assert_eq!(
                loaded.playlists[&playlist_id].duration,
                Duration::from_secs(15)
            );
            assert_eq!(db.load_queue().await.unwrap().tracks, [nested_track]);
            assert_eq!(db.load_favorites().await.unwrap(), [nested_track]);
            assert_eq!(
                db.load_app_state(&data_dir).await.unwrap().playback.current,
                None
            );
            assert!(!settings.has_pending_music_source_removal());
            assert_eq!(settings.registered_music_sources(), [nested_source]);

            db.close().await;
            std::fs::remove_dir_all(root).unwrap();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::LibraryWriteRevisions;

    #[test]
    fn older_library_snapshots_cannot_follow_newer_revisions() {
        let mut revisions = LibraryWriteRevisions::default();

        assert!(revisions.should_write(1));
        revisions.record_persisted(1);
        assert!(revisions.should_write(3));
        revisions.record_persisted(3);
        assert!(!revisions.should_write(2));
        assert!(revisions.is_persisted(2));
    }

    #[test]
    fn failed_newer_snapshot_does_not_make_an_older_scan_look_persisted() {
        let mut revisions = LibraryWriteRevisions::default();

        assert!(revisions.should_write(1));
        revisions.record_persisted(1);
        assert!(revisions.should_write(3));
        assert!(!revisions.should_write(2));
        assert!(!revisions.is_persisted(2));
    }
}
