use std::{
    future::Future,
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crossbeam_channel::{Sender, TrySendError};

use crate::{PluginActivation, PluginError};

/// Host-provided services available for the current plugin activation.
///
/// Requests are delivered to Wiremann's application thread and completed
/// asynchronously. A clone retained past deactivation becomes unusable.
#[derive(Clone)]
pub struct PluginHost {
    plugin_id: Arc<str>,
    activation: PluginActivation,
    requests: Sender<HostRequestEnvelope>,
    tasks: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl PluginHost {
    #[doc(hidden)]
    pub fn new(
        plugin_id: impl Into<Arc<str>>,
        activation: PluginActivation,
        requests: Sender<HostRequestEnvelope>,
    ) -> Self {
        Self {
            plugin_id: plugin_id.into(),
            activation,
            requests,
            tasks: Arc::default(),
        }
    }

    /// Playback controls and a current playback/queue snapshot.
    #[must_use]
    pub fn playback(&self) -> PlaybackService {
        PlaybackService(self.clone())
    }

    /// Paged library queries and playlist/favorite mutations.
    #[must_use]
    pub fn library(&self) -> LibraryService {
        LibraryService(self.clone())
    }

    /// Plugin-private persistent key/value storage.
    #[must_use]
    pub fn storage(&self) -> PluginStorage {
        PluginStorage(self.clone())
    }

    /// Persistent, plugin-scoped preferences and data. Secrets should use an
    /// operating-system credential store rather than this ordinary storage.
    #[must_use]
    pub fn settings(&self) -> PluginStorage {
        self.storage()
    }

    /// Display a user-visible host notification.
    #[must_use]
    pub fn notifications(&self) -> NotificationService {
        NotificationService(self.clone())
    }

    /// Register commands which appear in the plugin manager and are delivered
    /// back to the plugin as `PluginEvent::CommandInvoked`.
    #[must_use]
    pub fn commands(&self) -> CommandService {
        CommandService(self.clone())
    }

    /// Start activation-scoped background work. The task receives a
    /// cancellation context and is signalled when the plugin is deactivated.
    pub fn spawn_background(
        &self,
        name: impl Into<String>,
        task: impl FnOnce(PluginTaskContext) + Send + 'static,
    ) -> Result<(), PluginError> {
        let mut tasks = lock_unpoisoned(&self.tasks);
        self.ensure_active()?;
        let context = PluginTaskContext {
            activation: self.activation.clone(),
        };
        let join = thread::Builder::new()
            .name(format!("plugin-{}-{}", self.plugin_id, name.into()))
            .spawn(move || task(context))
            .map_err(|error| {
                PluginError::new(format!("could not start plugin background task: {error}"))
            })?;
        tasks.push(join);
        Ok(())
    }

    /// Start host-tracked asynchronous work on a plugin-owned background
    /// thread. It is cancelled and joined with the other activation tasks.
    pub fn spawn_background_async<F, Fut>(
        &self,
        name: impl Into<String>,
        task: F,
    ) -> Result<(), PluginError>
    where
        F: FnOnce(PluginTaskContext) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        self.spawn_background(name, move |context| smol::block_on(task(context)))
    }

    /// Signal cancellation and wait briefly for host-tracked tasks to finish.
    ///
    /// Native code cannot be forcibly stopped. Tasks that ignore cancellation
    /// are detached after the grace period; plugin libraries remain mapped for
    /// the lifetime of the process.
    #[doc(hidden)]
    pub fn stop_background_tasks(&self, grace_period: Duration) -> bool {
        let deadline = Instant::now() + grace_period;
        let mut tasks = lock_unpoisoned(&self.tasks);
        let mut all_finished = true;
        for task in tasks.drain(..) {
            while !task.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }
            if task.is_finished() {
                if task.join().is_err() {
                    all_finished = false;
                }
            } else {
                all_finished = false;
                drop(task);
            }
        }
        all_finished
    }

    fn ensure_active(&self) -> Result<(), PluginError> {
        if self.activation.is_cancelled() {
            Err(PluginError::new("plugin activation is no longer active"))
        } else {
            Ok(())
        }
    }

    async fn request(&self, request: HostRequest) -> Result<HostResponse, PluginError> {
        self.ensure_active()?;
        let (reply, response) = async_channel::bounded(1);
        let envelope = HostRequestEnvelope {
            plugin_id: self.plugin_id.to_string(),
            generation: self.activation.generation(),
            request,
            reply,
        };
        match self.requests.try_send(envelope) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                return Err(PluginError::new("Wiremann plugin request queue is full"));
            }
            Err(TrySendError::Disconnected(_)) => {
                return Err(PluginError::new("Wiremann plugin services are unavailable"));
            }
        }
        response
            .recv()
            .await
            .map_err(|_| PluginError::new("Wiremann discarded the plugin request"))?
    }
}

/// Cancellation state passed to host-managed background work.
#[derive(Clone)]
pub struct PluginTaskContext {
    activation: PluginActivation,
}

impl PluginTaskContext {
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.activation.is_cancelled()
    }
}

#[derive(Clone)]
pub struct PlaybackService(PluginHost);

impl PlaybackService {
    pub async fn snapshot(&self) -> Result<PlaybackSnapshot, PluginError> {
        match self.0.request(HostRequest::PlaybackSnapshot).await? {
            HostResponse::Playback(snapshot) => Ok(snapshot),
            _ => Err(unexpected_response()),
        }
    }

    pub async fn execute(&self, command: PlaybackCommand) -> Result<(), PluginError> {
        expect_unit(self.0.request(HostRequest::Playback(command)).await?)
    }
}

#[derive(Clone)]
pub struct LibraryService(PluginHost);

impl LibraryService {
    pub async fn search_tracks(
        &self,
        query: String,
        offset: usize,
        limit: usize,
    ) -> Result<Page<TrackSummary>, PluginError> {
        match self
            .0
            .request(HostRequest::SearchTracks {
                query,
                offset,
                limit,
            })
            .await?
        {
            HostResponse::Tracks(page) => Ok(page),
            _ => Err(unexpected_response()),
        }
    }

    pub async fn tracks(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<Page<TrackSummary>, PluginError> {
        match self
            .0
            .request(HostRequest::ListTracks { offset, limit })
            .await?
        {
            HostResponse::Tracks(page) => Ok(page),
            _ => Err(unexpected_response()),
        }
    }

    pub async fn albums(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<Page<AlbumSummary>, PluginError> {
        match self
            .0
            .request(HostRequest::ListAlbums { offset, limit })
            .await?
        {
            HostResponse::Albums(page) => Ok(page),
            _ => Err(unexpected_response()),
        }
    }

    pub async fn artists(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<Page<ArtistSummary>, PluginError> {
        match self
            .0
            .request(HostRequest::ListArtists { offset, limit })
            .await?
        {
            HostResponse::Artists(page) => Ok(page),
            _ => Err(unexpected_response()),
        }
    }

    pub async fn playlists(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<Page<PlaylistSummary>, PluginError> {
        match self
            .0
            .request(HostRequest::ListPlaylists { offset, limit })
            .await?
        {
            HostResponse::Playlists(page) => Ok(page),
            _ => Err(unexpected_response()),
        }
    }

    pub async fn set_favorite(
        &self,
        track: TrackKey,
        favorite: bool,
    ) -> Result<(), PluginError> {
        expect_unit(
            self.0
                .request(HostRequest::SetFavorite { track, favorite })
                .await?,
        )
    }

    pub async fn create_playlist(
        &self,
        name: String,
        tracks: Vec<TrackKey>,
    ) -> Result<PlaylistKey, PluginError> {
        match self
            .0
            .request(HostRequest::CreatePlaylist { name, tracks })
            .await?
        {
            HostResponse::PlaylistKey(key) => Ok(key),
            _ => Err(unexpected_response()),
        }
    }

    pub async fn add_to_playlist(
        &self,
        playlist: PlaylistKey,
        tracks: Vec<TrackKey>,
    ) -> Result<(), PluginError> {
        expect_unit(
            self.0
                .request(HostRequest::AddToPlaylist { playlist, tracks })
                .await?,
        )
    }

    pub async fn delete_playlist(&self, playlist: PlaylistKey) -> Result<(), PluginError> {
        expect_unit(
            self.0
                .request(HostRequest::DeletePlaylist { playlist })
                .await?,
        )
    }
}

#[derive(Clone)]
pub struct PluginStorage(PluginHost);

impl PluginStorage {
    pub async fn get(&self, key: String) -> Result<Option<Vec<u8>>, PluginError> {
        match self.0.request(HostRequest::StorageGet { key }).await? {
            HostResponse::StorageValue(value) => Ok(value),
            _ => Err(unexpected_response()),
        }
    }

    pub async fn set(&self, key: String, value: Vec<u8>) -> Result<(), PluginError> {
        expect_unit(
            self.0
                .request(HostRequest::StorageSet { key, value })
                .await?,
        )
    }

    pub async fn delete(&self, key: String) -> Result<(), PluginError> {
        expect_unit(self.0.request(HostRequest::StorageDelete { key }).await?)
    }
}

#[derive(Clone)]
pub struct NotificationService(PluginHost);

impl NotificationService {
    pub async fn show(
        &self,
        level: NotificationLevel,
        message: String,
    ) -> Result<(), PluginError> {
        expect_unit(
            self.0
                .request(HostRequest::Notify { level, message })
                .await?,
        )
    }
}

#[derive(Clone)]
pub struct CommandService(PluginHost);

impl CommandService {
    pub async fn register(&self, id: String, label: String) -> Result<(), PluginError> {
        expect_unit(
            self.0
                .request(HostRequest::RegisterCommand { id, label })
                .await?,
        )
    }

    pub async fn unregister(&self, id: String) -> Result<(), PluginError> {
        expect_unit(
            self.0
                .request(HostRequest::UnregisterCommand { id })
                .await?,
        )
    }
}

fn expect_unit(response: HostResponse) -> Result<(), PluginError> {
    match response {
        HostResponse::Unit => Ok(()),
        _ => Err(unexpected_response()),
    }
}

fn unexpected_response() -> PluginError {
    PluginError::new("Wiremann returned an unexpected plugin service response")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TrackKey(pub [u8; 16]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AlbumKey(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ArtistKey(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlaylistKey(pub [u8; 16]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Playing,
    Paused,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackMetadata {
    pub key: TrackKey,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackSummary {
    pub metadata: TrackMetadata,
    pub favorite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumSummary {
    pub key: AlbumKey,
    pub name: String,
    pub artists: Vec<String>,
    pub duration: Duration,
    pub track_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistSummary {
    pub key: ArtistKey,
    pub name: String,
    pub album_count: usize,
    pub track_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistSummary {
    pub key: PlaylistKey,
    pub name: String,
    pub duration: Duration,
    pub track_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub offset: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackSnapshot {
    pub state: PlaybackState,
    pub current_track: Option<TrackMetadata>,
    pub position: Duration,
    pub volume_percent: u8,
    pub repeat: bool,
    pub shuffle: bool,
    pub queue: Vec<TrackMetadata>,
    pub queue_index: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackCommand {
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    Seek(Duration),
    SetVolumePercent(u8),
    PlayTrack(TrackKey),
    PlayAlbum(AlbumKey),
    PlayArtist(ArtistKey),
    PlayPlaylist(PlaylistKey),
    EnqueueTracks(Vec<TrackKey>),
    ClearQueue,
    SetShuffle(bool),
    SetRepeat(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationLevel {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCommand {
    pub id: String,
    pub label: String,
}

#[doc(hidden)]
pub struct HostRequestEnvelope {
    pub plugin_id: String,
    pub generation: u64,
    pub request: HostRequest,
    pub reply: async_channel::Sender<Result<HostResponse, PluginError>>,
}

#[doc(hidden)]
pub enum HostRequest {
    PlaybackSnapshot,
    Playback(PlaybackCommand),
    SearchTracks {
        query: String,
        offset: usize,
        limit: usize,
    },
    ListTracks {
        offset: usize,
        limit: usize,
    },
    ListAlbums {
        offset: usize,
        limit: usize,
    },
    ListArtists {
        offset: usize,
        limit: usize,
    },
    ListPlaylists {
        offset: usize,
        limit: usize,
    },
    SetFavorite {
        track: TrackKey,
        favorite: bool,
    },
    CreatePlaylist {
        name: String,
        tracks: Vec<TrackKey>,
    },
    AddToPlaylist {
        playlist: PlaylistKey,
        tracks: Vec<TrackKey>,
    },
    DeletePlaylist {
        playlist: PlaylistKey,
    },
    StorageGet {
        key: String,
    },
    StorageSet {
        key: String,
        value: Vec<u8>,
    },
    StorageDelete {
        key: String,
    },
    Notify {
        level: NotificationLevel,
        message: String,
    },
    RegisterCommand {
        id: String,
        label: String,
    },
    UnregisterCommand {
        id: String,
    },
}

#[doc(hidden)]
pub enum HostResponse {
    Unit,
    Playback(PlaybackSnapshot),
    Tracks(Page<TrackSummary>),
    Albums(Page<AlbumSummary>),
    Artists(Page<ArtistSummary>),
    Playlists(Page<PlaylistSummary>),
    PlaylistKey(PlaylistKey),
    StorageValue(Option<Vec<u8>>),
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
