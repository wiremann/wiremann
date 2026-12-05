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
                } => {
                    if let Err(error) = app_state_tx.send(CacheJob::PersistLibraryMutation {
                        mutation_id,
                        revision,
                        state,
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
                    fail_pending_scan_jobs(&cacher, &rx, &e.to_string());
                    return;
                }
            };

            let db = match rt.block_on(Db::connect(&cacher.app_paths.data, &cacher.app_paths.cache))
            {
                Ok(db) => db,
                Err(e) => {
                    error!(error = ?e, "failed to open database");
                    fail_pending_scan_jobs(&cacher, &rx, &e.to_string());
                    return;
                }
            };

            if let Err(e) =
                io::migrate_playback_state(&cacher.app_paths.cache, &cacher.app_paths.data)
            {
                error!(error = ?e, "failed to migrate playback state from cache");
                fail_pending_scan_jobs(&cacher, &rx, &e.to_string());
                return;
            }

            // Initial load: send AppState to controller immediately so it can
            // apply persisted state before we process any queued writes.
            match rt.block_on(db.load_app_state(&cacher.app_paths.data)) {
                Ok(state) => {
                    let _ = cacher.tx.send(CacherEvent::AppState(Box::new(state)));
                }
                Err(e) => {
                    error!(error = ?e, "failed to load app state on startup");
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
                    } => {
                        let result = if !library_revisions.should_write(revision) {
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
                        if result.is_ok() {
                            library_revisions.record_persisted(revision);
                        }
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
                process_job(job);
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
