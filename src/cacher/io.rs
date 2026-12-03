use crate::controller::state::{ImageId, PlaybackState, QueueState};
use crate::controller::state::{LibraryState, ListenMetrics, TrackId};
use crate::errors::CacherError;
use ron::ser::PrettyConfig;
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::Path;

use super::schema::{CachedPlaybackState, ImageKind};
use tracing::info;

#[derive(Clone)]
pub enum CacheJob {
    WriteLibraryState(LibraryState),
    WritePlaybackState(PlaybackState),
    WriteQueueState(QueueState),
    WriteFavorites(Vec<TrackId>),
    WriteMetrics(ListenMetrics),
    ClearMetrics,
    WriteImage {
        id: ImageId,
        kind: ImageKind,
        width: u32,
        height: u32,
        image: Vec<u8>,
    },
    LoadAppState,
    /// Internal ack sent from controller back to app_state_worker indicating
    /// the loaded AppState has been applied and the worker may process
    /// pre-load queued jobs.
    AckAppState,
    LoadThumbnails(HashSet<ImageId>, ImageKind),
    LoadAlbumArt(ImageId),
    LoadPlaylistThumbnail(ImageId),
}

/// Copies the playback session out of the old cache location before it is read
/// from persistent storage.
pub fn migrate_playback_state(cache_dir: &Path, data_dir: &Path) -> Result<(), CacherError> {
    let legacy_path = cache_dir.join("session.ron");
    let data_path = data_dir.join("session.ron");
    if !legacy_path.exists() {
        return Ok(());
    }

    if !data_path.exists() {
        let contents = fs::read_to_string(&legacy_path)?;
        let _: CachedPlaybackState = ron::de::from_str(&contents)?;
        fs::create_dir_all(data_dir)?;

        let temporary_path = data_path.with_extension("ron.tmp");
        {
            let mut file = fs::File::create(&temporary_path)?;
            file.write_all(contents.as_bytes())?;
            file.sync_all()?;
        }
        fs::rename(temporary_path, &data_path)?;
    }

    let contents = fs::read_to_string(&data_path)?;
    let _: CachedPlaybackState = ron::de::from_str(&contents)?;
    if let Err(error) = fs::remove_file(&legacy_path) {
        if error.kind() != std::io::ErrorKind::NotFound {
            tracing::warn!(
                path = %legacy_path.display(),
                %error,
                "failed to remove migrated playback session from cache"
            );
        }
    }
    Ok(())
}

/// Writes the playback session (current track, position, volume, ...) to
/// persistent storage. The sizeable, growing state (library, queue, favorites,
/// metrics) lives in the SQLite database instead.
pub fn write_playback_state_to_disk(
    data_dir: &Path,
    state: &PlaybackState,
) -> Result<(), CacherError> {
    let tmp_path = data_dir.join("session.tmp");
    let final_path = data_dir.join("session.ron");

    let payload = CachedPlaybackState::from(state);

    let ron = ron::ser::to_string_pretty(&payload, PrettyConfig::default())?;

    info!(current = ?state.current, index = state.current_index, volume = state.volume, "write_playback_state_to_disk start");

    {
        let mut file = fs::File::create(tmp_path.clone())?;
        file.write_all(ron.as_bytes())?;
        file.sync_all()?;
    }

    fs::rename(tmp_path, final_path)?;

    info!(current = ?state.current, index = state.current_index, "write_playback_state_to_disk complete");

    Ok(())
}

pub fn read_playback_state_from_disk(data_dir: &Path) -> Result<PlaybackState, CacherError> {
    let path = data_dir.join("session.ron");

    if !path.exists() {
        return Ok(PlaybackState::default());
    }

    let ron = fs::read_to_string(path)?;
    let cached: CachedPlaybackState = ron::de::from_str(&ron)?;

    Ok(cached.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, path::PathBuf};

    fn storage_paths() -> (PathBuf, PathBuf, PathBuf) {
        let root = env::temp_dir().join(format!("wiremann-session-{}", uuid::Uuid::new_v4()));
        let cache_dir = root.join("cache");
        let data_dir = root.join("data");
        fs::create_dir_all(&cache_dir).unwrap();
        fs::create_dir_all(&data_dir).unwrap();
        (root, cache_dir, data_dir)
    }

    #[test]
    fn migrates_cached_playback_state_to_data_directory() {
        let (root, cache_dir, data_dir) = storage_paths();
        let expected = PlaybackState {
            volume: 0.42,
            ..PlaybackState::default()
        };
        write_playback_state_to_disk(&cache_dir, &expected).unwrap();

        migrate_playback_state(&cache_dir, &data_dir).unwrap();

        assert!(!cache_dir.join("session.ron").exists());
        assert_eq!(read_playback_state_from_disk(&data_dir).unwrap(), expected);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn existing_data_session_takes_precedence_over_cached_session() {
        let (root, cache_dir, data_dir) = storage_paths();
        let cached = PlaybackState {
            volume: 0.42,
            ..PlaybackState::default()
        };
        let persistent = PlaybackState {
            volume: 0.75,
            ..PlaybackState::default()
        };
        write_playback_state_to_disk(&cache_dir, &cached).unwrap();
        write_playback_state_to_disk(&data_dir, &persistent).unwrap();

        migrate_playback_state(&cache_dir, &data_dir).unwrap();

        assert!(!cache_dir.join("session.ron").exists());
        assert_eq!(
            read_playback_state_from_disk(&data_dir).unwrap(),
            persistent
        );
        fs::remove_dir_all(root).unwrap();
    }
}
