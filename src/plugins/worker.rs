use std::{
    mem::ManuallyDrop,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use crossbeam_channel::{Receiver, Sender, TrySendError, bounded, select_biased};
use libloading::Library;
use tracing::warn;
#[cfg(test)]
use wiremann_plugin_api::PluginAbiFn;
use wiremann_plugin_api::{
    HostRequestEnvelope, Plugin, PluginActivation, PluginError, PluginEvent, PluginHost,
};

use super::manager::{PluginLoadFailure, record_failure};

const EVENT_QUEUE_CAPACITY: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginRuntimeState {
    Initializing,
    Enabling,
    Enabled,
    Disabling,
    Disabled,
    Failed,
    ShuttingDown,
    Stopped,
}

#[derive(Debug, Clone)]
pub(super) struct WorkerStatus {
    pub state: PluginRuntimeState,
    pub desired_enabled: bool,
    pub generation: u64,
    pub error: Option<String>,
}

struct SharedStatus {
    snapshot: WorkerStatus,
}

struct WorkerShared {
    status: Mutex<SharedStatus>,
    active_generation: Arc<AtomicU64>,
    activation_start_sequence: Arc<AtomicU64>,
    activation_cancellation: Mutex<Option<Arc<AtomicBool>>>,
    wake: Sender<()>,
    shutdown_requested: AtomicBool,
}

pub(super) struct PluginWorker {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub icon_path: Option<PathBuf>,
    pub action_label: Option<String>,
    pub package_path: PathBuf,
    pub instance: &'static dyn Plugin,
    shared: Arc<WorkerShared>,
    done: Receiver<()>,
    join: Mutex<Option<JoinHandle<()>>>,
    #[cfg(test)]
    pub abi_fn: PluginAbiFn,
    // Deliberately never dropped: vtables and callbacks point into this DSO.
    _library: ManuallyDrop<Library>,
}

pub(super) struct PluginRoute {
    pub plugin_id: String,
    pub topics: Vec<wiremann_plugin_api::EventTopic>,
    pub active_generation: Arc<AtomicU64>,
    activation_start_sequence: Arc<AtomicU64>,
    pub sender: Sender<PluginEventEnvelope>,
}

pub(super) struct PluginEventEnvelope {
    pub sequence: u64,
    pub generation: u64,
    pub event: PluginEvent,
}

pub(super) struct QueuedPluginEvent {
    pub sequence: u64,
    pub event: PluginEvent,
}

impl PluginWorker {
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        id: String,
        name: String,
        version: String,
        author: Option<String>,
        description: Option<String>,
        icon_path: Option<PathBuf>,
        action_label: Option<String>,
        package_path: &Path,
        plugin: &'static dyn Plugin,
        library: Library,
        #[cfg(test)] abi_fn: PluginAbiFn,
        enabled: bool,
        event_sequence: Arc<AtomicU64>,
        host_requests: Sender<HostRequestEnvelope>,
        failures: &Arc<Mutex<Vec<PluginLoadFailure>>>,
        failure_path: &Path,
    ) -> Result<(Self, PluginRoute), String> {
        let (wake_tx, wake_rx) = bounded(1);
        let (event_tx, event_rx) = bounded(EVENT_QUEUE_CAPACITY);
        let active_generation = Arc::new(AtomicU64::new(0));
        let activation_start_sequence = Arc::new(AtomicU64::new(0));
        let shared = Arc::new(WorkerShared {
            status: Mutex::new(SharedStatus {
                snapshot: WorkerStatus {
                    state: if enabled {
                        PluginRuntimeState::Initializing
                    } else {
                        PluginRuntimeState::Disabled
                    },
                    desired_enabled: enabled,
                    generation: 0,
                    error: None,
                },
            }),
            active_generation: Arc::clone(&active_generation),
            activation_start_sequence: Arc::clone(&activation_start_sequence),
            activation_cancellation: Mutex::new(None),
            wake: wake_tx.clone(),
            shutdown_requested: AtomicBool::new(false),
        });
        let (done_tx, done) = bounded(1);
        let worker_shared = Arc::clone(&shared);
        let worker_failures = Arc::clone(failures);
        let worker_path = failure_path.to_path_buf();
        let worker_id = id.clone();
        let library = ManuallyDrop::new(library);
        let join = thread::Builder::new()
            .name(format!("plugin-{id}"))
            .spawn(move || {
                run_plugin_worker(PluginWorkerContext {
                    plugin,
                    events: event_rx,
                    wake: wake_rx,
                    shared: worker_shared,
                    event_sequence,
                    host_requests,
                    plugin_id: worker_id,
                    failures: worker_failures,
                    failure_path: worker_path,
                });
                let _ = done_tx.send(());
            })
            .map_err(|error| format!("cannot start plugin worker: {error}"))?;

        let route = PluginRoute {
            plugin_id: id.clone(),
            topics: Vec::new(),
            active_generation,
            activation_start_sequence,
            sender: event_tx,
        };
        let worker = Self {
            id,
            name,
            version,
            author,
            description,
            icon_path,
            action_label,
            package_path: package_path.to_path_buf(),
            instance: plugin,
            shared,
            done,
            join: Mutex::new(Some(join)),
            #[cfg(test)]
            abi_fn,
            _library: library,
        };
        Ok((worker, route))
    }

    pub fn status(&self) -> WorkerStatus {
        lock_unpoisoned(&self.shared.status).snapshot.clone()
    }

    pub fn is_active(&self) -> bool {
        self.shared.active_generation.load(Ordering::Acquire) != 0
    }

    pub fn request_enabled(&self, enabled: bool) -> bool {
        if self.shared.shutdown_requested.load(Ordering::Acquire) {
            return false;
        }

        {
            let mut status = lock_unpoisoned(&self.shared.status);
            if status.snapshot.state == PluginRuntimeState::Failed && enabled {
                return false;
            }
            if status.snapshot.desired_enabled == enabled {
                return true;
            }
            status.snapshot.desired_enabled = enabled;
            if !enabled {
                self.invalidate_activation();
                if matches!(
                    status.snapshot.state,
                    PluginRuntimeState::Enabled | PluginRuntimeState::Enabling
                ) {
                    status.snapshot.state = PluginRuntimeState::Disabling;
                }
            } else if status.snapshot.state == PluginRuntimeState::Disabled {
                status.snapshot.state = PluginRuntimeState::Enabling;
            }
        }

        self.wake_worker()
    }

    pub fn request_shutdown(&self) {
        self.shared
            .shutdown_requested
            .store(true, Ordering::Release);
        self.invalidate_activation();
        {
            let mut status = lock_unpoisoned(&self.shared.status);
            status.snapshot.desired_enabled = false;
            if status.snapshot.state != PluginRuntimeState::Failed {
                status.snapshot.state = PluginRuntimeState::ShuttingDown;
            }
        }
        let _ = self.wake_worker();
    }

    pub fn wait_and_join(
        &self,
        deadline: std::time::Instant,
        failures: &Arc<Mutex<Vec<PluginLoadFailure>>>,
    ) -> bool {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        match self.done.recv_timeout(remaining) {
            Ok(()) | Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                if let Some(join) = lock_unpoisoned(&self.join).take()
                    && let Err(panic) = join.join()
                {
                    record_failure(
                        failures,
                        PluginLoadFailure::new(
                            PathBuf::from(format!("<plugin:{}>", self.id)),
                            format!("plugin worker panicked: {}", panic_message(panic.as_ref())),
                        ),
                    );
                    return false;
                }
                true
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                if let Some(join) = lock_unpoisoned(&self.join).take() {
                    drop(join);
                }
                let message = format!(
                    "plugin {} shutdown deadline exceeded; worker detached",
                    self.id
                );
                record_failure(
                    failures,
                    PluginLoadFailure::new(PathBuf::from(format!("<plugin:{}>", self.id)), message),
                );
                warn!(plugin = %self.id, "plugin shutdown deadline exceeded; worker detached");
                false
            }
        }
    }

    fn invalidate_activation(&self) {
        self.shared.active_generation.store(0, Ordering::Release);
        if let Some(cancellation) = lock_unpoisoned(&self.shared.activation_cancellation).as_ref() {
            cancellation.store(true, Ordering::Release);
        }
    }

    fn wake_worker(&self) -> bool {
        match self.shared.wake.try_send(()) {
            Ok(()) | Err(TrySendError::Full(())) => true,
            Err(TrySendError::Disconnected(())) => false,
        }
    }
}

impl PluginRoute {
    pub fn deliver(
        &self,
        queued: QueuedPluginEvent,
    ) -> Result<(), crossbeam_channel::TrySendError<()>> {
        let generation = self.active_generation.load(Ordering::Acquire);
        if generation == 0
            || queued.sequence <= self.activation_start_sequence.load(Ordering::Acquire)
        {
            return Ok(());
        }
        self.sender
            .try_send(PluginEventEnvelope {
                sequence: queued.sequence,
                generation,
                event: queued.event,
            })
            .map_err(|error| match error {
                TrySendError::Full(_) => TrySendError::Full(()),
                TrySendError::Disconnected(_) => TrySendError::Disconnected(()),
            })
    }
}

struct PluginWorkerContext {
    plugin: &'static dyn Plugin,
    events: Receiver<PluginEventEnvelope>,
    wake: Receiver<()>,
    shared: Arc<WorkerShared>,
    event_sequence: Arc<AtomicU64>,
    host_requests: Sender<HostRequestEnvelope>,
    plugin_id: String,
    failures: Arc<Mutex<Vec<PluginLoadFailure>>>,
    failure_path: PathBuf,
}

fn run_plugin_worker(context: PluginWorkerContext) {
    let PluginWorkerContext {
        plugin,
        events,
        wake,
        shared,
        event_sequence,
        host_requests,
        plugin_id,
        failures,
        failure_path,
    } = context;
    let mut initialized = false;
    let mut activation_started = false;
    let mut activation_host: Option<PluginHost> = None;
    let mut generation = 0_u64;
    let mut failed = false;

    loop {
        if shared.shutdown_requested.load(Ordering::Acquire) {
            break;
        }

        let desired_enabled = { lock_unpoisoned(&shared.status).snapshot.desired_enabled };

        if failed {
            wait_for_worker_signal(&wake, &events, &failure_path);
            continue;
        }

        if desired_enabled && !activation_started {
            if !initialized {
                set_state(&shared, PluginRuntimeState::Initializing);
                match plugin.initialize() {
                    Ok(()) => initialized = true,
                    Err(error) => {
                        failed = true;
                        set_failure(
                            &shared,
                            &failures,
                            &failure_path,
                            "plugin initialization failed",
                            &error,
                        );
                        continue;
                    }
                }
            }

            if shared.shutdown_requested.load(Ordering::Acquire) {
                break;
            }
            if !desired_is_enabled(&shared) {
                set_state(&shared, PluginRuntimeState::Disabled);
                continue;
            }

            generation = generation.wrapping_add(1).max(1);
            let cancellation = Arc::new(AtomicBool::new(false));
            *lock_unpoisoned(&shared.activation_cancellation) = Some(Arc::clone(&cancellation));
            set_generation(&shared, generation, PluginRuntimeState::Enabling);

            let activation = PluginActivation::new(generation, cancellation.clone());
            let host =
                PluginHost::new(plugin_id.clone(), activation.clone(), host_requests.clone());
            match plugin.on_enable(activation, host.clone()) {
                Ok(()) => {
                    activation_started = true;
                    activation_host = Some(host.clone());
                    if cancellation.load(Ordering::Acquire)
                        || shared.shutdown_requested.load(Ordering::Acquire)
                        || !desired_is_enabled(&shared)
                    {
                        cancellation.store(true, Ordering::Release);
                        match plugin.on_disable() {
                            Ok(()) => activation_started = false,
                            Err(error) => {
                                activation_started = false;
                                failed = true;
                                set_failure(
                                    &shared,
                                    &failures,
                                    &failure_path,
                                    "plugin disable cleanup failed after activation request changed",
                                    &error,
                                );
                            }
                        }
                        if !failed {
                            set_state(&shared, PluginRuntimeState::Disabled);
                        }
                        host.stop_background_tasks(Duration::from_secs(2));
                        activation_host = None;
                        continue;
                    }

                    let start_sequence = event_sequence.load(Ordering::Acquire);
                    shared
                        .activation_start_sequence
                        .store(start_sequence, Ordering::Release);
                    shared
                        .active_generation
                        .store(generation, Ordering::Release);
                    set_state(&shared, PluginRuntimeState::Enabled);
                }
                Err(error) => {
                    cancellation.store(true, Ordering::Release);
                    let cleanup_error = plugin.on_disable().err();
                    host.stop_background_tasks(Duration::from_secs(2));
                    failed = true;
                    set_failure_with_cleanup(
                        &shared,
                        &failures,
                        &failure_path,
                        "plugin activation failed",
                        &error,
                        cleanup_error,
                    );
                }
            }
            continue;
        }

        if desired_enabled
            && activation_started
            && shared.active_generation.load(Ordering::Acquire) == 0
        {
            set_state(&shared, PluginRuntimeState::Disabling);
            let host = activation_host.take();
            match plugin.on_disable() {
                Ok(()) => {
                    activation_started = false;
                    set_state(&shared, PluginRuntimeState::Disabled);
                }
                Err(error) => {
                    activation_started = false;
                    failed = true;
                    set_failure(
                        &shared,
                        &failures,
                        &failure_path,
                        "plugin disable failed",
                        &error,
                    );
                }
            }
            if let Some(host) = host {
                host.stop_background_tasks(Duration::from_secs(2));
            }
            continue;
        }

        if !desired_enabled && activation_started {
            shared.active_generation.store(0, Ordering::Release);
            cancel_activation(&shared);
            set_state(&shared, PluginRuntimeState::Disabling);
            let host = activation_host.take();
            match plugin.on_disable() {
                Ok(()) => {
                    activation_started = false;
                    set_state(&shared, PluginRuntimeState::Disabled);
                }
                Err(error) => {
                    activation_started = false;
                    failed = true;
                    set_failure(
                        &shared,
                        &failures,
                        &failure_path,
                        "plugin disable failed",
                        &error,
                    );
                }
            }
            if let Some(host) = host {
                host.stop_background_tasks(Duration::from_secs(2));
            }
            continue;
        }

        set_state(&shared, PluginRuntimeState::Disabled);
        if shared.active_generation.load(Ordering::Acquire) != 0 {
            set_state(&shared, PluginRuntimeState::Enabled);
        }
        select_biased! {
            recv(wake) -> _ => {},
            recv(events) -> message => {
                let Ok(envelope) = message else { continue };
                let active_generation = shared.active_generation.load(Ordering::Acquire);
                if envelope.generation != active_generation
                    || active_generation == 0
                    || envelope.sequence <= shared.activation_start_sequence.load(Ordering::Acquire)
                {
                    continue;
                }
                if let Err(error) = plugin.on_event(envelope.event) {
                    shared.active_generation.store(0, Ordering::Release);
                    cancel_activation(&shared);
                    let cleanup_error = plugin.on_disable().err();
                    activation_started = false;
                    failed = true;
                    set_failure_with_cleanup(
                        &shared,
                        &failures,
                        &failure_path,
                        "plugin event callback failed",
                        &error,
                        cleanup_error,
                    );
                }
            }
        }
    }

    shared.active_generation.store(0, Ordering::Release);
    cancel_activation(&shared);
    if activation_started {
        let host = activation_host.take();
        match plugin.on_disable() {
            Ok(()) => {}
            Err(error) => {
                failed = true;
                set_failure(
                    &shared,
                    &failures,
                    &failure_path,
                    "plugin disable failed during process shutdown",
                    &error,
                );
            }
        }
        if let Some(host) = host {
            host.stop_background_tasks(Duration::from_secs(2));
        }
    }
    if initialized && let Err(error) = plugin.shutdown() {
        failed = true;
        set_failure(
            &shared,
            &failures,
            &failure_path,
            "plugin shutdown failed",
            &error,
        );
    }

    if !failed {
        set_state(&shared, PluginRuntimeState::Stopped);
    }
}

fn wait_for_worker_signal(
    wake: &Receiver<()>,
    events: &Receiver<PluginEventEnvelope>,
    failure_path: &Path,
) {
    select_biased! {
        recv(wake) -> _ => {},
        recv(events) -> message => {
            if message.is_ok() {
                warn!(path = %failure_path.display(), "discarded event for failed plugin");
            }
        }
    }
}

fn desired_is_enabled(shared: &WorkerShared) -> bool {
    lock_unpoisoned(&shared.status).snapshot.desired_enabled
}

fn set_state(shared: &WorkerShared, state: PluginRuntimeState) {
    let mut status = lock_unpoisoned(&shared.status);
    if status.snapshot.state != PluginRuntimeState::Failed {
        status.snapshot.state = state;
    }
}

fn set_generation(shared: &WorkerShared, generation: u64, state: PluginRuntimeState) {
    let mut status = lock_unpoisoned(&shared.status);
    status.snapshot.generation = generation;
    if status.snapshot.state != PluginRuntimeState::Failed {
        status.snapshot.state = state;
    }
}

fn set_failure(
    shared: &WorkerShared,
    failures: &Arc<Mutex<Vec<PluginLoadFailure>>>,
    path: &Path,
    phase: &str,
    error: &PluginError,
) {
    set_failure_message(shared, failures, path, format!("{phase}: {error}"));
}

fn set_failure_with_cleanup(
    shared: &WorkerShared,
    failures: &Arc<Mutex<Vec<PluginLoadFailure>>>,
    path: &Path,
    phase: &str,
    error: &PluginError,
    cleanup_error: Option<PluginError>,
) {
    let message = match cleanup_error {
        Some(cleanup_error) => format!("{phase}: {error}; cleanup failed: {cleanup_error}"),
        None => format!("{phase}: {error}"),
    };
    set_failure_message(shared, failures, path, message);
}

fn set_failure_message(
    shared: &WorkerShared,
    failures: &Arc<Mutex<Vec<PluginLoadFailure>>>,
    path: &Path,
    message: String,
) {
    {
        let mut status = lock_unpoisoned(&shared.status);
        status.snapshot.state = PluginRuntimeState::Failed;
        status.snapshot.error = Some(message.clone());
    }
    record_failure(
        failures,
        PluginLoadFailure::new(path.to_path_buf(), message),
    );
}

fn cancel_activation(shared: &WorkerShared) {
    if let Some(cancellation) = lock_unpoisoned(&shared.activation_cancellation).as_ref() {
        cancellation.store(true, Ordering::Release);
    }
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = panic.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = panic.downcast_ref::<String>() {
        message.clone()
    } else {
        "non-string panic payload".to_owned()
    }
}
