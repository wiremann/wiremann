use std::{
    collections::{BTreeMap, HashSet},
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
use wiremann_plugin_api::ui::PluginUiContext;
use wiremann_plugin_api::{
    ABI_SYMBOL, CREATE_SYMBOL, EventTopic, HostRequestEnvelope, PluginAbiFn, PluginAbiInfo,
    PluginCommand, PluginCreateFn, PluginError, PluginEvent,
};

use super::manifest::{PluginManifest, read_and_validate};
use super::worker::{PluginRoute, PluginWorker, QueuedPluginEvent};

const MAX_PLUGINS: usize = 32;
const DISPATCH_QUEUE_CAPACITY: usize = 128;
const HOST_REQUEST_QUEUE_CAPACITY: usize = 128;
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
    sender: Sender<QueuedPluginEvent>,
    accepting: Arc<AtomicBool>,
    dropped: Arc<AtomicU64>,
    sequence: Arc<AtomicU64>,
}

impl PluginEventPublisher {
    /// Queue an event without blocking the caller (including GPUI event-drain).
    #[must_use]
    pub fn publish(&self, event: PluginEvent) -> bool {
        if !self.accepting.load(Ordering::Acquire) {
            return false;
        }

        let sequence = self.sequence.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        match self.sender.try_send(QueuedPluginEvent { sequence, event }) {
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

pub use super::worker::PluginRuntimeState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginStatus {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub icon_path: Option<PathBuf>,
    pub action_label: Option<String>,
    pub package_path: PathBuf,
    pub state: PluginRuntimeState,
    pub desired_enabled: bool,
    pub error: Option<String>,
    pub commands: Vec<PluginCommand>,
}

pub struct PluginManager {
    publisher: PluginEventPublisher,
    host_request_sender: Sender<HostRequestEnvelope>,
    host_requests: Receiver<HostRequestEnvelope>,
    commands: Mutex<BTreeMap<String, Vec<PluginCommand>>>,
    dispatcher_control: Sender<()>,
    dispatcher_done: Receiver<()>,
    dispatcher_join: Mutex<Option<JoinHandle<()>>>,
    roots: Vec<PathBuf>,
    workers: Mutex<Vec<PluginWorker>>,
    routes: Arc<Mutex<Vec<PluginRoute>>>,
    disabled: Mutex<std::collections::BTreeSet<String>>,
    failures: Arc<Mutex<Vec<PluginLoadFailure>>>,
    shutting_down: AtomicBool,
    event_sequence: Arc<AtomicU64>,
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
        Self::load_from_roots_with_disabled(roots, &std::collections::BTreeSet::new())
    }

    #[must_use]
    pub fn load_from_roots_with_disabled(
        roots: &[PathBuf],
        disabled: &std::collections::BTreeSet<String>,
    ) -> Self {
        let failures = Arc::new(Mutex::new(Vec::new()));
        let event_sequence = Arc::new(AtomicU64::new(0));
        let (event_tx, event_rx) = bounded(DISPATCH_QUEUE_CAPACITY);
        let (host_request_tx, host_requests) = bounded(HOST_REQUEST_QUEUE_CAPACITY);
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
                    let enabled = !disabled.contains(&manifest.id);
                    match load_plugin(
                        &package_dir,
                        &manifest,
                        enabled,
                        &failures,
                        Arc::clone(&event_sequence),
                        host_request_tx.clone(),
                    ) {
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

        let (dispatcher_control, dispatcher_control_rx) = bounded(1);
        let (dispatcher_done_tx, dispatcher_done) = bounded(1);
        let dropped = Arc::new(AtomicU64::new(0));
        let dispatcher_dropped = Arc::clone(&dropped);
        let routes = Arc::new(Mutex::new(routes));
        let dispatcher_routes = Arc::clone(&routes);
        let dispatcher_join = match thread::Builder::new()
            .name("plugin-event-dispatch".to_owned())
            .spawn(move || {
                dispatch_events(
                    &event_rx,
                    &dispatcher_control_rx,
                    &dispatcher_routes,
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
            sequence: Arc::clone(&event_sequence),
        };

        Self {
            publisher,
            host_request_sender: host_request_tx,
            host_requests,
            commands: Mutex::new(BTreeMap::new()),
            dispatcher_control,
            dispatcher_done,
            dispatcher_join: Mutex::new(dispatcher_join),
            roots: roots.to_vec(),
            workers: Mutex::new(workers),
            routes,
            disabled: Mutex::new(disabled.clone()),
            failures,
            shutting_down: AtomicBool::new(false),
            event_sequence,
        }
    }

    pub fn publisher(&self) -> PluginEventPublisher {
        self.publisher.clone()
    }

    pub fn take_host_requests(&self) -> impl Iterator<Item = HostRequestEnvelope> + '_ {
        self.host_requests.try_iter()
    }

    pub fn is_generation_active(&self, plugin_id: &str, generation: u64) -> bool {
        lock_unpoisoned(&self.workers)
            .iter()
            .find(|worker| worker.id == plugin_id)
            .is_some_and(|worker| {
                let status = worker.status();
                worker.is_active() && status.generation == generation
            })
    }

    pub fn register_command(
        &self,
        plugin_id: &str,
        generation: u64,
        id: String,
        label: String,
    ) -> Result<(), PluginError> {
        Self::validate_command_text("command id", &id, 80)?;
        Self::validate_command_text("command label", &label, 80)?;
        if !self.is_generation_active(plugin_id, generation) {
            return Err(PluginError::new("plugin activation is no longer active"));
        }
        let routes = lock_unpoisoned(&self.routes);
        let route = routes
            .iter()
            .find(|route| route.plugin_id == plugin_id)
            .ok_or_else(|| PluginError::new("plugin event route is unavailable"))?;
        if !route.topics.contains(&EventTopic::CommandInvoked) {
            return Err(PluginError::new(
                "manifest must declare the command_invoked event topic",
            ));
        }
        let mut commands = lock_unpoisoned(&self.commands);
        let plugin_commands = commands.entry(plugin_id.to_owned()).or_default();
        if plugin_commands.iter().any(|command| command.id == id) {
            return Err(PluginError::new("plugin command id is already registered"));
        }
        plugin_commands.push(PluginCommand { id, label });
        plugin_commands.sort_by(|left, right| left.label.cmp(&right.label));
        Ok(())
    }

    pub fn unregister_command(
        &self,
        plugin_id: &str,
        generation: u64,
        id: &str,
    ) -> Result<(), PluginError> {
        if !self.is_generation_active(plugin_id, generation) {
            return Err(PluginError::new("plugin activation is no longer active"));
        }
        let mut commands = lock_unpoisoned(&self.commands);
        let Some(plugin_commands) = commands.get_mut(plugin_id) else {
            return Ok(());
        };
        plugin_commands.retain(|command| command.id != id);
        if plugin_commands.is_empty() {
            commands.remove(plugin_id);
        }
        Ok(())
    }

    pub fn invoke_command(&self, plugin_id: &str, command_id: &str) -> bool {
        let is_registered = lock_unpoisoned(&self.commands)
            .get(plugin_id)
            .is_some_and(|commands| commands.iter().any(|command| command.id == command_id));
        if !is_registered {
            return false;
        }

        let routes = lock_unpoisoned(&self.routes);
        let Some(route) = routes.iter().find(|route| route.plugin_id == plugin_id) else {
            return false;
        };
        let generation = route.active_generation.load(Ordering::Acquire);
        if generation == 0 {
            return false;
        }
        let sequence = self
            .event_sequence
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        route
            .sender
            .try_send(super::worker::PluginEventEnvelope {
                sequence,
                generation,
                event: PluginEvent::CommandInvoked {
                    command_id: command_id.to_owned(),
                },
            })
            .is_ok()
    }

    pub fn dispatch_host_requests(
        &self,
        controller: &crate::controller::Controller,
        cx: &mut gpui::App,
    ) {
        super::services::dispatch_requests(self, controller, cx);
    }

    pub fn failures(&self) -> Vec<PluginLoadFailure> {
        lock_unpoisoned(&self.failures).clone()
    }

    pub fn is_active(&self, plugin_id: &str) -> bool {
        lock_unpoisoned(&self.workers)
            .iter()
            .find(|worker| worker.id == plugin_id)
            .is_some_and(PluginWorker::is_active)
    }

    pub fn loaded_plugin_count(&self) -> usize {
        lock_unpoisoned(&self.workers).len()
    }

    pub fn plugins(&self) -> Vec<PluginStatus> {
        let mut plugins = Vec::new();
        for worker in lock_unpoisoned(&self.workers).iter() {
            let status = worker.status();
            plugins.push(PluginStatus {
                id: worker.id.clone(),
                name: worker.name.clone(),
                version: worker.version.clone(),
                author: worker.author.clone(),
                description: worker.description.clone(),
                icon_path: worker.icon_path.clone(),
                action_label: worker.action_label.clone(),
                package_path: worker.package_path.clone(),
                state: status.state,
                desired_enabled: status.desired_enabled,
                error: status.error,
                commands: if worker.is_active() {
                    lock_unpoisoned(&self.commands)
                        .get(&worker.id)
                        .cloned()
                        .unwrap_or_default()
                } else {
                    Vec::new()
                },
            });
        }
        plugins.sort_by_key(|plugin| plugin.name.to_lowercase());
        let worker_ids: std::collections::HashSet<_> = lock_unpoisoned(&self.workers)
            .iter()
            .map(|worker| worker.id.clone())
            .collect();
        for failure in lock_unpoisoned(&self.failures).iter() {
            let inferred_id = failure
                .path
                .parent()
                .and_then(Path::parent)
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .map(str::to_owned);
            let id = inferred_id.unwrap_or_else(|| "<unknown>".to_owned());
            if worker_ids.contains(&id) {
                continue;
            }
            if plugins.iter().any(|plugin| plugin.id == id) {
                continue;
            }
            plugins.push(PluginStatus {
                id: id.clone(),
                name: id,
                version: "-".to_owned(),
                author: None,
                description: None,
                icon_path: None,
                action_label: None,
                package_path: failure.path.clone(),
                state: PluginRuntimeState::Failed,
                desired_enabled: false,
                error: Some(failure.message.clone()),
                commands: Vec::new(),
            });
        }
        plugins
    }

    /// Ask an enabled plugin to create its view on the GPUI thread.
    pub fn create_plugin_view(
        &self,
        plugin_id: &str,
        cx: &mut gpui::App,
    ) -> Result<Option<gpui::AnyView>, PluginError> {
        self.create_plugin_view_internal(plugin_id, cx, None)
    }

    pub fn create_plugin_view_with_context(
        &self,
        plugin_id: &str,
        cx: &mut gpui::App,
        context: PluginUiContext,
    ) -> Result<Option<gpui::AnyView>, PluginError> {
        self.create_plugin_view_internal(plugin_id, cx, Some(&context))
    }

    fn create_plugin_view_internal(
        &self,
        plugin_id: &str,
        cx: &mut gpui::App,
        context: Option<&PluginUiContext>,
    ) -> Result<Option<gpui::AnyView>, PluginError> {
        let workers = lock_unpoisoned(&self.workers);
        let worker = workers
            .iter()
            .find(|worker| worker.id == plugin_id)
            .ok_or_else(|| PluginError::new("plugin is not loaded"))?;
        if !worker.is_active() {
            return Err(PluginError::new("plugin is not enabled"));
        }
        let instance = worker.instance;
        drop(workers);

        if let Some(context) = context {
            instance.create_ui_with_context(cx, *context)
        } else {
            instance.create_ui(cx)
        }
    }

    /// Notify active plugins of changed host UI context on the GPUI thread.
    pub fn notify_ui_context_changed(&self, cx: &mut gpui::App, context: PluginUiContext) {
        let plugins: Vec<_> = lock_unpoisoned(&self.workers)
            .iter()
            .filter(|worker| worker.is_active())
            .map(|worker| (worker.instance, worker.package_path.clone()))
            .collect();
        for (plugin, path) in plugins {
            if let Err(error) = plugin.on_ui_context_changed(cx, context) {
                record_failure(
                    &self.failures,
                    PluginLoadFailure::new(
                        path,
                        format!("plugin UI context callback failed: {error}"),
                    ),
                );
            }
        }
    }

    pub fn enable(&self, plugin_id: &str) -> bool {
        let worker = lock_unpoisoned(&self.workers)
            .iter()
            .find(|worker| worker.id == plugin_id)
            .map(|worker| worker.request_enabled(true));
        let Some(sent) = worker else {
            return false;
        };
        if sent {
            lock_unpoisoned(&self.disabled).remove(plugin_id);
        }
        sent
    }

    pub fn disable_plugin(&self, plugin_id: &str) -> bool {
        let worker = lock_unpoisoned(&self.workers)
            .iter()
            .find(|worker| worker.id == plugin_id)
            .map(|worker| worker.request_enabled(false));
        let Some(sent) = worker else {
            return false;
        };
        if sent {
            lock_unpoisoned(&self.disabled).insert(plugin_id.to_owned());
            lock_unpoisoned(&self.commands).remove(plugin_id);
        }

        sent
    }

    /// Remember a disabled preference before loading a newly installed package.
    pub fn remember_disabled(&self, plugin_id: &str) {
        lock_unpoisoned(&self.disabled).insert(plugin_id.to_owned());
    }

    fn validate_command_text(
        field: &str,
        value: &str,
        max_chars: usize,
    ) -> Result<(), PluginError> {
        if value.trim().is_empty()
            || value.chars().count() > max_chars
            || value.chars().any(char::is_control)
        {
            return Err(PluginError::new(format!(
                "{field} must contain 1 to {max_chars} printable characters"
            )));
        }
        Ok(())
    }
    pub fn refresh(&self) -> usize {
        lock_unpoisoned(&self.failures).clear();
        let mut existing: HashSet<String> = lock_unpoisoned(&self.workers)
            .iter()
            .map(|worker| worker.id.clone())
            .collect();
        let mut loaded = 0;

        for root in &self.roots {
            let mut package_dirs = discover_packages(root, &self.failures);
            package_dirs.sort();
            let mut candidates = BTreeMap::<String, Vec<(PathBuf, PluginManifest)>>::new();
            for package_dir in package_dirs {
                match read_and_validate(&package_dir) {
                    Ok(manifest) => candidates
                        .entry(manifest.id.clone())
                        .or_default()
                        .push((package_dir, manifest)),
                    Err(failure) => record_failure(&self.failures, failure),
                }
            }

            for (id, mut versions) in candidates {
                if existing.contains(&id) {
                    continue;
                }
                versions.sort_by(|(_, left), (_, right)| {
                    Version::parse(&right.version)
                        .expect("validated plugin version")
                        .cmp(&Version::parse(&left.version).expect("validated plugin version"))
                });
                for (package_dir, manifest) in versions {
                    let enabled = !lock_unpoisoned(&self.disabled).contains(&manifest.id);
                    match load_plugin(
                        &package_dir,
                        &manifest,
                        enabled,
                        &self.failures,
                        Arc::clone(&self.event_sequence),
                        self.host_request_sender.clone(),
                    ) {
                        Ok((worker, route)) => {
                            existing.insert(worker.id.clone());
                            lock_unpoisoned(&self.workers).push(worker);
                            lock_unpoisoned(&self.routes).push(route);
                            loaded += 1;
                            break;
                        }
                        Err(failure) => record_failure(&self.failures, failure),
                    }
                }
            }
        }
        loaded
    }

    #[cfg(test)]
    pub(super) fn plugin_abi_after_shutdown(&self, plugin_id: &str) -> Option<PluginAbiInfo> {
        let workers = lock_unpoisoned(&self.workers);
        let worker = workers.iter().find(|worker| worker.id == plugin_id)?;
        // SAFETY: the manager deliberately retains this library for process lifetime.
        Some(unsafe { (worker.abi_fn)() })
    }

    /// Disable a plugin for this process without unloading its library.
    pub fn disable(&self, plugin_id: &str) -> bool {
        self.disable_plugin(plugin_id)
    }

    /// Stop event admission and all plugin workers within one bounded deadline.
    pub fn shutdown(&self) {
        if self.shutting_down.swap(true, Ordering::AcqRel) {
            return;
        }
        self.publisher.accepting.store(false, Ordering::Release);
        let deadline = Instant::now() + SHUTDOWN_TIMEOUT;

        {
            let workers = lock_unpoisoned(&self.workers);
            for worker in workers.iter() {
                worker.request_shutdown();
            }
        }

        let _ = self.dispatcher_control.try_send(());
        wait_and_join_dispatcher(
            &self.dispatcher_done,
            &self.dispatcher_join,
            deadline,
            &self.failures,
        );

        let workers = lock_unpoisoned(&self.workers);
        for worker in workers.iter() {
            worker.wait_and_join(deadline, &self.failures);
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
        if plugin_entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with('.'))
        {
            continue;
        }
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
    manifest: &PluginManifest,
    enabled: bool,
    failures: &Arc<Mutex<Vec<PluginLoadFailure>>>,
    event_sequence: Arc<AtomicU64>,
    host_requests: Sender<HostRequestEnvelope>,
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

    let id = manifest.id.clone();
    let name = manifest.name.clone();
    let version = manifest.version.clone();
    let topics = manifest.events.clone();
    let (worker, mut route) = PluginWorker::spawn(
        id.clone(),
        name.clone(),
        version.clone(),
        manifest.author.clone(),
        manifest.description.clone(),
        manifest.icon_path.clone(),
        manifest.action_label.clone(),
        package_dir,
        plugin,
        library,
        #[cfg(test)]
        abi_fn,
        enabled,
        event_sequence,
        host_requests,
        failures,
        &canonical_library,
    )
    .map_err(|message| PluginLoadFailure::new(canonical_library.clone(), message))?;
    route.topics = topics;
    info!(
        id = %id,
        name = %name,
        version = %version,
        "loaded native plugin"
    );
    Ok((worker, route))
}

fn dispatch_events(
    events: &Receiver<QueuedPluginEvent>,
    stop: &Receiver<()>,
    routes: &Arc<Mutex<Vec<PluginRoute>>>,
    dropped: &AtomicU64,
) {
    loop {
        select! {
            recv(stop) -> _ => break,
            recv(events) -> message => {
                let Ok(event) = message else {
                    break;
                };
                let topic = event.event.topic();
                let routes = lock_unpoisoned(routes);
                for route in routes.iter() {
                    if route.topics.contains(&topic) {
                        match route.deliver(QueuedPluginEvent {
                            sequence: event.sequence,
                            event: event.event.clone(),
                        }) {
                            Err(TrySendError::Full(())) => {
                                dropped.fetch_add(1, Ordering::Relaxed);
                                warn!(topic = ?topic, "plugin event queue is full; dropping event");
                            }
                            Err(TrySendError::Disconnected(())) | Ok(()) => {}
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn record_failure(
    failures: &Arc<Mutex<Vec<PluginLoadFailure>>>,
    failure: PluginLoadFailure,
) {
    error!(
        path = %failure.path.display(),
        message = %failure.message,
        "native plugin failed"
    );
    lock_unpoisoned(failures).push(failure);
}

fn wait_and_join_dispatcher(
    done: &Receiver<()>,
    join: &Mutex<Option<JoinHandle<()>>>,
    deadline: Instant,
    failures: &Arc<Mutex<Vec<PluginLoadFailure>>>,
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
                        PathBuf::from("<plugin dispatcher>"),
                        format!(
                            "plugin event dispatcher panicked: {}",
                            panic_message(panic.as_ref())
                        ),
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
                    PathBuf::from("<plugin dispatcher>"),
                    "plugin event dispatcher shutdown deadline exceeded; thread detached"
                        .to_owned(),
                ),
            );
            false
        }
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
