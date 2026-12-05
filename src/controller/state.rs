use serde::{Deserialize, Serialize};
use std::hash::Hasher;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};
use std::{collections::HashMap, sync::Arc, time::Duration};
use twox_hash::{XxHash3_64, XxHash3_128};
use uuid::Uuid;

use crate::scanner::metadata::ScannedTrack;
use crate::settings::normalize_music_source_path;
use thiserror::Error;

const AUDIO_HASH_SEED: u64 = 0x3141_5926_5358_9793;
const IMAGE_HASH_SEED: u64 = 0x2718_2818_2845_9045;
const ALBUM_HASH_SEED: u64 = 0x1618_0339_8874_9894;
const ARTIST_HASH_SEED: u64 = 0x1414_2135_6237_3095;

#[derive(Debug, Clone, PartialEq)]
pub struct AppState {
    pub playback: PlaybackState,
    pub library: LibraryState,
    pub queue: QueueState,
    pub favorites: Vec<TrackId>,
    pub metrics: ListenMetrics,
    pub metrics_session: Option<MetricsSession>,
    /// Set to true only after the persisted AppState has been loaded and applied
    /// to the in-memory state. This prevents stale startup writes from
    /// overwriting a valid persisted queue.
    pub startup_complete: bool,
    /// Temporary buffers for any queue/playback snapshots produced before the
    /// persisted AppState is ready.
    pub pending_queue_write: Option<QueueState>,
    pub pending_playback_write: Option<PlaybackState>,
    /// Last time `session.ron` was written while the position ticked, used to
    /// throttle position-driven writes to disk.
    pub last_playback_write: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LibraryState {
    pub tracks: HashMap<TrackId, Arc<Track>>,
    pub playlists: HashMap<PlaylistId, Playlist>,
    pub artists: HashMap<ArtistId, Arc<Artist>>,
    pub albums: HashMap<AlbumId, Arc<Album>>,
}

#[derive(Clone, Copy, Hash, Eq, PartialEq, Serialize, Deserialize, Debug, Default)]
pub struct TrackId(pub [u8; 16]);

#[derive(Clone, Copy, Hash, Eq, PartialEq, Serialize, Deserialize, Debug, Default)]
pub struct ImageId(pub [u8; 16]);

#[derive(Clone, Copy, Hash, Eq, PartialEq, Serialize, Deserialize, Debug)]
pub struct PlaylistId(pub Uuid);

#[derive(Clone, Copy, Hash, Eq, PartialEq, Serialize, Deserialize, Debug, Default)]
pub struct AlbumId(pub u64);

#[derive(Clone, Copy, Hash, Eq, PartialEq, Serialize, Deserialize, Debug, Default)]
pub struct ArtistId(pub u64);

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub id: TrackId,
    pub sources: Vec<TrackSource>,

    pub title: Arc<str>,
    pub artists: Vec<ArtistId>,
    pub album: AlbumId,

    pub duration: Duration,

    pub image_id: Option<ImageId>,
}

#[derive(Clone, Debug, PartialEq, Hash, Eq)]
pub struct TrackSource {
    pub path: PathBuf,
    pub size: u64,
    pub modified: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MusicSourceRemovalPreview {
    pub source: PathBuf,
    pub file_sources_to_remove: usize,
    pub tracks_to_delete: usize,
    pub tracks_to_preserve: usize,
    source_entries: Vec<(TrackId, TrackSource)>,
    registered_roots: Vec<PathBuf>,
}

#[derive(Debug, Error)]
pub enum MusicSourceRemovalError {
    #[error("music source is not registered: {0}")]
    NotRegistered(PathBuf),
    #[error("music source removal preview is stale; preview it again before confirming")]
    StalePreview,
    #[error("failed to normalize music source path: {0}")]
    Io(#[from] io::Error),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackUpsertOutcome {
    New,
    Updated,
    Unchanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum PlaybackStatus {
    #[default]
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackState {
    pub current: Option<TrackId>,
    pub current_playlist: Option<PlaylistId>,
    pub current_index: usize,

    pub status: PlaybackStatus,
    pub position: Duration,

    pub volume: f32,
    pub mute: bool,
    pub shuffling: bool,
    pub repeat: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct QueueState {
    pub tracks: Vec<TrackId>,
    pub order: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrackListenMetrics {
    pub play_count: u32,
    pub play_time: Duration,
    pub first_played: Option<u64>,
    pub last_played: Option<u64>,
    pub skip_count: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ListenMetrics {
    pub tracks: HashMap<TrackId, TrackListenMetrics>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MetricsSession {
    pub track_id: TrackId,
    pub last_position: Duration,
    pub played: Duration,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Playlist {
    pub id: PlaylistId,
    pub name: Arc<str>,
    pub duration: Duration,

    pub tracks: Vec<TrackId>,
    pub image_id: Option<ImageId>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Album {
    pub id: AlbumId,
    pub name: Arc<str>,
    pub artists: Vec<ArtistId>,

    pub duration: Duration,

    pub tracks: Vec<TrackId>,
    pub image_id: Option<ImageId>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Artist {
    pub id: ArtistId,
    pub name: Arc<str>,

    pub tracks: Vec<TrackId>,
    pub albums: Vec<AlbumId>,

    pub image_id: Option<ImageId>,
}

impl TrackId {
    pub fn generate(name: &str, artist: &str, album: &str) -> Result<Self, io::Error> {
        let mut hasher = XxHash3_128::with_seed(AUDIO_HASH_SEED);

        let name = name.trim().to_lowercase();
        let artist = artist.trim().to_lowercase();
        let album = album.trim().to_lowercase();

        hasher.write(name.as_bytes());
        hasher.write(b"#");
        hasher.write(artist.as_bytes());
        hasher.write(b"#");
        hasher.write(album.as_bytes());

        Ok(TrackId(hasher.finish_128().to_le_bytes()))
    }
}

impl AlbumId {
    pub fn generate(album: &str, artists: &[&str]) -> Result<Self, io::Error> {
        let mut hasher = XxHash3_64::with_seed(ALBUM_HASH_SEED);

        let album = album.trim().to_lowercase();
        let artist = artists.join("#").trim().to_lowercase();

        hasher.write(album.as_bytes());
        hasher.write(b"#");
        hasher.write(artist.as_bytes());

        Ok(AlbumId(hasher.finish()))
    }
}

impl ArtistId {
    pub fn generate(artist: &str) -> Result<Self, io::Error> {
        let mut hasher = XxHash3_64::with_seed(ARTIST_HASH_SEED);

        let artist = artist.trim().to_lowercase();

        hasher.write(artist.as_bytes());

        Ok(ArtistId(hasher.finish()))
    }
}

impl ImageId {
    pub fn generate(bytes: &[u8]) -> Result<Self, io::Error> {
        let mut hasher = XxHash3_128::with_seed(IMAGE_HASH_SEED);

        hasher.write(bytes);

        Ok(ImageId(hasher.finish_128().to_le_bytes()))
    }
}

impl Track {
    #[must_use]
    pub fn get_valid_source(&self) -> Option<&TrackSource> {
        self.sources.iter().find(|&t| t.path.exists())
    }
}

impl TrackSource {
    #[allow(clippy::missing_errors_doc)]
    pub fn generate(path: &Path) -> Result<Self, io::Error> {
        let meta = std::fs::metadata(path)?;
        let modified = meta
            .modified()?
            .duration_since(UNIX_EPOCH)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
            .as_secs();

        let size = meta.len();

        Ok(TrackSource {
            path: path.to_path_buf(),
            modified,
            size,
        })
    }
}

impl Default for PlaybackState {
    fn default() -> Self {
        PlaybackState {
            current: None,
            current_playlist: None,
            current_index: 0,
            status: PlaybackStatus::Stopped,
            position: Duration::from_secs(0),
            volume: 1.0,
            mute: false,
            shuffling: false,
            repeat: false,
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            playback: PlaybackState::default(),
            library: LibraryState::default(),
            queue: QueueState::default(),
            favorites: Vec::new(),
            metrics: ListenMetrics::default(),
            metrics_session: None,
            startup_complete: false,
            pending_queue_write: None,
            pending_playback_write: None,
            last_playback_write: None,
        }
    }
}

impl QueueState {
    #[must_use]
    pub fn get_id(&self, index: usize) -> Option<TrackId> {
        self.order
            .get(index)
            .and_then(|&i| self.tracks.get(i))
            .copied()
    }

    #[must_use]
    pub fn get_index(&self, id: TrackId) -> Option<usize> {
        let track_idx = self.tracks.iter().position(|&t| t == id)?;
        self.order.iter().position(|&o| o == track_idx)
    }

    pub fn remove_tracks(&mut self, removed: &std::collections::HashSet<TrackId>) -> bool {
        let mut old_to_new = vec![None; self.tracks.len()];
        let mut tracks = Vec::with_capacity(self.tracks.len());
        for (old_index, track_id) in self.tracks.iter().copied().enumerate() {
            if !removed.contains(&track_id) {
                old_to_new[old_index] = Some(tracks.len());
                tracks.push(track_id);
            }
        }

        if tracks.len() == self.tracks.len() {
            return false;
        }

        let order = self
            .order
            .iter()
            .filter_map(|old_index| old_to_new.get(*old_index).copied().flatten())
            .collect();
        self.tracks = tracks;
        self.order = order;
        true
    }
}

impl AppState {
    #[must_use]
    pub fn is_favorite(&self, id: TrackId) -> bool {
        self.favorites.contains(&id)
    }

    /// Toggles whether the given track is favorited, returning the new state.
    pub fn toggle_favorite(&mut self, id: TrackId) -> bool {
        if let Some(idx) = self.favorites.iter().position(|&f| f == id) {
            self.favorites.remove(idx);
            false
        } else {
            self.favorites.push(id);
            true
        }
    }

    pub fn remove_deleted_tracks(
        &mut self,
        removed: &std::collections::HashSet<TrackId>,
    ) -> (bool, bool, bool, bool) {
        let queue_changed = self.queue.remove_tracks(removed);
        let previous_favorites_len = self.favorites.len();
        self.favorites.retain(|id| !removed.contains(id));
        let favorites_changed = self.favorites.len() != previous_favorites_len;

        let stop_playback = self
            .playback
            .current
            .is_some_and(|id| removed.contains(&id));
        let previous_playback = self.playback.clone();
        if stop_playback {
            self.playback.current = None;
            self.playback.current_index = 0;
            self.playback.position = Duration::ZERO;
            self.playback.status = PlaybackStatus::Stopped;
        } else if let Some(current) = self.playback.current
            && let Some(index) = self.queue.get_index(current)
        {
            self.playback.current_index = index;
        }
        let playback_changed = self.playback != previous_playback;

        (
            queue_changed,
            favorites_changed,
            playback_changed,
            stop_playback,
        )
    }
}

impl LibraryState {
    #[must_use]
    pub fn track(&self, id: TrackId) -> Option<&Arc<Track>> {
        self.tracks.get(&id)
    }

    #[must_use]
    pub fn artist(&self, id: ArtistId) -> Option<&Arc<Artist>> {
        self.artists.get(&id)
    }

    #[must_use]
    pub fn album(&self, id: AlbumId) -> Option<&Arc<Album>> {
        self.albums.get(&id)
    }

    pub fn create_playlist(
        &mut self,
        name: impl Into<Arc<str>>,
        tracks: impl IntoIterator<Item = TrackId>,
    ) -> PlaylistId {
        let playlist = Playlist::from_tracks(name, tracks);
        let id = playlist.id;
        self.playlists.insert(id, playlist);
        id
    }

    pub fn add_tracks_to_playlist(
        &mut self,
        id: PlaylistId,
        tracks: impl IntoIterator<Item = TrackId>,
    ) -> Option<usize> {
        self.playlists
            .get_mut(&id)
            .map(|playlist| playlist.add_tracks(tracks))
    }

    pub fn delete_playlist(&mut self, id: PlaylistId) -> bool {
        self.playlists.remove(&id).is_some()
    }

    pub fn preview_music_source_removal(
        &self,
        source: &Path,
        registered_sources: &[PathBuf],
    ) -> Result<MusicSourceRemovalPreview, MusicSourceRemovalError> {
        let source = normalize_music_source_path(source)?;
        let mut roots = registered_sources
            .iter()
            .map(|path| normalize_music_source_path(path))
            .collect::<Result<Vec<_>, _>>()?;
        roots.sort();
        roots.dedup();
        if !roots.contains(&source) {
            return Err(MusicSourceRemovalError::NotRegistered(source));
        }

        let mut source_entries = Vec::new();
        for (id, track) in &self.tracks {
            for track_source in &track.sources {
                let path = normalize_music_source_path(&track_source.path)?;
                if path.starts_with(&source)
                    && !roots
                        .iter()
                        .any(|root| root != &source && path.starts_with(root))
                {
                    source_entries.push((*id, track_source.clone()));
                }
            }
        }
        let mut tracks_to_delete = 0;
        let mut tracks_to_preserve = 0;
        for (id, track) in &self.tracks {
            let covered_by_source =
                track
                    .sources
                    .iter()
                    .try_fold(false, |covered, source_entry| {
                        if covered {
                            return Ok(true);
                        }
                        Ok::<_, io::Error>(
                            normalize_music_source_path(&source_entry.path)?.starts_with(&source),
                        )
                    })?;
            if !covered_by_source {
                continue;
            }
            let removed_count = source_entries
                .iter()
                .filter(|(source_id, _)| source_id == id)
                .count();
            if track.sources.len() == removed_count {
                tracks_to_delete += 1;
            } else {
                tracks_to_preserve += 1;
            }
        }

        source_entries.sort_by(|(left_id, left), (right_id, right)| {
            left_id
                .0
                .cmp(&right_id.0)
                .then_with(|| left.path.cmp(&right.path))
                .then_with(|| left.size.cmp(&right.size))
                .then_with(|| left.modified.cmp(&right.modified))
        });

        Ok(MusicSourceRemovalPreview {
            source,
            file_sources_to_remove: source_entries.len(),
            tracks_to_delete,
            tracks_to_preserve,
            source_entries,
            registered_roots: roots,
        })
    }

    pub fn remove_music_source(
        &mut self,
        preview: &MusicSourceRemovalPreview,
        registered_sources: &[PathBuf],
    ) -> Result<MusicSourceRemovalPreview, MusicSourceRemovalError> {
        let current = self.preview_music_source_removal(&preview.source, registered_sources)?;
        if &current != preview {
            return Err(MusicSourceRemovalError::StalePreview);
        }

        let entries = preview
            .source_entries
            .iter()
            .cloned()
            .collect::<std::collections::HashSet<_>>();
        let affected_tracks = preview
            .source_entries
            .iter()
            .map(|(id, _)| *id)
            .collect::<std::collections::HashSet<_>>();
        let mut deleted_tracks = std::collections::HashSet::new();
        for id in &affected_tracks {
            if let Some(track) = self.tracks.get_mut(id) {
                let track = Arc::make_mut(track);
                track
                    .sources
                    .retain(|source| !entries.contains(&(*id, source.clone())));
                if track.sources.is_empty() {
                    deleted_tracks.insert(*id);
                }
            }
        }

        let removed_track_records = deleted_tracks
            .iter()
            .filter_map(|id| self.tracks.remove(id))
            .collect::<Vec<_>>();
        let affected_albums = removed_track_records
            .iter()
            .map(|track| track.album)
            .collect::<std::collections::HashSet<_>>();
        let mut affected_artists = removed_track_records
            .iter()
            .flat_map(|track| track.artists.iter().copied())
            .collect::<std::collections::HashSet<_>>();
        for track in &removed_track_records {
            for artist_id in &track.artists {
                if let Some(artist) = self.artists.get_mut(artist_id) {
                    Arc::make_mut(artist)
                        .tracks
                        .retain(|track_id| track_id != &track.id);
                }
            }
            if let Some(album) = self.albums.get_mut(&track.album) {
                Arc::make_mut(album)
                    .tracks
                    .retain(|track_id| track_id != &track.id);
            }
        }

        let empty_albums = self
            .albums
            .iter()
            .filter_map(|(id, album)| {
                (affected_albums.contains(id) && album.tracks.is_empty()).then_some(*id)
            })
            .collect::<Vec<_>>();
        for album_id in empty_albums {
            if let Some(album) = self.albums.remove(&album_id) {
                for artist_id in &album.artists {
                    affected_artists.insert(*artist_id);
                    if let Some(artist) = self.artists.get_mut(artist_id) {
                        Arc::make_mut(artist).albums.retain(|id| id != &album_id);
                    }
                }
            }
        }
        for artist_id in affected_artists {
            if self
                .artists
                .get(&artist_id)
                .is_some_and(|artist| artist.tracks.is_empty() && artist.albums.is_empty())
            {
                self.artists.remove(&artist_id);
            }
        }

        for playlist in self.playlists.values_mut() {
            let previous_len = playlist.tracks.len();
            playlist
                .tracks
                .retain(|track_id| !deleted_tracks.contains(track_id));
            if playlist.tracks.len() != previous_len {
                playlist.duration = playlist
                    .tracks
                    .iter()
                    .filter_map(|track_id| self.tracks.get(track_id))
                    .map(|track| track.duration)
                    .sum();
            }
        }

        Ok(current)
    }

    pub fn upsert_scanned_track_classified(
        &mut self,
        scanned: &ScannedTrack,
    ) -> Result<(TrackId, TrackUpsertOutcome), io::Error> {
        let expected_id =
            TrackId::generate(&scanned.title, &scanned.artists.join(", "), &scanned.album)?;
        let before = self.tracks.get(&expected_id).cloned();
        let id = self.upsert_scanned_track(scanned)?;
        let outcome = match before {
            None => TrackUpsertOutcome::New,
            Some(before) if Some(&*before) != self.tracks.get(&id).map(Arc::as_ref) => {
                TrackUpsertOutcome::Updated
            }
            Some(_) => TrackUpsertOutcome::Unchanged,
        };
        Ok((id, outcome))
    }
}

impl Playlist {
    #[must_use]
    pub fn new(name: impl Into<Arc<str>>) -> Self {
        Self {
            id: PlaylistId(Uuid::new_v4()),
            name: name.into(),
            duration: Duration::ZERO,
            tracks: Vec::new(),
            image_id: None,
        }
    }

    #[must_use]
    pub fn from_tracks(
        name: impl Into<Arc<str>>,
        tracks: impl IntoIterator<Item = TrackId>,
    ) -> Self {
        let mut playlist = Self::new(name);
        playlist.add_tracks(tracks);
        playlist
    }

    pub fn add_tracks(&mut self, tracks: impl IntoIterator<Item = TrackId>) -> usize {
        let mut seen: std::collections::HashSet<TrackId> = self.tracks.iter().copied().collect();
        let previous_len = self.tracks.len();

        self.tracks
            .extend(tracks.into_iter().filter(|track| seen.insert(*track)));

        self.tracks.len() - previous_len
    }
}

impl Track {
    #[must_use]
    pub fn album<'a>(&self, lib: &'a LibraryState) -> Option<&'a Arc<Album>> {
        lib.album(self.album)
    }

    pub fn artists<'a>(&self, lib: &'a LibraryState) -> impl Iterator<Item = &'a Arc<Artist>> {
        self.artists.iter().filter_map(|id| lib.artist(*id))
    }
}

impl LibraryState {
    pub fn upsert_scanned_track(&mut self, scanned: &ScannedTrack) -> Result<TrackId, io::Error> {
        let artist_ids: Vec<ArtistId> = scanned
            .artists
            .iter()
            .map(|artist| ArtistId::generate(artist))
            .collect::<Result<_, _>>()?;

        for (name, id) in scanned.artists.iter().zip(&artist_ids) {
            self.artists.entry(*id).or_insert_with(|| {
                Arc::new(Artist {
                    id: *id,
                    name: name.clone().into(),
                    tracks: Vec::new(),
                    albums: Vec::new(),
                    image_id: None,
                })
            });
        }

        let artist_names: Vec<&str> = scanned.artists.iter().map(String::as_str).collect();

        let album_id = AlbumId::generate(&scanned.album, &artist_names)?;

        self.albums.entry(album_id).or_insert_with(|| {
            Arc::new(Album {
                id: album_id,
                name: scanned.album.clone().into(),
                artists: artist_ids.clone(),
                duration: Duration::ZERO,
                tracks: Vec::new(),
                image_id: None,
            })
        });

        let track_id =
            TrackId::generate(&scanned.title, &scanned.artists.join(", "), &scanned.album)?;

        if let Some(existing) = self.tracks.get_mut(&track_id) {
            let existing = Arc::make_mut(existing);

            if let Some(source) = existing
                .sources
                .iter_mut()
                .find(|source| source.path == scanned.source.path)
            {
                if *source != scanned.source {
                    *source = scanned.source.clone();
                }
            } else {
                existing.sources.push(scanned.source.clone());
            }

            if existing.title.is_empty() {
                existing.title = scanned.title.clone().into();
            }

            if existing.artists.is_empty() {
                existing.artists.clone_from(&artist_ids);
            }

            if existing.album == AlbumId::default() {
                existing.album = album_id;
            }
        } else {
            self.tracks.insert(
                track_id,
                Arc::new(Track {
                    id: track_id,
                    sources: vec![scanned.source.clone()],
                    title: scanned.title.clone().into(),
                    artists: artist_ids.clone(),
                    album: album_id,
                    duration: scanned.duration,
                    image_id: None,
                }),
            );
        }

        for artist_id in &artist_ids {
            if let Some(artist) = self.artists.get_mut(artist_id) {
                let artist = Arc::make_mut(artist);

                if !artist.tracks.contains(&track_id) {
                    artist.tracks.push(track_id);
                }

                if !artist.albums.contains(&album_id) {
                    artist.albums.push(album_id);
                }
            }
        }

        if let Some(album) = self.albums.get_mut(&album_id) {
            let album = Arc::make_mut(album);

            if !album.tracks.contains(&track_id) {
                album.tracks.push(track_id);
            }
        }

        Ok(track_id)
    }
}

#[cfg(test)]
mod playlist_tests {
    use super::*;
    use std::path::PathBuf;

    fn track_id(value: u8) -> TrackId {
        TrackId([value; 16])
    }

    #[cfg(test)]
    mod music_source_tests {
        use super::*;

        fn track_id(value: u8) -> TrackId {
            TrackId([value; 16])
        }

        fn track(id: TrackId, sources: &[&str], duration_secs: u64) -> Arc<Track> {
            Arc::new(Track {
                id,
                sources: sources
                    .iter()
                    .map(|path| TrackSource {
                        path: PathBuf::from(path),
                        size: 1,
                        modified: 1,
                    })
                    .collect(),
                title: format!("Track {}", id.0[0]).into(),
                artists: Vec::new(),
                album: AlbumId::default(),
                duration: Duration::from_secs(duration_secs),
                image_id: None,
            })
        }

        fn playlist(id: u8, tracks: Vec<TrackId>, duration_secs: u64) -> Playlist {
            Playlist {
                id: PlaylistId(Uuid::from_u128(u128::from(id))),
                name: format!("Playlist {id}").into(),
                duration: Duration::from_secs(duration_secs),
                tracks,
                image_id: Some(ImageId([id; 16])),
            }
        }

        #[test]
        fn nested_and_overlapping_roots_share_file_ownership_by_coverage() {
            let parent = PathBuf::from("/music");
            let nested = PathBuf::from("/music/rock");
            let mut library = LibraryState::default();
            let parent_track = track_id(1);
            let nested_track = track_id(2);
            let sibling_path_track = track_id(3);
            library
                .tracks
                .insert(parent_track, track(parent_track, &["/music/jazz/a.mp3"], 1));
            library
                .tracks
                .insert(nested_track, track(nested_track, &["/music/rock/a.mp3"], 1));
            library.tracks.insert(
                sibling_path_track,
                track(sibling_path_track, &["/music-backup/a.mp3"], 1),
            );

            let preview = library
                .preview_music_source_removal(&parent, &[parent.clone(), nested.clone()])
                .unwrap();
            assert_eq!(preview.file_sources_to_remove, 1);
            assert_eq!(preview.tracks_to_delete, 1);
            assert_eq!(preview.tracks_to_preserve, 1);
            library
                .remove_music_source(&preview, &[parent.clone(), nested.clone()])
                .unwrap();

            assert!(!library.tracks.contains_key(&parent_track));
            assert!(library.tracks.contains_key(&nested_track));
            assert!(library.tracks.contains_key(&sibling_path_track));

            let overlapping = library
                .preview_music_source_removal(&nested, &[parent.clone(), nested.clone()])
                .unwrap();
            assert_eq!(overlapping.file_sources_to_remove, 0);
            assert_eq!(overlapping.tracks_to_delete, 0);
            assert_eq!(overlapping.tracks_to_preserve, 1);
            library
                .remove_music_source(&overlapping, &[parent.clone(), nested.clone()])
                .unwrap();
            assert!(library.tracks.contains_key(&nested_track));
            assert_eq!(
                library.tracks[&nested_track].sources[0].path,
                PathBuf::from("/music/rock/a.mp3")
            );

            let parent_only = [parent.clone()];
            let parent_preview = library
                .preview_music_source_removal(&parent, &parent_only)
                .unwrap();
            assert_eq!(parent_preview.file_sources_to_remove, 1);
            assert_eq!(parent_preview.tracks_to_delete, 1);
            library
                .remove_music_source(&parent_preview, &parent_only)
                .unwrap();
            assert!(!library.tracks.contains_key(&nested_track));
        }

        #[test]
        fn shared_track_sources_preserve_track_when_one_root_is_removed() {
            let source_root = PathBuf::from("/music");
            let mut library = LibraryState::default();
            let id = track_id(4);
            library.tracks.insert(
                id,
                track(id, &["/music/song.mp3", "/external/song.mp3"], 41),
            );
            let roots = [source_root.clone()];
            let preview = library
                .preview_music_source_removal(&source_root, &roots)
                .unwrap();

            assert_eq!(preview.file_sources_to_remove, 1);
            assert_eq!(preview.tracks_to_delete, 0);
            assert_eq!(preview.tracks_to_preserve, 1);
            library.remove_music_source(&preview, &roots).unwrap();

            assert_eq!(
                library.tracks[&id].sources,
                [TrackSource {
                    path: PathBuf::from("/external/song.mp3"),
                    size: 1,
                    modified: 1,
                }]
            );
        }

        #[test]
        fn removing_orphaned_tracks_cleans_playlists_and_recalculates_durations() {
            let root = PathBuf::from("/music");
            let mut library = LibraryState::default();
            let first = track_id(1);
            let second = track_id(2);
            let remaining = track_id(3);
            library
                .tracks
                .insert(first, track(first, &["/music/first.mp3"], 10));
            library
                .tracks
                .insert(second, track(second, &["/music/second.mp3"], 20));
            library
                .tracks
                .insert(remaining, track(remaining, &["/other/remaining.mp3"], 30));

            let affected = playlist(1, vec![first, second, remaining], 60);
            let affected_id = affected.id;
            let image_id = affected.image_id;
            let emptied = playlist(2, vec![first], 10);
            let emptied_id = emptied.id;
            let emptied_image_id = emptied.image_id;
            let empty = playlist(3, Vec::new(), 0);
            let empty_id = empty.id;
            library.playlists.insert(affected_id, affected);
            library.playlists.insert(emptied_id, emptied);
            library.playlists.insert(empty_id, empty);

            let roots = [root.clone()];
            let preview = library.preview_music_source_removal(&root, &roots).unwrap();
            assert_eq!(preview.tracks_to_delete, 2);
            library.remove_music_source(&preview, &roots).unwrap();

            assert_eq!(library.playlists[&affected_id].tracks, [remaining]);
            assert_eq!(
                library.playlists[&affected_id].duration,
                Duration::from_secs(30)
            );
            assert_eq!(library.playlists[&affected_id].image_id, image_id);
            assert_eq!(library.playlists[&affected_id].name.as_ref(), "Playlist 1");
            assert!(library.playlists[&emptied_id].tracks.is_empty());
            assert_eq!(library.playlists[&emptied_id].duration, Duration::ZERO);
            assert_eq!(library.playlists[&emptied_id].image_id, emptied_image_id);
            assert!(library.playlists.contains_key(&empty_id));
            assert!(library.playlists[&empty_id].tracks.is_empty());
            assert!(!library.tracks.contains_key(&first));
            assert!(!library.tracks.contains_key(&second));
            assert!(library.tracks.contains_key(&remaining));
        }

        #[test]
        fn stale_removal_preview_does_not_mutate_library() {
            let root = PathBuf::from("/music");
            let id = track_id(5);
            let mut library = LibraryState::default();
            library
                .tracks
                .insert(id, track(id, &["/music/song.mp3"], 10));
            let roots = [root.clone()];
            let preview = library.preview_music_source_removal(&root, &roots).unwrap();

            Arc::make_mut(library.tracks.get_mut(&id).unwrap()).sources[0].size = 2;
            assert!(matches!(
                library.remove_music_source(&preview, &roots),
                Err(MusicSourceRemovalError::StalePreview)
            ));
            assert!(library.tracks.contains_key(&id));
        }
    }

    fn scanned_track(path: &str, size: u64) -> ScannedTrack {
        ScannedTrack {
            id: TrackId::generate("Title", "Artist", "Album").unwrap(),
            source: TrackSource {
                path: PathBuf::from(path),
                size,
                modified: 1,
            },
            title: "Title".to_string(),
            artists: vec!["Artist".to_string()],
            album: "Album".to_string(),
            duration: Duration::from_secs(10),
        }
    }

    #[test]
    fn creates_empty_playlist() {
        let playlist = Playlist::new("Empty");

        assert_eq!(playlist.name.as_ref(), "Empty");
        assert!(playlist.tracks.is_empty());
        assert_eq!(playlist.duration, Duration::ZERO);
        assert!(playlist.image_id.is_none());
    }

    #[test]
    fn creates_playlist_with_unique_tracks_in_input_order() {
        let playlist =
            Playlist::from_tracks("Mix", [track_id(1), track_id(2), track_id(1), track_id(3)]);

        assert_eq!(playlist.tracks, [track_id(1), track_id(2), track_id(3)]);
    }

    #[test]
    fn appends_only_new_tracks_and_preserves_playlist_metadata() {
        let mut playlist = Playlist::from_tracks("Mix", [track_id(1), track_id(2)]);
        let id = playlist.id;
        let image_id = ImageId([9; 16]);
        let duration = Duration::from_secs(42);
        playlist.image_id = Some(image_id);
        playlist.duration = duration;

        let added = playlist.add_tracks([track_id(2), track_id(3), track_id(3), track_id(4)]);

        assert_eq!(added, 2);
        assert_eq!(playlist.id, id);
        assert_eq!(
            playlist.tracks,
            [track_id(1), track_id(2), track_id(3), track_id(4)]
        );
        assert_eq!(playlist.image_id, Some(image_id));
        assert_eq!(playlist.duration, duration);
    }

    #[test]
    fn adding_empty_collection_does_not_change_playlist() {
        let mut playlist = Playlist::from_tracks("Mix", [track_id(1)]);
        let before = playlist.clone();

        assert_eq!(playlist.add_tracks([]), 0);
        assert_eq!(playlist, before);
    }

    #[test]
    fn library_creates_and_appends_arbitrary_track_ids() {
        let mut library = LibraryState::default();
        let id = library.create_playlist("Mix", [track_id(1), track_id(2), track_id(1)]);

        assert_eq!(library.playlists[&id].tracks, [track_id(1), track_id(2)]);
        assert_eq!(
            library.add_tracks_to_playlist(id, [track_id(2), track_id(3), track_id(3)]),
            Some(1)
        );
        assert_eq!(
            library.playlists[&id].tracks,
            [track_id(1), track_id(2), track_id(3)]
        );
        assert_eq!(
            library.add_tracks_to_playlist(PlaylistId(Uuid::nil()), []),
            None
        );
    }

    #[test]
    fn deleting_playlist_does_not_delete_library_tracks() {
        let mut library = LibraryState::default();
        let track_id = track_id(1);
        library.tracks.insert(
            track_id,
            Arc::new(Track {
                id: track_id,
                sources: Vec::new(),
                title: "Track".into(),
                artists: Vec::new(),
                album: AlbumId::default(),
                duration: Duration::ZERO,
                image_id: None,
            }),
        );
        let playlist_id = library.create_playlist("Mix", [track_id]);

        assert!(library.delete_playlist(playlist_id));
        assert!(library.playlists.is_empty());
        assert!(library.tracks.contains_key(&track_id));
        assert!(!library.delete_playlist(playlist_id));
    }

    #[test]
    fn removing_library_tracks_cleans_queue_favorites_and_playback_references() {
        let current = track_id(1);
        let removed = track_id(2);
        let retained = track_id(3);
        let mut state = AppState::default();
        state.queue = QueueState {
            tracks: vec![current, removed, retained],
            order: vec![1, 0, 2],
        };
        state.favorites = vec![removed, retained];
        state.playback.current = Some(current);
        state.playback.current_index = 1;

        assert_eq!(
            state.remove_deleted_tracks(&std::collections::HashSet::from([removed])),
            (true, true, true, false)
        );
        assert_eq!(state.queue.tracks, [current, retained]);
        assert_eq!(state.queue.order, [0, 1]);
        assert_eq!(state.favorites, [retained]);
        assert_eq!(state.playback.current, Some(current));
        assert_eq!(state.playback.current_index, 0);

        assert_eq!(
            state.remove_deleted_tracks(&std::collections::HashSet::from([current])),
            (true, false, true, true)
        );
        assert_eq!(state.queue.tracks, [retained]);
        assert_eq!(state.queue.order, [0]);
        assert_eq!(state.playback.current, None);
        assert_eq!(state.playback.status, PlaybackStatus::Stopped);
        assert_eq!(state.playback.current_index, 0);
    }

    #[test]
    fn classified_upsert_detects_new_unchanged_and_updated_sources() {
        let mut library = LibraryState::default();
        let playlist_id = library.create_playlist("Independent", [track_id(9)]);
        let playlist_before_scan = library.playlists[&playlist_id].clone();
        let first = scanned_track("/music/one.mp3", 100);

        assert_eq!(
            library.upsert_scanned_track_classified(&first).unwrap().1,
            TrackUpsertOutcome::New
        );
        assert_eq!(
            library.upsert_scanned_track_classified(&first).unwrap().1,
            TrackUpsertOutcome::Unchanged
        );

        let mut updated_source = first;
        updated_source.source.size = 200;
        let (id, outcome) = library
            .upsert_scanned_track_classified(&updated_source)
            .unwrap();

        assert_eq!(outcome, TrackUpsertOutcome::Updated);
        assert_eq!(library.tracks[&id].sources[0].size, 200);
        assert_eq!(library.playlists[&playlist_id], playlist_before_scan);
    }
}
