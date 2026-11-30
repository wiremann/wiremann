use crate::cacher::ImageKind;
use crate::controller::state::{AppState, PlaybackStatus};
use crate::controller::state::{ImageId, TrackId, TrackSource};
use crate::controller::state::{Playlist, PlaylistId};
use crate::lyrics_manager::Lyrics;
use crate::scanner::metadata::ScannedTrack;
use gpui::RenderImage;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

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
    UpsertTracks(Vec<(ScannedTrack, Option<PlaylistId>)>),
    InsertTracksIntoPlaylist(PlaylistId, Vec<TrackId>),

    AddTrackSource(TrackId, TrackSource),
    RemoveTrackSource(TrackId, PathBuf),

    InsertPlaylist(Playlist),

    ScanStarted,
    Discovered(usize),
    Processed { processed: usize, total: usize },
    ScanFinished,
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
