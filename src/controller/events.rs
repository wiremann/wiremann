use crate::cacher::ImageKind;
use crate::controller::state::PlaylistId;
use crate::controller::state::{AppState, PlaybackStatus};
use crate::controller::state::{ImageId, TrackId, TrackSource};
use crate::lyrics_manager::Lyrics;
use crate::scanner::metadata::ScannedTrack;
use gpui::RenderImage;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

#[derive(Clone, Copy, Hash, Eq, PartialEq, Debug, Default)]
pub struct ScanId(pub Uuid);

#[derive(Clone, Copy, Hash, Eq, PartialEq, Debug)]
pub struct LibraryMutationId(pub Uuid);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanError {
    pub path: Option<PathBuf>,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanResult {
    pub scan_id: ScanId,
    pub source_path: Option<PathBuf>,
    pub files_found: usize,
    pub files_processed: usize,
    pub files_sharing_track_ids: usize,
    pub discovered_tracks: Vec<TrackId>,
    pub new_tracks: Vec<TrackId>,
    pub updated_tracks: Vec<TrackId>,
    pub errors: Vec<ScanError>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ScannedTrackBatchItem {
    pub track: ScannedTrack,
    pub cached_id: Option<TrackId>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum AudioEvent {
    TrackLoaded(TrackId, PathBuf),
    Position(Duration),
    PlaybackStatus(PlaybackStatus),
    TrackEnded,
    OutputDeviceFailed {
        requested_device_id: Option<String>,
        active_device_id: Option<String>,
        error: String,
    },
}

#[derive(Clone, PartialEq, Debug)]
pub enum ScannerEvent {
    UpsertTracks {
        scan_id: Option<ScanId>,
        tracks: Vec<ScannedTrackBatchItem>,
    },

    AddTrackSource(TrackId, TrackSource),
    RemoveTrackSource(TrackId, PathBuf),

    ScanStarted {
        scan_id: ScanId,
        path: PathBuf,
    },
    Discovered {
        scan_id: ScanId,
        discovered: usize,
    },
    ScanFilesFound {
        scan_id: ScanId,
        count: usize,
    },
    Processed {
        scan_id: ScanId,
        processed: usize,
        total: usize,
    },
    TrackImportFinished {
        path: PathBuf,
    },
    ScanWorkFinished {
        scan_id: ScanId,
        errors: Vec<ScanError>,
    },
}

#[derive(Clone, PartialEq, Debug)]
pub enum ImageProcessorEvent {
    InsertAlbumArt(ImageId, Arc<RenderImage>),
    AlbumArtUnavailable(TrackId),
    InsertThumbnails(HashMap<ImageId, Arc<RenderImage>>, ImageKind),
    ThumbnailJobsFinished(Vec<TrackId>, ImageKind),
    InsertPlaylistThumbnail(PlaylistId, ImageId, Arc<RenderImage>),
    PlaylistThumbnailUnavailable(PlaylistId),
    UpdateImageLookup(HashMap<TrackId, ImageId>),
}

#[derive(Clone, PartialEq, Debug)]
pub enum CacherEvent {
    AppState(Box<AppState>),
    MusicSourceRecoveryCompleted {
        operations: Vec<crate::settings::MusicSourceRemovalJournalEntry>,
    },
    MusicSourceRecoveryFailed {
        error: String,
    },
    ScanLibraryPersisted {
        scan_id: ScanId,
        error: Option<String>,
    },
    LibraryMutationPersisted {
        mutation_id: LibraryMutationId,
        error: Option<String>,
    },

    AlbumArt(Arc<RenderImage>),
    Thumbnails(HashMap<ImageId, Arc<RenderImage>>, ImageKind),
    PlaylistThumbnail(ImageId, Arc<RenderImage>),

    Lyrics(TrackId, Option<Lyrics>),
    ArtworkCacheCleared,

    MissingThumbnails(Vec<ImageId>, ImageKind),
    MissingAlbumArt(ImageId),
    MissingPlaylistThumbnail(ImageId),

    MissingLyrics(TrackId),
}

#[derive(Clone, PartialEq, Debug)]
pub enum SystemIntegrationEvent {
    Play,
    Pause,
    PlayPause,
    Next,
    Prev,
    Stop,
    SeekForward(Duration),
    SeekBackward(Duration),
    Position(Duration),
    Volume(f64),
}

#[derive(Clone, PartialEq, Debug)]
pub enum LyricsEvent {
    Lyrics(TrackId, Option<Lyrics>),
}
