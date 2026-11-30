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
                CacherCommand::WriteLibraryState(state) => {
                    info!(
                        action = "CacherCommand::WriteLibraryState",
                        tracks = state.tracks.len(),
                        "received command, forwarding to app_state_worker"
                    );
                    let _ = app_state_tx.send(CacheJob::WriteLibraryState(state));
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
                    return;
                }
            };

            let db = match rt.block_on(Db::connect(&cacher.app_paths.cache)) {
                Ok(db) => db,
                Err(e) => {
                    error!(error = ?e, "failed to open database");
                    return;
                }
            };

            // Initial load: send AppState to controller immediately so it can
            // apply persisted state before we process any queued writes.
            match rt.block_on(db.load_app_state(&cacher.app_paths.cache)) {
                Ok(state) => {
                    let _ = cacher.tx.send(CacherEvent::AppState(Box::new(state)));
                }
                Err(e) => {
                    error!(error = ?e, "failed to load app state on startup");
                }
            }

            // Collect any jobs that arrived before controller acknowledged
            // applying the AppState. Keep only the newest write for each category
            // so a stale empty startup queue cannot overwrite a valid restored queue.
            let mut backlog: Vec<CacheJob> = Vec::new();
            let mut latest_queue: Option<crate::controller::state::QueueState> = None;
            let mut latest_playback: Option<crate::controller::state::PlaybackState> = None;
            let mut latest_library: Option<crate::controller::state::LibraryState> = None;
            let mut latest_favorites: Option<Vec<crate::controller::state::TrackId>> = None;
            loop {
                match rx.recv() {
                    Ok(CacheJob::AckAppState) => break,
                    Ok(CacheJob::WriteQueueState(state)) => latest_queue = Some(state),
                    Ok(CacheJob::WritePlaybackState(state)) => latest_playback = Some(state),
                    Ok(CacheJob::WriteLibraryState(state)) => latest_library = Some(state),
                    Ok(CacheJob::WriteFavorites(ids)) => latest_favorites = Some(ids),
                    Ok(job @ (CacheJob::WriteMetrics(_) | CacheJob::ClearMetrics)) => {
                        backlog.push(job);
                    }
                    Ok(job) => backlog.push(job),
                    Err(_) => break,
                }
            }

            // Helper closure to process jobs (reused for backlog and main loop)
            let process_job = |job: CacheJob| {
                let result: Result<(), CacherError> = match job {
                    CacheJob::WriteLibraryState(state) => {
                        info!(
                            action = "app_state_worker::WriteLibraryState",
                            tracks = state.tracks.len(),
                            "processing WriteLibraryState"
                        );
                        let mut state = state;
                        while let Ok(CacheJob::WriteLibraryState(later)) = rx.try_recv() {
                            state = later;
                        }
                        rt.block_on(db.write_library(&state)).map_err(Into::into)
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
                        io::write_playback_state_to_disk(&cacher.app_paths.cache, &state)
                    }
                    CacheJob::LoadAppState => {
                        info!(
                            action = "app_state_worker::LoadAppState",
                            "processing LoadAppState"
                        );
                        let state = rt.block_on(db.load_app_state(&cacher.app_paths.cache));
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

            // Process the latest valid startup backlog now that the controller
            // has applied the restored state.
            if let Some(state) = latest_queue {
                process_job(CacheJob::WriteQueueState(state));
            }
            if let Some(state) = latest_playback {
                process_job(CacheJob::WritePlaybackState(state));
            }
            if let Some(state) = latest_library {
                process_job(CacheJob::WriteLibraryState(state));
            }
            if let Some(ids) = latest_favorites {
                process_job(CacheJob::WriteFavorites(ids));
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn test_cacher() -> (Cacher, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "wiremann-cache-clear-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let (cacher, _, _) = Cacher::new(AppPaths {
            cache: root.clone(),
            config: root.join("config"),
            data: root.join("data"),
        });
        (cacher, root)
    }

    #[test]
    fn artwork_clear_removes_only_artwork_cache_files() {
        let (cacher, root) = test_cacher();
        let artwork = root.join("images/ab/cover_art.rgba.zstd");
        let thumbnail = root.join("images/ab/cover_tmbhs.rgba.zstd");
        std::fs::create_dir_all(artwork.parent().unwrap()).unwrap();
        std::fs::write(&artwork, b"artwork").unwrap();
        std::fs::write(&thumbnail, b"thumbnail").unwrap();

        cacher.clear_artwork_cache().unwrap();

        assert!(!artwork.exists());
        assert!(thumbnail.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn lyrics_clear_removes_lyrics_cache_directory() {
        let (cacher, root) = test_cacher();
        let lyric_cache = root.join("lyrics/ab/track.lyrics.zstd");
        std::fs::create_dir_all(lyric_cache.parent().unwrap()).unwrap();
        std::fs::write(&lyric_cache, b"lyrics").unwrap();

        cacher.clear_cached_lyrics().unwrap();

        assert!(!root.join("lyrics").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
