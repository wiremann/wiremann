# Wiremann plugin system: implementation specification

**Status:** architecture reference. The native loader, package validation, lifecycle, core host services and event projections have since been implemented. For the current plugin authoring/API surface, see [plugin-authoring.md](plugin-authoring.md); this document retains design alternatives and proposals that may not describe the current code. See [research.md](research.md) for source-verified Pulsar and Wiremann facts.

## 1. Decisions and constraints

- One native Rust plugin model for first-party and third-party plugins. Both are separate Cargo projects producing platform-specific `cdylib`s, discovered and loaded by the same runtime.
- User-installed plugins work without rebuilding Wiremann. First-party plugins ship as the same package format inside the application distribution.
- Use a Pulsar-style Rust trait-object ABI with a strict compiler/API/build compatibility gate. This is **not** a stable Rust ABI. Do not use `abi_stable`, Stabby, a custom C function-table ABI, WASM, scripting, linker-section registration, or a parallel static-plugin model.
- Libraries stay mapped until process exit. Disable releases activation resources and registrations; it does not unload code. No hot reload in v1.
- Native plugins are trusted in-process code, not sandboxed. The host facade limits accidental coupling, not OS access or malicious behavior.
- No plugin callback runs on GPUI event-drain or audio threads. Background plugin work uses host-owned bounded execution and cancellation; real-time audio processing requires a separate future contract.
- Keep Wiremann internals private: no `Controller`, `AppState`, worker channels, DB handles/SQL, Rodio types, GPUI `App` in core services, or mutable application globals in the general API.

## 2. Package, discovery and manifest

Suggested package:

```text
example-plugin/
  Cargo.toml                 # cdylib; supported toolchain and exact API/build settings
  wiremann-plugin.toml       # discovery-time metadata
  src/lib.rs                 # Rust plugin exports/implementation
  resources/                 # optional plugin-owned assets
```

Plugin discovery roots:

```text
<directory containing Wiremann executable>/plugins/<plugin-id>/<version>/  # bundled
<AppPaths.data>/plugins/<plugin-id>/<version>/                             # user-installed
```

Both roots use the same package layout and runtime. User-installed plugins take precedence over a bundled plugin with the same ID; duplicate IDs in lower-priority roots are reported and skipped. If one root contains multiple versions of an ID, the loader tries versions in descending SemVer order and loads the newest valid/loadable package. A broken higher version is diagnosed and does not prevent trying an older version or the bundled copy.

Each package contains `wiremann-plugin.toml`, `lib/<platform-library-name>`, and optional `resources/`. Build one artifact per supported target using the controlled toolchain, target, panic strategy, API revision and shared dependency features. The loader currently validates `id`, `name`, plugin SemVer, API version, ABI revision, target triple, package-relative library path, declared event names and unknown manifest fields. It canonicalizes the library path and rejects paths resolving outside the package. Runtime ABI/build-hash compatibility is checked before invoking the plugin factory.

Current manifest fields are `id`, `name`, `version`, `api_version`, `abi_revision`, `target`, `library` and `events`. `events` currently accepts `track_changed` and `playback_state_changed`. Plugin dependencies, signatures, declared capabilities and resource access policy are not implemented.

The sample workflow is:

```sh
sh scripts/package-sample-plugin.sh
sh scripts/install-sample-plugin.sh [plugin-root]
sh scripts/run-plugin-smoke.sh
```

The package and host are built in release mode. On Linux the installer defaults to `${XDG_DATA_HOME:-~/.local/share}/wiremann/plugins`, matching the normal user plugin root. Supply an explicit plugin root on other platforms or set `WIREMANN_PLUGIN_DIR` to override discovery. Bundled plugins are placed adjacent to the executable under `plugins/`. The installer currently refuses to overwrite a different version of this sample; remove that sample's old version directory before installing a different version.

Illustrative manifest:

```toml
id = "org.example.listen-history"
name = "Listen History"
version = "1.2.0"
api = "1"
abi_revision = 1
target = "x86_64-unknown-linux-gnu"
library = "lib/wiremann_listen_history.so"
capabilities = ["events", "playback", "commands"]

[[requires]]
id = "org.wiremann.library"
version = "^1.0"
```

Manifest fields: stable reverse-DNS ID; display name; plugin SemVer; supported host API range; ABI/build tag; target triple; platform library path; declared capabilities; optional/required plugin dependencies only if needed. Metadata is readable before constructing the plugin. Validate IDs, versions, target, required files, path containment, API/build tag and dependency graph before library loading. Resolve the declared binary under the package root; reject path traversal and arbitrary search-path/current-directory loading. Compare sidecar metadata with a descriptor exported by the library.

Scan only designated roots. Duplicate IDs across roots are a conflict; the current runtime explicitly prioritizes user-installed packages, reports lower-priority duplicates, and keeps the selected library mapped until process exit. Keep versioned package directories and support libraries/resources isolated per plugin. Updating/removing a mapped DSO takes effect after restart.

Native library loading can execute platform initializers; integrity/trust checks must happen before the OS loader call. A hash proves byte integrity only relative to a trusted expected hash; signatures prove provenance only when their trust root is meaningful. Neither is sandboxing. Defer installer/catalog/signing policy until a distribution trust model is selected.

## 3. ABI, exports and compatibility

Use a small named `extern "C"` entry point for symbol lookup/calling convention, but let it return a native Rust trait object; subsequent API calls use ordinary Rust types. This follows Pulsar's actual design. The ABI is valid only for the controlled compatible build, not arbitrary Rust compilers or versions.

Illustrative boundary (ownership is an unresolved prototype detail):

```rust,ignore
#[repr(C)]
pub struct PluginAbiInfo {
    pub wiremann_major: u32,
    pub abi_revision: u32,
    pub rustc_hash: u64,
    pub build_hash: u64,
}

pub type PluginAbiFn = unsafe extern "C" fn() -> PluginAbiInfo;

#[allow(improper_ctypes_definitions)]
pub type PluginCreateFn = unsafe extern "C" fn()
    -> Option<&'static dyn wiremann_plugin_api::Plugin>;
```

Use namespaced symbol names. The host checks ABI/build information **before** calling plugin trait methods. The constructor wrapper catches panics before returning over `extern "C"`. Exact symbols, ABI fingerprint, return ownership/destruction and panic handling must be proven in Phase 1.

Compatibility versions are distinct:

1. Plugin version: plugin's own SemVer and package update identity.
2. Host API version: event/service/lifecycle semantics supported by host.
3. Rust ABI/build tag: concrete compiler, target, API revision, feature/layout and shared dependency compatibility.

Fingerprint at minimum: rustc release and commit/channel; target triple; relevant linker/build settings; `wiremann-plugin-api` ABI revision and source/package revision; panic strategy; layout-affecting feature flags; versions/features of shared crates whose types cross the boundary, especially WGPUI for UI plugins. Exact rustc/build fingerprint plus manually bumped ABI revision is an acceptable start; a generated build hash is more robust. Reject mismatches before construction and report expected/actual tags plus rebuild guidance. SemVer dependency ranges do not relax an ABI mismatch.

Treat every Rust trait/signature/layout change as ABI-significant. Prefer owned DTOs; references must not outlive a call. Rust allocations, destructors, closures, trait objects, callbacks and GPUI values cross only under the exact build agreement.

Pulsar intentionally leaks its boxed plugin and never drops it. Wiremann must prototype one of:

- plugin-owned process-lifetime instance; shutdown releases subscriptions/tasks/resources, while the small instance remains allocated; simplest boundary;
- host drops the instance after shutdown while keeping the DSO mapped; test allocator identity and cross-DSO destruction under supported builds.

Do not unload: vtables, callbacks, render functions and drop glue may point into the DSO. Keep every library mapped through process exit.

Do not add `abi_stable`/Stabby unless real release experience makes exact-build rebuilds unacceptable. They add a separate FFI-safe type/evolution model without solving event/service semantics, lifecycle, trust, worker shutdown, or GPUI identity. A custom C ABI would require pointer/length layouts, allocator callbacks, opaque handles, function tables, error encodings, callback thread guarantees and safe wrappers—unneeded under the chosen exact-build contract. WASM/scripting is outside the native plugin requirement.

## 4. Plugin API, registration and ownership

The host owns the API crate(s), loader, manager, manifests, statuses, service handles and contribution registries. Plugins depend on the plugin API, not Wiremann's application crate. First-party plugins receive no different runtime privileges.

Illustrative trait shape:

```rust,ignore
pub trait Plugin: Send + Sync + 'static {
    fn manifest(&self) -> PluginManifest;
    fn initialize(&self, host: PluginHost) -> Result<(), PluginError>;
    fn on_enable(&self) -> Result<(), PluginError> { Ok(()) }
    fn on_disable(&self) {}
    fn shutdown(&self) {}
    fn ui(&self) -> Option<&dyn PluginUi> { None }
}
```

Lifecycle responsibilities:

- `initialize`: once per loaded instance; register host subscriptions/services and immutable contribution descriptors. Metadata listing uses the sidecar and does not construct an instance.
- `on_enable`: activate a disabled, initialized plugin after host registrations/admission are prepared.
- `on_disable`: prompt cleanup notification; host closes admission and cancels work before reporting disabled. Host cleanup is authoritative even if plugin code fails.
- `shutdown`: once during application close after disable/quiescence. It cannot veto shutdown.
- No fallible work in `Drop`; hooks must be prompt and never block UI/audio.

`PluginHost` is an opaque cloneable facade. Service handles are cloneable public wrappers over private host-owned channels/dispatchers:

```rust,ignore
pub struct PluginHost {
    events: EventServiceHandle,
    playback: PlaybackServiceHandle,
    library: LibraryServiceHandle,
    notifications: NotificationServiceHandle,
    storage: PluginStorageHandle,
    commands: CommandServiceHandle,
}

impl PluginHost {
    pub fn events(&self) -> EventServiceHandle { self.events.clone() }
    pub fn playback(&self) -> PlaybackServiceHandle { self.playback.clone() }
    pub fn library(&self) -> LibraryServiceHandle { self.library.clone() }
    pub fn notifications(&self) -> NotificationServiceHandle { self.notifications.clone() }
    pub fn storage(&self) -> PluginStorageHandle { self.storage.clone() }
    pub fn commands(&self) -> CommandServiceHandle { self.commands.clone() }
}
```

PluginManager owns each library handle permanently, plugin instance, status, activation generation, registrations, callback/task admission, worker/task handles and diagnostics. Registration tokens carry plugin ID and generation. Dropping a subscription/token requests removal; manager-side disable invalidates every token for that generation regardless of plugin cooperation.

## 5. Lifecycle, load order and error isolation

1. **Discover:** scan explicit versioned roots; parse manifests without instantiating plugins.
2. **Validate:** reject malformed/duplicate IDs, wrong target, API/build mismatch, missing required files/symbol declarations, path escape, dependency missing/incompatibility/cycles. Emit per-plugin diagnostic; continue unrelated plugins.
3. **Verify/prepare:** apply chosen integrity policy and canonicalize paths before loading. Prepare independent candidates off GPUI.
4. **Load:** use `libloading`; resolve required symbols and ABI info; retain `Library` for process lifetime.
5. **Create/initialize:** in deterministic order, compare runtime descriptor to sidecar, construct plugin, provide narrow facade, initialize. Do not do blocking I/O on GPUI. Isolate errors per plugin.
6. **Enable:** install/validate host registrations, open callback admission, invoke enable on plugin control executor.
7. **Disable:** close admissions first; unregister subscriptions/commands; cancel and discard queued host-owned work; signal plugin cancellation; invoke disable on its control executor; wait a bounded grace period for in-flight work; remove/drop GPUI views on GPUI thread; retain instance/library as required by the chosen ownership rule. Re-enable only after previous activation is quiescent.
8. **Application shutdown:** stop new host requests; deactivate plugins; clear registrations; cancel tasks; bounded drain; call shutdown while DSO mapped; remove GPUI entities on GPUI thread; finish app shutdown without waiting indefinitely. Libraries remain mapped through process exit.

No safe general mechanism can terminate arbitrary stuck Rust threads. A plugin that ignores cancellation can occupy its worker permanently: quarantine it, retain the DSO, and do not spawn replacement workers indefinitely. Panics may be caught only with `panic=unwind` at host/plugin boundaries; `panic=abort`, segmentation faults, UB, deadlocks and memory corruption can terminate/hang the process. Do not let unwinds cross a plain `extern "C"` boundary. In-process native plugins are trusted and not crash-isolated.

Start without runtime plugin-to-plugin dependencies. If real first-party requirements appear, resolve required/optional SemVer requirements before initialization, topologically order deterministically, detect cycles, initialize required dependencies first, and fail dependents of missing/incompatible required plugins without blocking unrelated plugins. Shared code belongs in ordinary Cargo API/support crates where possible.

## 6. Events and execution

Wiremann's internal `src/controller/events.rs` contains state/UI values and is not the public event API. Extend the existing controller/event-pump architecture by projecting selected accepted events into owned public DTOs. Keep channels and controller ordering private.

Illustrative public topics:

```rust,ignore
pub enum HostEvent {
    TrackChanged { track: Option<TrackSummary> },
    PlaybackChanged { playback: PlaybackSnapshot },
    LibraryChanged { revision: u64, change: LibraryChange },
    ScanProgress { scan_id: String, processed: u64, total: Option<u64> },
    ScanFinished { scan_id: String, added: u64, updated: u64, errors: u64 },
}

pub trait EventService: Send + Sync {
    fn subscribe(
        &self,
        topics: &[EventTopic],
        callback: Box<dyn Fn(HostEvent) + Send + Sync>,
    ) -> Result<Subscription, HostError>;
}
```

This is a candidate DTO shape, not a claim all topics currently have stable source data. Start with one low-frequency playback/track event and one reliable additional event. Never publish the 16-ms position polling stream by default; a future opt-in position stream must be throttled/coalesced.

Dispatch rules:

- Event source -> host adapter -> nonblocking `try_send` into bounded per-plugin queues. Never call plugin code synchronously from `spawn_event_loop`, `ResHandler`, scanner, GPUI render or audio worker.
- Callbacks are serialized per plugin on host-managed background execution. Do not spawn an unbounded thread per event; do not hold app locks while invoking plugin code.
- Coalesce latest state/progress where semantically safe; drop stale progress; count/report dropped non-coalescible events; preserve required within-plugin ordering.
- Disable closes admission, removes subscriptions, cancels/discards queued work and waits for callbacks only to a bounded deadline. Event DTOs are owned; no GPUI state, internal event refs or worker channels cross the queue.
- Worker choice remains open: one owned callback worker per plugin vs bounded shared pool with per-plugin serialization. Queue capacity, coalescing rules and shutdown grace require measurement.

Audio stays isolated: plugin callbacks never run on Rodio/audio thread. Future audio analysis can consume a bounded off-audio PCM/feature tap. Real-time DSP needs its own stricter no-block/no-allocation contract and is not a background task capability.

## 7. Host services

Service calls enqueue host work or return promptly; plugins must not synchronously wait on GPUI/audio or perform host I/O inside callbacks.

### Playback

```rust,ignore
pub trait PlaybackService: Send + Sync {
    fn snapshot(&self) -> Result<PlaybackSnapshot, HostError>;
    fn submit(&self, command: PlaybackCommand) -> Result<RequestId, HostError>;
}
```

`PlaybackSnapshot`: current track, playback state, position snapshot, volume, queue summary. `PlaybackCommand`: closed host-validated operations (play/pause/next/previous/seek/set volume/queue request). Route mutations through existing controller/audio command path; report eventual result in events. Never expose `Controller`, `AudioCommand`, `Player` or mutable `PlaybackState`.

### Library and track

Expose paged queries and owned DTOs (`TrackSummary`, `AlbumSummary`, `ArtistSummary`) with stable opaque IDs. Route reads/mutations through host-owned models; no `LibraryState`, internal model types, SQL/database handles, cache mapping or `PathBuf` as stable plugin identity. Mutations are explicit, validated host commands (e.g. favorite/playlist edits).

Current scanner `TrackId` derives from title/artist/album and uses scan-record/source mappings (`src/controller/state.rs`). Do not let plugins silently rewrite IDs/fields. Defer metadata enrichment until identity/rekey/merge semantics are decided.

### Notifications, commands, settings/storage, filesystem/network

- Notifications: bounded host-rendered severity/message and optional stable action ID; no plugin GPUI toast object in the core service.
- Commands: stable plugin-namespaced IDs, labels, optional enablement context and handler. Menus/context menus/keybindings reference IDs. Invocation is queued on plugin executor and returns asynchronous result; no callback inline in GPUI click handler.
- Plugin settings/storage: host-owned plugin namespace, key-value or document form, versioned schema, size limits and atomic persistence. Keep secrets/credentials out of generic settings; add credential service only with explicit security policy.
- Native code already has OS filesystem/network access; facade APIs do not enforce permissions. Defer generic HTTP/filesystem wrappers until a real use case and consent/security model exist.

## 8. GPUI extension contract

UI is a required eventual extension, separate from core APIs. Wiremann's pinned WGPUI `Render` is not object-safe (`impl IntoElement` return); `AnyView` erases a concrete `Entity<V>` and render function pointer; `AnyElement` is frame/arena-oriented and must not persist. `App`/`Window` and entity mutation stay on GPUI thread; `App` has `Rc` state and is not Send. `App::spawn` is foreground; `background_executor` is a distinct context.

Candidate UI contract:

```rust,ignore
pub struct NavigationEntry {
    pub id: String,           // namespaced by plugin ID
    pub label: String,
    pub icon: PluginIcon,     // host-supported descriptor
    pub location: UiLocation, // navigation, panel, settings, context-menu contribution
}

pub trait PluginUi: Send + Sync {
    fn navigation_entries(&self) -> Vec<NavigationEntry>;
    fn create_view(
        &self,
        contribution_id: &str,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
        host: PluginHost,
    ) -> Result<gpui::AnyView, PluginError>;
}
```

Plugin concrete view implements `Render`; its factory uses `cx.new(...)` and converts `Entity<MyPanel>` into `AnyView`. Host stores the view only while contribution is active. The DSO must remain mapped while view/entity/render function pointers exist. Create, update and drop GPUI entities only on GPUI thread. Plugin background callbacks update plugin-owned thread-safe state then send bounded invalidation requests through a host UI mailbox; foreground GPUI loop notifies entity. Never send `App`, `Window`, entity update closure, or element tree to plugin worker.

Host owns dynamic navigation/panel/command registries (the current `LibraryRoutes` is a closed enum with fixed entities). Namespaced IDs select contribution factories on GPUI thread. Disable removes navigation/commands and drops the entity on GPUI thread before final shutdown. Plugin settings views reuse this factory/storage model. Context menus invoke command IDs asynchronously, never raw callbacks inline.

**Blocking prototype before UI support:** build a separate DSO against the exact pinned WGPUI revision; create a plugin-defined `Render` entity, convert to `AnyView`, render in host window, exercise click action and host-event invalidation, then drop on UI thread. Verify type identity/statics and linkage. Pulsar shares `wgpui_dylib`/UI libraries; Wiremann's pinned GPUI fork has an ordinary `rlib` target only. If duplicated rlibs are unsafe, establish a controlled shared-WGPUI target/release set or revise UI boundary before API commitment. Do not assume the DSO UI path works just because types compile.

## 9. Phased implementation

### Phase 1 — minimal end-to-end loader/event/lifecycle proof

Separate sample `cdylib` in a test directory; `libloading` manager; named ABI-info, descriptor, create exports; exact host/plugin toolchain/build tag; sidecar manifest; one owned public low-frequency event; bounded serialized plugin worker; retained library handle. Verify discover -> validate -> load -> initialize -> receive event off UI/audio -> shutdown. Per-plugin load/version/missing-symbol/init failures must not abort startup. On shutdown stop admission, remove subscription, signal/cancel, bounded drain, call shutdown and proceed if stuck. Keep manager out of GPUI globals until ownership is clear; wire only minimal startup/close seams. UI excluded.

**Exit:** smoke test/reproducible command observes event delivery and shutdown; DSO stays mapped until process exit; invalid/missing/incompatible test plugin produces diagnostic without preventing host startup.

### Phase 2 — packaging and validation

Implemented baseline: executable-adjacent bundled root plus user data root; user root precedence; versioned package layout and newest-SemVer selection within a root; manifest/path/API/ABI/target validation; per-plugin failures; release-mode sample package/install/smoke scripts. Remaining packaging work: integration with the final application bundler/installer, publication of the API crate for genuinely separate repositories, and a cross-platform install-root resolver. Add signatures only with a real trust root. Add dependency ordering only for an actual requirement.

### Phase 3 — event bus, host services, enablement

Add selected DTO adapters at controller/event-pump boundary; bounded queues, serialization, subscriptions/overflow stats. Add narrow playback and paged library APIs, then notifications, plugin-scoped commands/storage as first plugins need them. Add enable/disable and enforce host-owned cancellation/registration cleanup.

### Phase 4 — GPUI spike and UI slots

Pass the WGPUI DSO identity/lifetime prototype first. Then host-owned dynamic navigation/panel/settings/context-command slots, namespaced contributions and UI mailbox. Test `cx.new`, plugin render, `AnyView`, event update, click command, entity drop and DSO lifetime.

### Phase 5 — first-party bundle and independent third-party workflow

Create shared template and documented toolchain/API versions; per-target builds with fingerprint; package manifest/library/resources/integrity metadata. Bundle first-party artifacts; document user install/update/removal under data path. Test collision/update/rollback/removal/disabled/restart. Mapped libraries are replaced only after restart. Define signing/catalog only if required.

### Phase 6 — add capabilities on demonstrated demand

Add event topics only with ordering/backpressure contracts. Metadata enrichment after track identity/rekey design. Audio analysis after bounded off-audio PCM/feature tap. Real-time DSP separately. Credentials/network services only after consent and secrets policy.

## 10. Validation checklist and unresolved decisions

Validation:

- Validate manifest/API/build before constructor; per-plugin failures do not abort unrelated loading.
- Exercise queue full/coalescing, subscription removal, disable during in-flight callback, panic, missing symbol, ABI mismatch and shutdown deadline.
- Assert plugin callbacks never run on GPUI/audio threads; verify no internal state/channels/database handles cross API.
- Build sample DSO for each supported OS/architecture/profile.
- UI phase validates GPUI identity/statics, `AnyView` lifetime and thread ownership.
- Never claim crash isolation: abort, segfault, memory corruption and non-cooperative stuck code remain process risks.

Decisions required during implementation:

1. Plugin instance ownership: process-lifetime plugin-owned singleton vs host drop after shutdown; test cross-DSO allocator/drop behavior.
2. Exact ABI fingerprint inputs and generated-vs-manual build hash.
3. Shared WGPUI artifact/type identity; blocks UI phase only.
4. Trust/install policy: manually trusted local packages vs signed catalog, and integrity verification placement.
5. Callback worker architecture, queue limits/coalescing semantics and shutdown grace.
6. Whether runtime plugin-to-plugin dependencies are needed.
7. Platform user plugin directories, version layout and restart update semantics.
8. Safe background-to-GPUI invalidation mailbox implementation.

Only the narrow Phase 1 choices—artifact path, first event DTO, ABI/build fingerprint baseline, instance ownership and timeout—block the first milestone. Defer lyrics/yt-dlp as architecture foundations; defer hot unload, plugin store, permissions sandbox, generic network/filesystem capability and real-time DSP.

## 11. Last.fm readiness check

The current public API is not sufficient for correct scrobbling:

- `PluginEvent::TrackChanged` contains only opaque `TrackKey([u8; 16])`; it omits title, artist(s), album and duration. Wiremann's internal `Track` has these fields, but the current event adapter does not copy them into the plugin DTO.
- `PluginEvent::PlaybackStateChanged` contains only Playing/Paused/Stopped. It has no playback position, event timestamp, track identity, or accumulated time actually heard.
- Internal `AudioEvent::Position(Duration)` and `AudioEvent::TrackEnded` exist, but are not exposed through plugin events. Internal listen metrics track elapsed/played time, but no plugin-facing summary is available.
- The plugin receives no host service/facade. There is no plugin-scoped settings/storage API or credential store. A native plugin could access arbitrary files itself, but that is not an acceptable host-managed way to persist Last.fm credentials.

Before implementing Last.fm, add the smallest owned track summary needed by scrobbling (stable track ID, title, artist list, album and duration), plus timing semantics sufficient to distinguish actual played time from paused/seeked time and a reliable end/threshold signal. Add a host-provided per-plugin persistent settings/storage path or API; treat authentication secrets separately from ordinary settings. Decide whether Last.fm HTTP is performed directly by the trusted plugin or through a host networking service. These are concrete API/lifecycle requirements, not reasons to change the native Rust runtime or packaging model.
