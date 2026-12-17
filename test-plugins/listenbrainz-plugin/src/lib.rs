use std::{
    collections::VecDeque,
    fs,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use directories::ProjectDirs;
use keyring::{Entry, Error as KeyringError};
use reqwest::blocking::Client;
use serde::Serialize;
use wiremann_plugin_api::{
    PlaybackState, Plugin, PluginAbiInfo, PluginActivation, PluginError, PluginEvent,
    TrackMetadata, catch_plugin_panic,
    gpui::{
        App, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, WeakEntity,
        Window,
    },
    ui::{PluginTextInput, PluginTextInputState, PluginUiContext, components},
};

const PLUGIN_ID: &str = "org.wiremann.listenbrainz";
const SUBMIT_URL: &str = "https://api.listenbrainz.org/1/submit-listens";
const SCROBBLE_MAX_WAIT: Duration = Duration::from_secs(4 * 60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const RETRY_INTERVAL: Duration = Duration::from_secs(30);

struct ListenBrainzPlugin {
    state: Arc<PluginState>,
    runtime: Mutex<Option<PluginRuntime>>,
}

#[derive(Default)]
struct PluginState {
    token: Mutex<Option<String>>,
    view: Mutex<Option<WeakEntity<ListenBrainzView>>>,
}

struct PluginRuntime {
    sender: SyncSender<WorkerMessage>,
    join: JoinHandle<()>,
}

enum WorkerMessage {
    Event(PluginEvent),
    Stop,
}

#[derive(Serialize)]
struct SubmitRequest {
    listen_type: &'static str,
    payload: Vec<ListenPayload>,
}

#[derive(Serialize)]
struct ListenPayload {
    listened_at: u64,
    track_metadata: TrackMetadataPayload,
}

#[derive(Serialize)]
struct TrackMetadataPayload {
    artist_name: String,
    track_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    release_name: Option<String>,
    additional_info: AdditionalInfo,
}

#[derive(Serialize)]
struct AdditionalInfo {
    duration: u64,
    submission_client: &'static str,
    submission_client_version: &'static str,
}

struct ActiveTrack {
    metadata: TrackMetadata,
    last_position: Option<Duration>,
    listened: Duration,
    listened_at: Option<u64>,
    submitted: bool,
}

impl Plugin for ListenBrainzPlugin {
    fn initialize(&self) -> Result<(), PluginError> {
        catch_plugin_panic("initialization", || {
            let entry = credential_entry()?;
            let legacy_path = legacy_token_path()?;
            let token = match entry.get_password() {
                Ok(token) => {
                    remove_legacy_token(&legacy_path)?;
                    Some(token)
                }
                Err(KeyringError::NoEntry) => match read_legacy_token(&legacy_path)? {
                    Some(contents) => {
                        let token = contents.trim().to_owned();
                        if !token.is_empty() {
                            entry.set_password(&token).map_err(|error| {
                                PluginError::new(format!(
                                    "could not migrate token to the operating-system credential store: {error}"
                                ))
                            })?;
                        }
                        remove_legacy_token(&legacy_path)?;
                        (!token.is_empty()).then_some(token)
                    }
                    None => None,
                },
                Err(error) => {
                    return Err(PluginError::new(format!(
                        "could not access the operating-system credential store: {error}"
                    )));
                }
            };
            *lock(&self.state.token) = token;
            Ok(())
        })?
    }

    fn on_enable(
        &self,
        activation: PluginActivation,
        _host: wiremann_plugin_api::PluginHost,
    ) -> Result<(), PluginError> {
        catch_plugin_panic("enable", || {
            let mut runtime = lock(&self.runtime);
            if runtime.is_some() {
                return Err(PluginError::new("ListenBrainz worker is already running"));
            }
            let client = Client::builder()
                .timeout(REQUEST_TIMEOUT)
                .build()
                .map_err(|error| {
                    PluginError::new(format!(
                        "could not create ListenBrainz HTTP client: {error}"
                    ))
                })?;
            let (sender, receiver) = mpsc::sync_channel(64);
            let state = Arc::clone(&self.state);
            let join = thread::Builder::new()
                .name("listenbrainz-plugin".to_owned())
                .spawn(move || {
                    run_worker(receiver, state, client, activation);
                })
                .map_err(|error| {
                    PluginError::new(format!("could not start ListenBrainz worker: {error}"))
                })?;
            *runtime = Some(PluginRuntime { sender, join });
            Ok(())
        })?
    }

    fn on_disable(&self) -> Result<(), PluginError> {
        catch_plugin_panic("disable", || {
            let runtime = lock(&self.runtime).take();
            if let Some(runtime) = runtime {
                let _ = runtime.sender.try_send(WorkerMessage::Stop);
                runtime.join.join().map_err(|_| {
                    PluginError::new("ListenBrainz background worker panicked while stopping")
                })?;
            }
            Ok(())
        })?
    }

    fn on_event(&self, event: PluginEvent) -> Result<(), PluginError> {
        catch_plugin_panic("event callback", || {
            let runtime = lock(&self.runtime);
            let Some(runtime) = runtime.as_ref() else {
                return Ok(());
            };
            runtime
                .sender
                .try_send(WorkerMessage::Event(event))
                .map_err(|error| match error {
                    TrySendError::Full(_) => PluginError::new("ListenBrainz event queue is full"),
                    TrySendError::Disconnected(_) => {
                        PluginError::new("ListenBrainz background worker stopped")
                    }
                })
        })?
    }

    fn shutdown(&self) -> Result<(), PluginError> {
        Ok(())
    }

    fn create_ui_with_context(
        &self,
        cx: &mut App,
        context: PluginUiContext,
    ) -> Result<Option<wiremann_plugin_api::gpui::AnyView>, PluginError> {
        catch_plugin_panic("view creation", || {
            let input = cx.new(PluginTextInputState::new);
            let configured = lock(&self.state.token).is_some();
            let view = cx.new(|_| ListenBrainzView {
                theme: context.theme,
                input,
                state: Arc::clone(&self.state),
                status: if configured {
                    "A user token is saved. Scrobbling runs in the background.".to_owned()
                } else {
                    "Enter your ListenBrainz user token to get started.".to_owned()
                },
            });
            *lock(&self.state.view) = Some(view.downgrade());
            Ok(Some(view.into()))
        })?
    }

    fn on_ui_context_changed(
        &self,
        cx: &mut App,
        context: PluginUiContext,
    ) -> Result<(), PluginError> {
        catch_plugin_panic("UI context update", || {
            if let Some(view) = lock(&self.state.view).clone()
                && view
                    .update(cx, |view, cx| {
                        view.theme = context.theme;
                        cx.notify();
                    })
                    .is_err()
            {
                *lock(&self.state.view) = None;
            }
        })
    }
}

struct ListenBrainzView {
    theme: wiremann_plugin_api::ui::PluginTheme,
    input: Entity<PluginTextInputState>,
    state: Arc<PluginState>,
    status: String,
}

impl Render for ListenBrainzView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let input = self.input.clone();
        let entity = cx.entity();
        let state = Arc::clone(&self.state);
        components::column()
            .p_4()
            .gap_3()
            .child(components::label("ListenBrainz", &theme))
            .child(components::muted_label(
                "Submits a listen after half the track or four minutes of playback.",
                &theme,
            ))
            .child(
                PluginTextInput::new(&self.input, "listenbrainz-token", theme)
                    .placeholder("ListenBrainz user token")
                    .password(),
            )
            .child(components::button(
                "save-listenbrainz-token",
                "Save token",
                &theme,
                move |_, _, cx| {
                    let token = input.read(cx).value().trim().to_owned();
                    input.update(cx, |input, cx| input.set_value("", cx));
                    entity.update(cx, |view, cx| {
                        view.status = "Saving token to the system credential store...".to_owned();
                        cx.notify();
                    });
                    let (sender, receiver) = async_channel::bounded(1);
                    let credential_state = Arc::clone(&state);
                    match std::thread::Builder::new()
                        .name("listenbrainz-credentials".to_owned())
                        .spawn(move || {
                            let _ = sender.send_blocking(save_token(&credential_state, token));
                        }) {
                        Ok(_) => {
                            let view = entity.downgrade();
                            cx.spawn(async move |cx| {
                                if let Ok(result) = receiver.recv().await {
                                    let _ = view.update(cx, |view, cx| {
                                        view.status = match result {
                                            Ok(true) => {
                                                "Token saved. Scrobbling runs in the background."
                                                    .to_owned()
                                            }
                                            Ok(false) => "Token removed.".to_owned(),
                                            Err(error) => format!("Could not save token: {error}"),
                                        };
                                        cx.notify();
                                    });
                                }
                            })
                            .detach();
                        }
                        Err(error) => {
                            entity.update(cx, |view, cx| {
                                view.status =
                                    format!("Could not start credential-store operation: {error}");
                                cx.notify();
                            });
                        }
                    }
                },
            ))
            .child(components::muted_label(self.status.clone(), &theme))
    }
}

fn save_token(state: &PluginState, token: String) -> Result<bool, String> {
    let entry = credential_entry().map_err(|error| error.message)?;
    let Some(token) = (!token.is_empty()).then_some(token) else {
        match entry.delete_credential() {
            Ok(()) => {}
            Err(KeyringError::NoEntry) => {}
            Err(error) => return Err(error.to_string()),
        }
        *lock(&state.token) = None;
        return Ok(false);
    };
    entry.set_password(&token).map_err(|error| {
        format!("could not save token to the operating-system credential store: {error}")
    })?;
    *lock(&state.token) = Some(token);
    Ok(true)
}

fn credential_entry() -> Result<Entry, PluginError> {
    Entry::new("Wiremann ListenBrainz", PLUGIN_ID).map_err(|error| {
        PluginError::new(format!(
            "could not access the operating-system credential store: {error}"
        ))
    })
}

fn legacy_token_path() -> Result<std::path::PathBuf, PluginError> {
    let project = ProjectDirs::from("app", "wiremann", "wiremann")
        .ok_or_else(|| PluginError::new("could not determine the Wiremann config directory"))?;
    Ok(project
        .config_dir()
        .join("plugins")
        .join(PLUGIN_ID)
        .join("user-token"))
}

fn read_legacy_token(path: &std::path::Path) -> Result<Option<String>, PluginError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(PluginError::new(format!(
                "could not inspect the previous ListenBrainz token: {error}"
            )));
        }
    };
    if !metadata.file_type().is_file() {
        return Err(PluginError::new(
            "previous ListenBrainz token is not a regular file; refusing insecure migration",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(PluginError::new(
                "previous ListenBrainz token file permissions are too broad; refusing insecure migration",
            ));
        }
    }
    fs::read_to_string(path).map(Some).map_err(|error| {
        PluginError::new(format!(
            "could not read the previous ListenBrainz token for secure migration: {error}"
        ))
    })
}

fn remove_legacy_token(path: &std::path::Path) -> Result<(), PluginError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(PluginError::new(format!(
            "could not remove the previous plaintext token after migration: {error}"
        ))),
    }
}

fn run_worker(
    receiver: Receiver<WorkerMessage>,
    state: Arc<PluginState>,
    client: Client,
    activation: PluginActivation,
) {
    let mut active_track: Option<ActiveTrack> = None;
    let mut is_playing = false;
    let mut pending: VecDeque<ListenPayload> = VecDeque::new();
    let mut retry_at = Instant::now();

    loop {
        if activation.is_cancelled() {
            break;
        }
        match receiver.recv_timeout(Duration::from_secs(1)) {
            Ok(WorkerMessage::Stop) => break,
            Ok(WorkerMessage::Event(event)) => match event {
                PluginEvent::TrackChanged { track } => {
                    active_track = Some(ActiveTrack {
                        metadata: track,
                        last_position: None,
                        listened: Duration::ZERO,
                        listened_at: None,
                        submitted: false,
                    });
                }
                PluginEvent::PlaybackStateChanged { state } => {
                    is_playing = state == PlaybackState::Playing;
                }
                PluginEvent::PlaybackProgress {
                    track,
                    position,
                    observed_at_unix_seconds,
                } => {
                    if !is_playing {
                        continue;
                    }
                    let is_new_track = active_track
                        .as_ref()
                        .is_none_or(|active| active.metadata.key != track.key);
                    if is_new_track {
                        active_track = Some(ActiveTrack {
                            metadata: track.clone(),
                            last_position: None,
                            listened: Duration::ZERO,
                            listened_at: None,
                            submitted: false,
                        });
                    }
                    let Some(active) = active_track.as_mut() else {
                        continue;
                    };
                    active
                        .listened_at
                        .get_or_insert_with(|| observed_at_unix_seconds);
                    if let Some(previous) = active.last_position
                        && let Some(delta) = position.checked_sub(previous)
                        && delta <= Duration::from_secs(3)
                    {
                        active.listened += delta;
                    }
                    active.last_position = Some(position);
                    let threshold = (active.metadata.duration / 2).min(SCROBBLE_MAX_WAIT);
                    if !active.submitted && !threshold.is_zero() && active.listened >= threshold {
                        active.submitted = true;
                        pending.push_back(listen_payload(active));
                    }
                }
                _ => {}
            },
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }

        if !pending.is_empty() && Instant::now() >= retry_at {
            let token = lock(&state.token).clone();
            if let Some(token) = token {
                match submit_listen(
                    &client,
                    &token,
                    pending.front().expect("queue is non-empty"),
                ) {
                    Ok(()) => {
                        pending.pop_front();
                        retry_at = Instant::now();
                    }
                    Err(error) => {
                        eprintln!("[wiremann-listenbrainz] submission failed: {error}");
                        retry_at = Instant::now() + RETRY_INTERVAL;
                    }
                }
            } else {
                retry_at = Instant::now() + RETRY_INTERVAL;
            }
        }
    }
}

fn listen_payload(active: &ActiveTrack) -> ListenPayload {
    ListenPayload {
        listened_at: active.listened_at.unwrap_or_else(unix_timestamp),
        track_metadata: TrackMetadataPayload {
            artist_name: active.metadata.artists.join(", "),
            track_name: active.metadata.title.clone(),
            release_name: active.metadata.album.clone(),
            additional_info: AdditionalInfo {
                duration: active.metadata.duration.as_secs(),
                submission_client: "wiremann-listenbrainz-plugin",
                submission_client_version: env!("CARGO_PKG_VERSION"),
            },
        },
    }
}

fn submit_listen(client: &Client, token: &str, listen: &ListenPayload) -> Result<(), String> {
    client
        .post(SUBMIT_URL)
        .header("Authorization", format!("Token {token}"))
        .json(&SubmitRequest {
            listen_type: "single",
            payload: vec![ListenPayload {
                listened_at: listen.listened_at,
                track_metadata: TrackMetadataPayload {
                    artist_name: listen.track_metadata.artist_name.clone(),
                    track_name: listen.track_metadata.track_name.clone(),
                    release_name: listen.track_metadata.release_name.clone(),
                    additional_info: AdditionalInfo {
                        duration: listen.track_metadata.additional_info.duration,
                        submission_client: listen.track_metadata.additional_info.submission_client,
                        submission_client_version: listen
                            .track_metadata
                            .additional_info
                            .submission_client_version,
                    },
                },
            }],
        })
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[unsafe(no_mangle)]
pub extern "C" fn wiremann_plugin_abi() -> PluginAbiInfo {
    PluginAbiInfo::current()
}

#[unsafe(no_mangle)]
#[allow(improper_ctypes_definitions)]
pub extern "C" fn wiremann_plugin_create() -> Option<&'static dyn Plugin> {
    std::panic::catch_unwind(|| {
        let plugin = Box::leak(Box::new(ListenBrainzPlugin {
            state: Arc::new(PluginState::default()),
            runtime: Mutex::new(None),
        }));
        plugin as &'static dyn Plugin
    })
    .ok()
}
