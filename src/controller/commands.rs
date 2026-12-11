use crate::cacher::ImageKind;
use crate::controller::events::ScanId;
use crate::controller::state::PlaylistId;
use crate::controller::state::{ImageId, TrackId};
use crate::controller::state::{
    LibraryState, ListenMetrics, PlaybackState, PlaybackStatus, QueueState,
};
use crate::lyrics_manager::Lyrics;
use crate::settings::{AudioFileType, LyricsProvider};
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

pub enum AudioCommand {
    Load(TrackId, PathBuf),
    LoadPaused(TrackId, PathBuf),
    GetPosition,
    CheckTrackEnded,
    Play,
    Pause,
    Stop,
    SetVolume(f32),
    Seek(Duration),
    SetOutputDevice(Option<String>),
}

pub enum ScannerCommand {
    SetFileTypes(BTreeSet<AudioFileType>),
    ScanDir(PathBuf),
    ScanTrack(PathBuf),
    StartNextScan,
}

pub enum ImageProcessorCommand {
    SetOnlineLookupsEnabled(bool),
    SetArtworkFetchEnabled(bool),
    GetThumbnails(HashSet<(TrackId, PathBuf)>, ImageKind),
    GetCurrentAlbumArt(TrackId, PathBuf),
    FetchAlbumArtOnline {
        id: TrackId,
        title: String,
        artist: String,
        album: String,
    },
    PlaylistThumbnail {
        id: PlaylistId,
        tracks: Vec<PathBuf>,
    },
    PlaylistJobFinished(PlaylistId),
}

pub enum CacherCommand {
    GetAppState,

    WriteLibraryState {
        revision: u64,
        state: LibraryState,
    },
    PersistScanLibrary {
        scan_id: ScanId,
        revision: u64,
        state: LibraryState,
    },
    PersistLibraryMutation {
        mutation_id: crate::controller::events::LibraryMutationId,
        revision: u64,
        state: LibraryState,
        queue: QueueState,
        favorites: Vec<TrackId>,
        playback: PlaybackState,
    },
    WritePlaybackState(PlaybackState),
    WriteQueueState(QueueState),
    WriteFavorites(Vec<TrackId>),
    WriteMetrics(ListenMetrics),
    ClearArtworkCache,
    ClearLyricsCache,
    ClearListeningHistory,

    /// Acknowledge that the controller has applied the initial `AppState` loaded
    /// from the cacher. Used to avoid race where pre-load writes overwrite
    /// the persisted state before the controller applies it.
    AckAppStateLoaded,

    GetImage(HashSet<ImageId>, ImageKind),
    WriteImage {
        id: ImageId,
        kind: ImageKind,
        width: u32,
        height: u32,
        image: Vec<u8>,
    },

    GetLyrics(TrackId),
    WriteLyrics(TrackId, Lyrics),
}

pub enum SystemIntegrationCommand {
    SetEnabled(bool),
    SetMetadata {
        title: String,
        artist: String,
        album: String,
        image: Option<(u32, u32, Vec<u8>)>,
        duration: u64,
    },
    SetPosition(Duration),
    SetPlaybackStatus(PlaybackStatus, Duration),
}

pub enum LyricsCommand {
    SetOnlineLookupsEnabled(bool),
    GetLyrics {
        id: TrackId,
        title: String,
        artist: String,
        album: String,
        duration: Duration,
        providers: Vec<LyricsProvider>,
    },
}
