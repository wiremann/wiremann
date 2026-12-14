use std::{
    collections::{BTreeMap, HashSet},
    mem::ManuallyDrop,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crossbeam_channel::{Receiver, Sender, TrySendError, bounded, select};
use libloading::Library;
use semver::Version;
use tracing::{error, info, warn};
use wiremann_plugin_api::{
    ABI_SYMBOL, CREATE_SYMBOL, EventTopic, Plugin, PluginAbiFn, PluginAbiInfo, PluginCreateFn,
    PluginEvent,
};

use super::manifest::{PluginManifest, read_and_validate};

const MAX_PLUGINS: usize = 32;
const EVENT_QUEUE_CAPACITY: usize = 32;
const DISPATCH_QUEUE_CAPACITY: usize = 128;
const SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(750);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginLoadFailure {
    pub path: PathBuf,
    pub message: String,
}

impl PluginLoadFailure {
    pub(super) fn new(path: PathBuf, message: String) -> Self {
        Self { path, message }
    }
}

#[derive(Clone)]
pub struct PluginEventPublisher {
    sender: Sender<PluginEvent>,
    accepting: Arc<AtomicBool>,
    dropped: Arc<AtomicU64>,
}

impl PluginEventPublisher {
    /// Queue an event without blocking the caller (including GPUI event-drain).
    #[must_use]
    pub fn publish(&self, event: PluginEvent) -> bool {
        if !self.accepting.load(Ordering::Acquire) {
            return false;
        }

        match self.sender.try_send(event) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                false
            }
            Err(TrySendError::Disconnected(_)) => false,
        }
    }

    #[must_use]
    pub fn dropped_events(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

struct PluginRoute {
    topics: Vec<EventTopic>,
    active: Arc<AtomicBool>,
    sender: Sender<PluginEvent>,
}

struct PluginWorker {
    id: String,
    active: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
    #[cfg(test)]
    abi_fn: PluginAbiFn,
    control: Sender<WorkerControl>,
    done: Receiver<()>,
    join: Mutex<Option<JoinHandle<()>>>,
    // Deliberately never dropped: vtables and callbacks point into this DSO.
    _library: ManuallyDrop<Library>,
}

enum WorkerControl {
    Shutdown,
}

pub struct PluginManager {
    publisher: PluginEventPublisher,
    dispatcher_control: Sender<()>,
    dispatcher_done: Receiver<()>,
    dispatcher_join: Mutex<Option<JoinHandle<()>>>,
    workers: Vec<PluginWorker>,
    failures: Arc<Mutex<Vec<PluginLoadFailure>>>,
    shutting_down: AtomicBool,
}

impl PluginManager {
    /// Discover and load packages under `<root>/<plugin-id>/<version>`.
    ///
    /// Each invalid package is recorded and skipped; it does not fail host startup.
    #[must_use]
    pub fn load_from_root(root: &Path) -> Self {
        Self::load_from_roots(&[root.to_path_buf()])
    }

    /// Load plugin packages from roots in priority order.
    ///
    /// If multiple roots contain the same plugin ID, the first successfully
    /// loaded package wins and later copies are reported as duplicates.
    #[must_use]
    pub fn load_from_roots(roots: &[PathBuf]) -> Self {
        let failures = Arc::new(Mutex::new(Vec::new()));
        let mut package_count = 0;
        let mut workers = Vec::new();
        let mut routes = Vec::new();
        let mut seen_ids = HashSet::new();

        for root in roots {
            let mut package_dirs = discover_packages(root, &failures);
            package_dirs.sort();
            let remaining = MAX_PLUGINS.saturating_sub(package_count);
            if package_dirs.len() > remaining {
                for path in package_dirs.drain(remaining..) {
                    record_failure(
                        &failures,
                        PluginLoadFailure::new(
                            path,
                            format!("plugin limit of {MAX_PLUGINS} packages exceeded"),
                        ),
                    );
                }
            }
            package_count += package_dirs.len();

            let mut candidates = BTreeMap::<String, Vec<(PathBuf, PluginManifest)>>::new();
            for package_dir in package_dirs {
                match read_and_validate(&package_dir) {
                    Ok(manifest) => candidates
                        .entry(manifest.id.clone())
                        .or_default()
                        .push((package_dir, manifest)),
                    Err(failure) => record_failure(&failures, failure),
                }
            }

            for (id, mut versions) in candidates {
                if seen_ids.contains(&id) {
                    record_failure(
                        &failures,
                        PluginLoadFailure::new(
                            versions[0].0.clone(),
                            format!("duplicate plugin id {id:?} in a lower-priority root"),
                        ),
                    );
                    continue;
                }

                versions.sort_by(|(_, left), (_, right)| {
                    Version::parse(&right.version)
                        .expect("validated plugin version")
                        .cmp(&Version::parse(&left.version).expect("validated plugin version"))
                });
                for (package_dir, manifest) in versions {
                    match load_plugin(&package_dir, manifest, &failures) {
                        Ok((worker, route)) => {
                            seen_ids.insert(worker.id.clone());
                            workers.push(worker);
                            routes.push(route);
                            break;
                        }
                        Err(failure) => record_failure(&failures, failure),
                    }
                }
            }
        }

        let (event_tx, event_rx) = bounded(DISPATCH_QUEUE_CAPACITY);
        let (dispatcher_control, dispatcher_control_rx) = bounded(1);
        let (dispatcher_done_tx, dispatcher_done) = bounded(1);
        let dropped = Arc::new(AtomicU64::new(0));
        let dispatcher_dropped = Arc::clone(&dropped);
        let dispatcher_join = match thread::Builder::new()
            .name("plugin-event-dispatch".to_owned())
            .spawn(move || {
                dispatch_events(
                    &event_rx,
                    &dispatcher_control_rx,
                    &routes,
                    &dispatcher_dropped,
                );
                let _ = dispatcher_done_tx.send(());
            }) {
            Ok(join) => Some(join),
            Err(error) => {
                record_failure(
                    &failures,
                    PluginLoadFailure::new(
                        PathBuf::from("<plugin roots>"),
                        format!("failed to start plugin event dispatcher: {error}"),
                    ),
                );
                None
            }
        };

        let accepting = Arc::new(AtomicBool::new(dispatcher_join.is_some()));
        let publisher = PluginEventPublisher {
            sender: event_tx,
            accepting,
            dropped,
        };

        Self {
            publisher,
            dispatcher_control,
            dispatcher_done,
            dispatcher_join: Mutex::new(dispatcher_join),
            workers,
            failures,
            shutting_down: AtomicBool::new(false),
        }
    }

    pub fn publisher(&self) -> PluginEventPublisher {
        self.publisher.clone()
    }

    pub fn failures(&self) -> Vec<PluginLoadFailure> {
        lock_unpoisoned(&self.failures).clone()
    }

    pub fn is_active(&self, plugin_id: &str) -> bool {
        self.workers
            .iter()
            .find(|worker| worker.id == plugin_id)
            .is_some_and(|worker| worker.active.load(Ordering::Acquire))
    }

    pub fn loaded_plugin_count(&self) -> usize {
        self.workers.len()
    }

    #[cfg(test)]
    pub(super) fn plugin_abi_after_shutdown(&self, plugin_id: &str) -> Option<PluginAbiInfo> {
        let worker = self.workers.iter().find(|worker| worker.id == plugin_id)?;
        // SAFETY: the manager deliberately retains this library for process lifetime.
        Some(unsafe { (worker.abi_fn)() })
    }

    /// Disable a plugin permanently for this process and wait only to the deadline.
    pub fn disable(&self, plugin_id: &str) -> bool {
        let Some(worker) = self.workers.iter().find(|worker| worker.id == plugin_id) else {
            return false;
        };
        stop_worker(worker, Instant::now() + SHUTDOWN_TIMEOUT, &self.failures)
    }

    /// Stop event admission and all plugin workers within one bounded deadline.
    pub fn shutdown(&self) {
        if self.shutting_down.swap(true, Ordering::AcqRel) {
            return;
        }
        self.publisher.accepting.store(false, Ordering::Release);
        let deadline = Instant::now() + SHUTDOWN_TIMEOUT;

        for worker in &self.workers {
            request_worker_stop(worker);
        }

        let _ = self.dispatcher_control.try_send(());
        wait_and_join(
            &self.dispatcher_done,
            &self.dispatcher_join,
            deadline,
            "plugin event dispatcher",
            &self.failures,
            PathBuf::from("<plugin dispatcher>"),
        );

        for worker in &self.workers {
            wait_and_join(
                &worker.done,
                &worker.join,
                deadline,
                &format!("plugin {}", worker.id),
                &self.failures,
                PathBuf::from(format!("<plugin:{}>", worker.id)),
            );
        }

        let dropped = self.publisher.dropped_events();
        if dropped > 0 {
            warn!(dropped, "plugin event queue dropped events");
        }
    }
}

impl Drop for PluginManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn discover_packages(root: &Path, failures: &Arc<Mutex<Vec<PluginLoadFailure>>>) -> Vec<PathBuf> {
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            record_failure(
                failures,
                PluginLoadFailure::new(
                    root.to_path_buf(),
                    format!("cannot scan plugin directory: {error}"),
                ),
            );
            return Vec::new();
        }
    };

    let mut packages = Vec::new();
    for plugin_entry in entries {
        let plugin_entry = match plugin_entry {
            Ok(entry) => entry,
            Err(error) => {
                record_failure(
                    failures,
                    PluginLoadFailure::new(root.to_path_buf(), error.to_string()),
                );
                continue;
            }
        };
        let is_directory = match plugin_entry.file_type() {
            Ok(file_type) => file_type.is_dir(),
            Err(error) => {
                record_failure(
                    failures,
                    PluginLoadFailure::new(plugin_entry.path(), error.to_string()),
                );
                continue;
            }
        };
        if !is_directory {
            continue;
        }
        let versions = match std::fs::read_dir(plugin_entry.path()) {
            Ok(versions) => versions,
            Err(error) => {
                record_failure(
                    failures,
                    PluginLoadFailure::new(plugin_entry.path(), error.to_string()),
                );
                continue;
            }
        };
        for version_entry in versions {
            let version_entry = match version_entry {
                Ok(entry) => entry,
                Err(error) => {
                    record_failure(
                        failures,
                        PluginLoadFailure::new(plugin_entry.path(), error.to_string()),
                    );
                    continue;
                }
            };
            match version_entry.file_type() {
                Ok(file_type) if file_type.is_dir() => {
                    packages.push(version_entry.path());
                }
                Ok(_) => {}
                Err(error) => record_failure(
                    failures,
                    PluginLoadFailure::new(version_entry.path(), error.to_string()),
                ),
            }
        }
    }
    packages
}

fn load_plugin(
    package_dir: &Path,
    manifest: PluginManifest,
    failures: &Arc<Mutex<Vec<PluginLoadFailure>>>,
) -> Result<(PluginWorker, PluginRoute), PluginLoadFailure> {
    let library_path = package_dir.join(&manifest.library_path);
    let package_root = package_dir.canonicalize().map_err(|error| {
        PluginLoadFailure::new(
            package_dir.to_path_buf(),
            format!("cannot resolve plugin package directory: {error}"),
        )
    })?;
    let canonical_library = library_path.canonicalize().map_err(|error| {
        PluginLoadFailure::new(
            library_path.clone(),
            format!("cannot resolve plugin library: {error}"),
        )
    })?;
    if !canonical_library.starts_with(&package_root) {
        return Err(PluginLoadFailure::new(
            library_path,
            "plugin library resolves outside its package".to_owned(),
        ));
    }

    // Loading a native library can execute its platform initializers.
    let library = unsafe { Library::new(&canonical_library) }.map_err(|error| {
        PluginLoadFailure::new(
            canonical_library.clone(),
            format!("cannot load plugin library: {error}"),
        )
    })?;

    // Compatibility is checked before looking up or invoking the plugin factory.
    let abi_fn = unsafe { library.get::<PluginAbiFn>(ABI_SYMBOL) }.map_err(|error| {
        PluginLoadFailure::new(
            canonical_library.clone(),
            format!("missing required ABI symbol: {error}"),
        )
    })?;
    let abi_fn = *abi_fn;
    // SAFETY: this symbol has the documented ABI signature and the library is loaded.
    let plugin_abi = unsafe { abi_fn() };
    let host_abi = PluginAbiInfo::current();
    if !plugin_abi.is_compatible_with(host_abi) {
        return Err(PluginLoadFailure::new(
            canonical_library,
            format!("plugin ABI mismatch: plugin {plugin_abi:?}, host {host_abi:?}"),
        ));
    }

    let create_fn = unsafe { library.get::<PluginCreateFn>(CREATE_SYMBOL) }.map_err(|error| {
        PluginLoadFailure::new(
            canonical_library.clone(),
            format!("missing required create symbol: {error}"),
        )
    })?;
    let create_fn = *create_fn;
    // SAFETY: ABI info matched; the plugin contract requires this entry point to
    // catch its own panics and return a process-lifetime instance.
    let plugin = unsafe { create_fn() }.ok_or_else(|| {
        PluginLoadFailure::new(
            canonical_library.clone(),
            "plugin factory returned no instance".to_owned(),
        )
    })?;

    let (event_tx, event_rx) = bounded(EVENT_QUEUE_CAPACITY);
    let (control_tx, control_rx) = bounded(1);
    let (done_tx, done) = bounded(1);
    let active = Arc::new(AtomicBool::new(false));
    let worker_active = Arc::clone(&active);
    let stopping = Arc::new(AtomicBool::new(false));
    let worker_stopping = Arc::clone(&stopping);
    let plugin_id = manifest.id.clone();
    let failure_path = canonical_library.clone();
    let worker_failures = Arc::clone(failures);
    // The leaked plugin instance owns vtables and any callbacks into this image.
    let library = ManuallyDrop::new(library);
    let join = thread::Builder::new()
        .name(format!("plugin-{}", manifest.id))
        .spawn(move || {
            run_plugin_worker(
                plugin,
                &event_rx,
                &control_rx,
                &worker_active,
                &worker_stopping,
                &worker_failures,
                &failure_path,
            );
            let _ = done_tx.send(());
        })
        .map_err(|error| {
            PluginLoadFailure::new(
                canonical_library.clone(),
                format!("cannot start plugin worker: {error}"),
            )
        })?;

    let worker = PluginWorker {
        id: plugin_id,
        active: Arc::clone(&active),
        stopping,
        #[cfg(test)]
        abi_fn,
        control: control_tx,
        done,
        join: Mutex::new(Some(join)),
        _library: library,
    };
    let route = PluginRoute {
        topics: manifest.events,
        active,
        sender: event_tx,
    };
    info!(
        id = %manifest.id,
        name = %manifest.name,
        version = %manifest.version,
        "loaded native plugin"
    );
    Ok((worker, route))
}

fn run_plugin_worker(
    plugin: &'static dyn Plugin,
    events: &Receiver<PluginEvent>,
    control: &Receiver<WorkerControl>,
    active: &AtomicBool,
    stopping: &AtomicBool,
    failures: &Arc<Mutex<Vec<PluginLoadFailure>>>,
    failure_path: &Path,
) {
    match plugin.initialize() {
        Ok(()) if !stopping.load(Ordering::Acquire) => active.store(true, Ordering::Release),
        Ok(()) => {
            active.store(false, Ordering::Release);
            if let Err(error) = plugin.shutdown() {
                record_failure(
                    failures,
                    PluginLoadFailure::new(
                        failure_path.to_path_buf(),
                        format!("plugin shutdown failed: {error}"),
                    ),
                );
            }
            return;
        }
        Err(error) => {
            active.store(false, Ordering::Release);
            record_failure(
                failures,
                PluginLoadFailure::new(
                    failure_path.to_path_buf(),
                    format!("plugin initialization failed: {error}"),
                ),
            );
            if let Err(shutdown_error) = plugin.shutdown() {
                record_failure(
                    failures,
                    PluginLoadFailure::new(
                        failure_path.to_path_buf(),
                        format!(
                            "plugin cleanup after initialization failure failed: {shutdown_error}"
                        ),
                    ),
                );
            }
            return;
        }
    }

    let mut orderly_shutdown = false;
    loop {
        select! {
            recv(control) -> message => {
                if message.is_ok() {
                    orderly_shutdown = true;
                }
                break;
            }
            recv(events) -> message => {
                let Ok(event) = message else {
                    orderly_shutdown = true;
                    break;
                };
                if stopping.load(Ordering::Acquire) || !active.load(Ordering::Acquire) {
                    continue;
                }
                if let Err(error) = plugin.on_event(event) {
                    active.store(false, Ordering::Release);
                    record_failure(
                        failures,
                        PluginLoadFailure::new(
                            failure_path.to_path_buf(),
                            format!("plugin event callback failed: {error}"),
                        ),
                    );
                    orderly_shutdown = true;
                    break;
                }
            }
        }
    }

    active.store(false, Ordering::Release);
    if orderly_shutdown && let Err(error) = plugin.shutdown() {
        record_failure(
            failures,
            PluginLoadFailure::new(
                failure_path.to_path_buf(),
                format!("plugin shutdown failed: {error}"),
            ),
        );
    }
}

fn dispatch_events(
    events: &Receiver<PluginEvent>,
    stop: &Receiver<()>,
    routes: &[PluginRoute],
    dropped: &AtomicU64,
) {
    loop {
        select! {
            recv(stop) -> _ => break,
            recv(events) -> message => {
                let Ok(event) = message else {
                    break;
                };
                let topic = event.topic();
                for route in routes {
                    if route.active.load(Ordering::Acquire) && route.topics.contains(&topic) {
                        match route.sender.try_send(event.clone()) {
                            Err(TrySendError::Full(_)) => {
                                dropped.fetch_add(1, Ordering::Relaxed);
                                warn!(topic = ?topic, "plugin event queue is full; dropping event");
                            }
                            Err(TrySendError::Disconnected(_)) => {
                                route.active.store(false, Ordering::Release);
                            }
                            Ok(()) => {}
                        }
                    }
                }
            }
        }
    }
}

fn stop_worker(
    worker: &PluginWorker,
    deadline: Instant,
    failures: &Arc<Mutex<Vec<PluginLoadFailure>>>,
) -> bool {
    request_worker_stop(worker);
    wait_and_join(
        &worker.done,
        &worker.join,
        deadline,
        &format!("plugin {}", worker.id),
        failures,
        PathBuf::from(format!("<plugin:{}>", worker.id)),
    )
}

fn request_worker_stop(worker: &PluginWorker) {
    worker.active.store(false, Ordering::Release);
    if !worker.stopping.swap(true, Ordering::AcqRel) {
        let _ = worker.control.try_send(WorkerControl::Shutdown);
    }
}

fn wait_and_join(
    done: &Receiver<()>,
    join: &Mutex<Option<JoinHandle<()>>>,
    deadline: Instant,
    label: &str,
    failures: &Arc<Mutex<Vec<PluginLoadFailure>>>,
    path: PathBuf,
) -> bool {
    let remaining = deadline.saturating_duration_since(Instant::now());
    match done.recv_timeout(remaining) {
        Ok(()) | Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
            if let Some(join) = lock_unpoisoned(join).take()
                && let Err(panic) = join.join()
            {
                record_failure(
                    failures,
                    PluginLoadFailure::new(
                        path,
                        format!("{label} thread panicked: {}", panic_message(panic.as_ref())),
                    ),
                );
                return false;
            }
            true
        }
        Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
            if let Some(join) = lock_unpoisoned(join).take() {
                drop(join);
            }
            record_failure(
                failures,
                PluginLoadFailure::new(
                    path,
                    format!("{label} shutdown deadline exceeded; worker detached"),
                ),
            );
            warn!(
                plugin = label,
                "plugin shutdown deadline exceeded; worker detached"
            );
            false
        }
    }
}

fn record_failure(failures: &Arc<Mutex<Vec<PluginLoadFailure>>>, failure: PluginLoadFailure) {
    error!(
        path = %failure.path.display(),
        message = %failure.message,
        "native plugin failed"
    );
    lock_unpoisoned(failures).push(failure);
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
