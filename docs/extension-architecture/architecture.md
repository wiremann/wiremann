# Wiremann extension architecture investigation

## Executive assessment

Making the default shell, Player, Library, and third-party features use one native extension runtime is feasible, but it is a much larger change than adding plugin pages. Wiremann’s current UI is a single GPUI application tree coupled to `Controller`, `AppState`, application globals, and fixed navigation types. Replacing it requires first defining host-owned UI, navigation, and lifecycle contracts; moving code into libraries is secondary.

The proposal should be narrowed in one important way: **normal application UI can be extension-provided, but a small recovery surface and all process/window/audio/runtime ownership should remain in Core.** A shell extension cannot be responsible for explaining that it failed to load. Pulsar’s actual editor uses this kind of fixed host shell; it does not demonstrate a fully replaceable application shell.

Recommended direction:

- Keep native Rust `cdylib`s, the current controlled-build ABI, permanent library mapping, and one runtime for first- and third-party extensions.
- Keep Wiremann’s executable as the composition root. Core retains GPUI application/window setup, audio and workers, `Controller`/`AppState`, settings and paths, event dispatch, extension manager, diagnostics, and recovery UI.
- Move UI responsibility gradually: first host-owned navigation and typed contribution registries, then first-party shell/player/library implementations, then carefully scoped slots. Do not start by extracting every visual component into its own extension.
- Treat plugin-defined GPUI values as a **same-build native boundary**, not a stable SDK. The current proof of concept establishes a narrow matching-build path, not general safety for arbitrary GPUI entity graphs or independently versioned plugins.
- Do not allow arbitrary plugin code on the audio thread, GPUI event-drain path, or in callbacks that must not block. Native extensions remain trusted in-process code and are not crash-isolated.

This report distinguishes **verified source behavior** from **recommendations**. Performance estimates are qualitative; no benchmarks were run.

## 1. Pulsar: verified source findings

Source reviewed at [Far-Beyond-Pulsar/Pulsar-Native `d96044b`](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/tree/d96044b028bfeaae63f1433d2d1cdce8310407a4). Paths below refer to that revision.

### 1.1 It is not a fully extension-supplied editor shell

Pulsar has a substantial extension/plugin system, but its editor window remains host-owned:

- [`crates/editor/ui_core/src/root.rs`](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/blob/d96044b028bfeaae63f1433d2d1cdce8310407a4/crates/editor/ui_core/src/root.rs) defines `PulsarRoot`, which owns `Entity<PulsarApp>`. `EditorWindowShell` supplies the title bar, global toolbar, content wrapper, and multiplayer popover. `PulsarRoot::build` creates `PulsarApp` and the root.
- The app's navigation, drawers, tabs, and editor layout are implemented in `crates/editor/ui_core/src/app/`, rather than supplied by an extension-defined shell.
- The host wraps editor content in GPUI `Root` layers for drawers, modals, and notifications. That root and window lifecycle remain present independently of plugins.

Therefore, Pulsar is useful precedent for **host-defined extension points and plugin-owned editor/panel views**, not evidence that its whole application can boot with no built-in UI or that plugins can replace its top-level shell.

### 1.2 Registration and composition are explicit and host-owned

Pulsar uses typed registration points rather than one general-purpose "extension UI" object:

- `crates/core/plugin_editor_api/src/plugin.rs` defines `EditorPlugin` plus optional capability traits, including `EditorPluginEditor`. The editor capability's `register_editors(&'static self, &mut EditorFactoryRegistry)` passes a host-owned registry to the plugin.
- `crates/core/plugin_editor_api/src/editor_element.rs` defines `EditorFactoryRegistry` and factories. A factory returns `Result<Arc<dyn PanelView>, PluginError>` and receives `PathBuf`, `EditorSettingsSnapshot`, `&mut Window`, and `&mut App`.
- The host calls those factories through `crates/core/plugin_manager/src/editors.rs::create_editor_for_file` / `create_editor`. It resolves the file type and editor ID, identifies the owning plugin, and invokes the factory in the editor task scope.
- `EditorHandle` separates one-time editor initialization/subscriptions from frame-by-frame element construction. A panel's persistent state is retained while its GPUI element tree is rebuilt normally.
- `crates/core/plugin_editor_api/src/panel_restore.rs` defines a host-collected `PanelRestorerRegistry`. Plugins register a restore key and a factory that reconstructs `Arc<dyn PanelView>` from saved data. Unknown restore keys remain dormant so an unavailable plugin's panel can return later. A repeated restore key replaces the earlier registration.
- Other capabilities are similarly focused: for example `EditorPluginStatusbar::statusbar_buttons` in `plugin_editor_api/src/statusbar.rs`. They are not arbitrary additions to a global shell tree.

The `&'static self` editor-registration receiver reflects that factories can capture the plugin instance and that plugin libraries remain mapped. The registry is explicitly handed across the boundary because a process-global registry in the plugin's separately linked crate copy would be private to that DSO.

### 1.3 Plugin identity, dependencies, and activation

- Project plugin descriptors (`crates/core/pulsar_plugins/src/lib.rs`) define stable IDs, root crates, default enablement, provided contracts, and required/optional contracts.
- A plugin root contributes registrations through `PluginBuilder`; registrations carry origin/provenance. This lets the host attribute each contribution to the owning plugin and omit registrations from inactive plugins.
- `crates/core/plugin_manager/src/dependencies.rs::plan_load_order` resolves manifests before plugin construction. Required dependencies must be available and version-compatible; optional dependencies can be absent; cycles and invalid dependency states are reported. Dependencies are ordered before dependents, while unrelated plugins can still load.
- `crates/core/plugin_manager/src/catalog.rs` builds a snapshot of installed plugins, activation, provided/required contracts, contribution summaries, and catalog problems.
- The descriptor/dependency system is not the same as a fully dynamic object graph. Contributions go through host-defined registration types and contracts; plugins are not generally given ownership of another plugin's GPUI entities.

### 1.4 Dynamic load, lifecycle, and failure handling

- `crates/core/plugin_manager/src/loading.rs` separates preparation from installation. Preparation reads/checks library data and loads native libraries; installation constructs the plugin and registers its contributions on the manager-owning thread.
- `PluginManager::load_plugins_from_dir` handles each candidate independently and reports failures without failing the whole host startup. `construct_plugin` calls the plugin's `on_load` hook.
- `crates/core/plugin_manager/src/permanent_library.rs` and `loading.rs` document the permanent-library pattern. The plugin manager deliberately retains dynamic libraries; plugin instances/contribution callbacks can outlive a call site, so the DSO is not unloaded.
- Editor factories and panel restoration failures are returned as `PluginError`/manager errors at their host call sites. The existence of per-plugin diagnostics is not equivalent to process or memory isolation: a fault in native code can still corrupt or terminate the process.
- The editor's shell and core services are not optional plugins. The design has no need to recover from a missing shell extension because there is no shell extension.

### 1.5 What is reusable, and what is not

**Reusable concepts:** manifests separate from code; deterministic IDs; pre-load dependency resolution; host-owned typed registries; explicit contribution provenance; optional/required dependencies; plugin-specific diagnostics; GPUI-thread factories; restore keys; permanent mapping; and capability-based API surfaces.

**Not evidence for Wiremann's central proposal:** Pulsar's project plugins have linked/static and runtime-loaded forms; not every plugin is a standalone editor DSO. Its UI's main shell remains first-party host code. Its engine-specific registries/contracts and broad domain model should not be copied wholesale into a music player. Its extension contribution points are explicit and bounded, not an unrestricted slot protocol.

## 2. Wiremann today: verified boundaries and coupling

### 2.1 Startup and worker ownership

- `src/app/mod.rs::run` loads `SettingsStore`, loads `PluginManager` from `plugin_roots`, publishes the manager as a GPUI global, creates `Application`, opens the main window, starts workers, constructs `Controller`, and creates the `Wiremann` root.
- `src/app/paths.rs::AppPaths` owns cache, config, data, and state paths. The current user plugin root is under the data directory; the bundled root is beside the executable (`src/plugins/mod.rs::plugin_roots`).
- Audio, scanner, cacher, image processor, system integration, and lyrics manager are independently spawned workers. `Controller` (`src/controller/mod.rs`) owns the GPUI `Entity<AppState>` and the Crossbeam senders/receivers used to communicate with those workers.
- `src/app/events.rs::spawn_event_loop` drains controller event channels from a GPUI-associated app task on a 16 ms timer. It handles UI/controller events there and publishes selected owned plugin DTOs to the plugin event service. It must not be made to run extension callbacks.
- The plugin manager has a separate bounded dispatcher and plugin workers (`src/plugins/manager.rs`). Events are published non-blockingly; individual plugin subscriptions route to worker queues. The manager supports disable/shutdown, bounded shutdown waiting, and intentionally retained libraries.

These are good Core seams. Neither `Controller`, `AppState`, worker channels, audio objects, nor `AppPaths` should become extension-facing Rust types.

### 2.2 The current UI is a fixed root, not a component registry

- `src/ui/wiremann/mod.rs::Wiremann` is the main `Render` root. It directly owns GPUI entities for the titlebar, `PlayerPage`, `LibraryPage`, dock, toast manager, keybind overlay, popout player, and saved layout state.
- `Wiremann::new` installs globals (`Page`, `LibraryRoutes`, `PlayerPageHandle`, `Controller`, theme, layout, image cache, and others), creates the page entities, and loads cached app state. The render implementation switches over the closed `Page::{Player, Library}` enum.
- `src/ui/pages/player/mod.rs::PlayerPage` owns queue, lyrics, controls, panel state, resize state, and uses `Controller`, `AppState`, `ImageCache`, theme/settings globals, and player-specific layout state.
- `src/ui/pages/library/mod.rs::LibraryPage` uses the closed `LibraryRoutes` enum and directly owns route-specific entities including the built-in Plugins and Settings sections. The route enum also appears in global keybinds and saved layout state.
- `src/ui/pages/library/dock.rs::Dock` reaches through `Controller`/`AppState` to render and control current playback.

This means "move the view into a DSO" alone does not make a UI replaceable. The first-party UI must stop depending on internal globals and closed route types or receive host-owned facades that provide the required operations.

### 2.3 Existing plugin boundary and GPUI proof

- `crates/wiremann-plugin-api/src/lib.rs` defines `Plugin`, `PluginEvent`, `TrackKey`, `PlaybackState`, `PluginAbiInfo`, and `Plugin::create_ui(&mut gpui::App) -> Result<Option<gpui::AnyView>, _>`.
- Plugin creation, initialization, and event callbacks use the plugin worker path. `create_ui` is explicitly invoked on the GPUI thread by `src/plugins/manager.rs::create_plugin_view`.
- The API currently re-exports `gpui-ce`, and `crates/wiremann-plugin-api/build.rs` includes the pinned GPUI revision/features plus Rust compiler, target, profile, panic strategy, flags, and other Cargo environment inputs in the ABI build fingerprint. Both Wiremann and the API pin WGPUI revision `afcb6bf3c73ed5a33077dc8544d7b6db9cb90619`.
- The independently built sample can return a plugin-defined view that the host displays and interacts with. `src/plugins/tests.rs::independently_built_plugin_view_renders_and_invalidates` tests this controlled build path.

**Limit of evidence:** the integration test demonstrates one view construction/render/click/invalidation/destruction path with matching builds. It does not establish safety for arbitrary cross-DSO GPUI types, state globals, entities shared between plugins, mixed compiler/configuration builds, or any stable ABI guarantee. Host and plugin link separate WGPUI copies; duplicate crate-level globals and GPUI type identity must be treated as risk areas, not assumed to be unified.

The current API's mandatory GPUI dependency and fingerprint also couple even a non-UI plugin to the GPUI build. Thus separately compiling a plugin is currently possible, but broadly compatible binary distribution across unrelated Wiremann updates is not.

## 3. Proposed Core / Extension boundary

### 3.1 Core owns

Keep these services and invariants in the existing application composition root:

- Process entry, GPUI `Application`, native windows, application lifetime, and a minimal fallback/recovery surface.
- Audio engine and real-time callbacks; scanner, database/cache, image and network workers; shutdown ordering.
- `Controller`, `AppState`, persistence, settings, app paths, and host event translation.
- Extension discovery, manifest/version/API/build validation, dependency planning, load diagnostics, enable/disable, worker/task admission, and permanent library retention.
- The host-owned navigation registry, layout/window routing, named-slot resolution, and the lifetime of extension-created GPUI views.
- A narrow service facade: asynchronous playback commands, immutable/owned library DTO queries, events, notifications, per-extension settings/secrets, and explicitly granted network/filesystem operations where needed.

The Core is an implementation boundary, not a thin shell. A native extension can still use arbitrary OS APIs; facade scoping improves API stability and least-privilege ergonomics, but it does not sandbox.

### 3.2 Extension API exposes capabilities, not application internals

Use the existing plugin API as the starting point, not `Controller` or `AppState`. Keep read models and identifiers owned and versioned. Potential capability modules, added only when a real first-party extraction requires them:

| Capability | Candidate surface | Keep private |
|---|---|---|
| Playback | async play/pause/seek/queue commands; current playback snapshot and elapsed/duration values | audio worker handles, Rodio/Symphonia objects, internal command channels |
| Library | owned track/album/artist/playlist summaries; query/pagination; stable opaque IDs | `AppState`, hash maps, cache/database and internal model types |
| Events | subscription tokens for low-rate owned events, delivered on managed background execution | GPUI event-drain and audio receivers |
| UI | host-thread view factory/context and host-owned registration/removal handles | raw mutable `AppState`, window ownership, undocumented GPUI globals |
| Settings/storage | namespaced schema/value store, secret storage separate from ordinary preferences | arbitrary paths or direct config-file writes |
| Notifications | typed user-visible messages/actions marshalled to GPUI | direct access to toast entities |
| Networking/files | capability-specific request or scoped file APIs if required | unbounded general host access masquerading as a sandbox |

Last.fm, downloader, and future audio-analysis needs should drive exact APIs. Do not expose speculative capabilities now. Background callbacks must use bounded host-managed capacity/cancellation and never block the UI event drain. Real-time DSP is a distinct future contract; ordinary extension APIs are unsuitable for it.

### 3.3 Keep the first-party path honest

The intended end state can package first-party UI as native extensions through the same loader and API as third-party UI. However, the host still needs a built-in fallback, and required first-party packages should be treated as a coherent product bundle:

- A missing optional extension disables only its contributions and produces a diagnostic.
- A missing required extension blocks only its dependent extensions.
- If the application shell fails, Core displays recovery UI with the failure reason and options to retry, disable the bad extension, or restore a bundled default.
- Core cannot itself be an extension if it is needed to load extensions or show recovery UI.

## 4. Dependency, activation, and lifecycle model

### 4.1 Dependency rules

Start with explicit manifest dependencies and avoid direct runtime references between extension-owned GPUI objects.

- IDs are stable and namespaced. Required dependencies specify compatible versions and are resolved before constructors run; optional dependencies are either provided through a declared capability or absent.
- Resolve a deterministic DAG. Required dependency failure disables/fails dependents; optional dependency failure does not. Reject duplicate IDs, incompatible versions, missing required capabilities, and cycles with per-extension diagnostics.
- Extension-to-extension contribution is by host-mediated slot contract, not one plugin retaining another plugin's entities or invoking its internal API.
- Avoid having the shell depend on every feature. Shell consumes stable Core navigation/slot registries; optional UI contributors attach to published slots. Core's recovery experience must not depend on the normal shell.
- Do not permit a user to disable an extension while it is a required dependency of an active extension unless the host first disables dependents or presents a clear dependency resolution.

This borrows Pulsar's pre-construction load planning and typed contracts, but Wiremann should not introduce a generalized contract graph until named contribution requirements make it necessary.

### 4.2 Lifecycle and view ownership

Retain permanent DSO mapping. Separate extension state from activation state:

1. Discover manifests and show diagnostics without executing code.
2. Validate target, API/build compatibility, package paths, IDs, version ranges, and dependency graph before library loading.
3. Load and retain the library; create and initialize the extension on an appropriate managed executor.
4. Register host-mediated contributions and subscriptions; activate only after dependencies and host registrations are ready.
5. On disable, close event/task admission first; unregister every contribution/token by owner and activation generation; request cancellation; wait only a bounded time for in-flight work.
6. On the GPUI thread, remove navigation entries and slot content and destroy all extension-owned views/entities before considering deactivation complete. Never drop a GPUI-owned view on a worker.
7. Keep the instance/library mapped for process lifetime. Re-enable must not resurrect stale registrations or duplicate subscriptions; it should use a new activation generation and only resume after prior work is quiescent.
8. On process shutdown, stop admission, disable extensions, remove UI on the GPUI thread, call shutdown on managed workers, and bound waits. A non-cooperating native thread cannot safely be killed; quarantine it and preserve the DSO mapping.

Deactivation cannot guarantee that arbitrary plugin code stopped if it created detached threads or ignored cancellation. The API should encourage host-owned task handles and avoid promising stronger cleanup guarantees than it can enforce.

## 5. UI composition, navigation, and slots

### 5.1 Prefer stable host-owned navigation over enum growth

Replace the closed top-level route only after extracting a host navigation registry:

- Contributions register a stable destination ID, label/icon metadata, grouping/order, and a GPUI-thread view factory.
- Navigation state stores a serialized stable ID plus optional owned route parameters, not a Rust enum variant defined by a particular extension.
- The host resolves the active destination. If its owner is disabled/missing, show a recoverable "destination unavailable" state and retain or safely discard serialized state according to an explicit policy.
- The host owns focus, window, layout, transition, keyboard routing, and the current view lifetime; extensions provide the page body and communicate through service handles.

`LibraryRoutes` currently includes data-bearing routes (`Album(id)`, `Artist(id)`, `Playlist(id)`) and is persisted in layout state. A migration must preserve those parameter shapes and handle unknown route IDs rather than serializing GPUI types or plugin Rust enums.

### 5.2 Make slots explicit, versioned extension points

Named slots can support customizability without allowing arbitrary object graphs. Model a slot as a host-owned contract with:

- A namespaced owner and slot ID, contract/schema version, purpose, and whether it accepts zero/one/many contributions.
- A UI-thread factory contract that produces a view from an owned slot context/snapshot, never from internal `AppState`.
- Stable contribution IDs, owner IDs, optional ordering constraints, and conflict policy (e.g. exclusive replacement versus ordered additive composition).
- Host-defined fallback when the slot owner or contributor is absent or fails.
- Host-maintained registration handles and activation generations so disabling an owner/contributor removes its items and destroys corresponding views on the GPUI thread.

Examples might be `player.artwork-overlay`, `player.transport-controls`, or `library.sidebar.items`. The host resolves deterministic ordering and reports duplicate/exclusive conflicts. A missing optional contribution is simply omitted. A replacement contribution should be explicit and user-visible; silently allowing "last registration wins" would make behavior depend on load order.

Do not make every visual subcomponent a plugin by default. Keep tightly coupled, high-frequency internal rendering as ordinary components inside the owning first-party extension. Slots are appropriate where user customization or cross-extension composition is a real requirement.

## 6. GPUI / DSO constraints

### Verified

- The current API directly returns `gpui::AnyView`; its documented contract says creation and destruction occur on the GPUI thread.
- The build fingerprint covers WGPUI revision/features and compiler/build environment.
- The independent sample's matching-build test verifies a basic view can be created, rendered, interacted with, invalidated, and dropped in this setup.
- Pulsar also returns dynamic plugin-created GPUI panels (`Arc<dyn PanelView>`) and requires matching native dependencies; its panel API passes host GPUI `Window`/`App` and host services across the boundary.

### Risks not settled by the proof of concept

- A GPUI `AnyView`, trait-object vtable, closure, entity, callback, and destructor can refer to plugin text/data. Permanent library mapping preserves code addresses, but does not prove that the two copies of GPUI agree on type identity, globals, internals, thread checks, or allocator behavior.
- A plugin-created view may use its own GPUI copy for view/entity behavior while being stored/rendered by host code. The current simple path passing does not prove cross-DSO entity observation, global registration, nested host/plugin entity ownership, `Drop`, task scheduling, focus, subscriptions, or multi-window behavior.
- Plugins linking a duplicate GPUI/WGPUI may increase binary size and duplicate process-level state. This cost has not been measured.
- The API's GPUI dependency and whole-build fingerprint mean an event-only extension currently inherits GPUI build coupling. More independently distributable extensions may require separating a GPUI-free runtime API from a UI capability/API or otherwise scoping compatibility fingerprints. That is an open compatibility design, not a reason to weaken current ABI checks.
- A shared GPUI dynamic library could reduce duplicate code/state but requires upstream/build-system support and its own ABI compatibility strategy. It is not automatically safer and should not be attempted just to make the architecture appear modular.

### Guardrails for the UI POC's successor

- Keep every GPUI operation and view/entity destruction on the host's GPUI thread.
- Return owned views only; never let extensions retain host entities or pass them to worker threads.
- Prefer host-owned wrapper entities/factories and explicit owned snapshots/actions over sharing arbitrary GPUI entities across extensions.
- Disable must first prevent new factories/callbacks, then remove views and their subscriptions on GPUI, then complete worker shutdown. Since libraries remain mapped, dropping plugin-defined views remains code-safe only if the exact ABI contract holds; it is not unloading.
- Expand the reproducible DSO integration test to cover multiple views/extensions, nested entities, subscriptions, state invalidation, focus/actions, repeated create/drop, disable with a displayed view, and shutdown. Treat crashes/panics as process-level risks; do not describe native extensions as isolated.

## 7. Performance and reliability

### Expected costs (qualitative)

- Registry lookup and dynamic dispatch are likely negligible relative to GPUI layout/paint, audio decoding, image work, and library queries, but there are no measurements to support numeric claims.
- Each extension adds worker queues/state and potentially a DSO's code/dependencies. A bounded worker pool and bounded per-plugin queues are preferable to one thread per event or per contribution.
- Every rendered slot can add view/entity allocation, layout work, invalidation/subscription work, and possibly duplicated GPUI code. Avoid splitting dense Player subviews into many libraries unless independent customization justifies the cost.
- Additional manifest/dependency resolution is startup work; do discovery/validation before GPUI where possible, but do not execute plugin constructors before ABI checks.
- Disabling many extensions can leave non-cooperating native tasks running. A bounded wait protects host shutdown time but cannot safely reclaim arbitrary stuck threads.

### Failure model

Per-extension failures should be surfaced as diagnostics and should suppress only that extension and its dependents/contributions. Catch unwinding panics at extension-owned callback boundaries when the build uses `panic=unwind`; `panic=abort`, segmentation faults, undefined behavior, deadlocks, and memory corruption remain process-wide risks. Error recovery is not crash isolation.

Keep a Core recovery window that can list extension load/activation failures, retry a load where safe, disable a bad extension for next startup, and restore/launch the bundled shell. Do not allow disabling Core services or the only recovery renderer. A corrupted process cannot be recovered by this UI, so persistence and activation records should be robust to restart.

## 8. Suggested repository structure and migration

Avoid a wholesale workspace split before there is an extension boundary. The current binary can remain the composition root; first-party UI libraries can be extracted one seam at a time.

```text
src/
  app/                 # process/window boot, workers, event bridge
  controller/          # internal app state and worker channels
  plugins/             # retain current manager; evolve toward extension runtime
  ui/                  # migrate gradually behind host navigation/slot interfaces
crates/
  wiremann-plugin-api/ # retain existing ABI/API during early phases
extensions/
  wiremann-shell/      # later: separately built first-party cdylib
  wiremann-player/     # later
  wiremann-library/    # later
  ...                  # only where independent composition is justified
```

Keep extension packages outside the normal host dependency graph so they are built as separate `cdylib`s, but use the same manifest, ABI gate, runtime, and API as third parties. First-party extensions must not receive hidden access to internals that third parties cannot use; the host can still ship them as required product components.

### Staged migration

1. **Stabilize the boundary without moving the shell.** Inventory internal globals used by `PlayerPage`, `LibraryPage`, dock, keybinds, and toasts. Define only the host service/read-model handles required for an extraction. Preserve `Controller` and worker ownership in Core.
2. **Add host-owned navigation and contribution registration.** Replace direct top-level enum switching with stable destination IDs and a host registry. Preserve route parameters/layout state, diagnostics, fallback rendering, and GPUI-thread view lifetime. Keep current pages registered as built-in implementations initially.
3. **Extract one low-risk first-party page to a separate DSO.** Prefer a page with limited global/state coupling; validate independent release build, failure display, enable/disable, view destruction, and process-lifetime mapping before moving Player or Library.
4. **Move Player and Library behind Core service APIs.** Migrate playback/library queries and UI actions away from `Controller`, `AppState`, and host-only globals. Keep audio/DSP and database internals in Core.
5. **Add a small number of named slots.** Start with a concrete independently useful slot (for example an optional player panel). Define ordering, conflict, dependency, and disable semantics before inviting cross-extension contributions.
6. **Make the default shell an extension only after recovery exists.** Core starts with a recovery surface, resolves required bundled shell dependencies, and swaps to the shell when ready. Test absent, incompatible, panic/failure, and disabled-shell cases. If this proves too costly, leave a minimal permanent host shell and allow replaceable inner layouts instead.
7. **Revisit API compatibility after real independent releases.** Decide whether an extension ABI remains exact-build gated or whether GPUI-free and GPUI-facing APIs need distinct compatibility identities. Do not relax the current fingerprint based on the single UI test.

Each stage should preserve the current working plugin manager and event delivery. Moving code from `src/ui` to a crate is not itself a reason to replace the loader, API, package layout, or activation model.

## 9. Decisions still needed

1. Does "replace the application shell" mean replace the normal app layout while retaining a built-in recovery surface, or must every visible UI be replaceable? The latter is not viable when the extension runtime itself fails.
2. Are bundled first-party UI extensions required product components, or may users disable/replace them? Define the exact safe fallback and dependency behavior.
3. Is controlled exact-build compatibility acceptable for third-party UI extensions after every Wiremann update? Current fingerprinting implies rebuild/re-distribution; independent build is not stable binary compatibility.
4. Should GPUI-free background plugins be insulated from WGPUI feature/revision changes, or is one global build fingerprint an intentional policy?
5. Which initial contribution is genuinely valuable enough to justify a named slot? Avoid a general extension-to-extension API until a concrete contributor needs it.
6. What plugin trust/distribution model is expected? Native code is unsandboxed, and integrity/signature policy has not been established by the current loader.
7. What should happen to unavailable navigation state and persisted slot ordering when an extension is removed, downgraded, or re-enabled?

## Source index

### Wiremann

- `src/app/mod.rs::run` — initialization order, workers, controller and `Wiremann` creation, shutdown.
- `src/app/events.rs::spawn_event_loop`, `subscribe_controller_events` — controller-channel drain and plugin event publication.
- `src/app/paths.rs::AppPaths`; `src/plugins/mod.rs::plugin_roots` — path ownership and plugin roots.
- `src/controller/mod.rs::Controller`; `src/controller/state.rs::{AppState, PlaybackState, Track}` — internal playback/library ownership.
- `src/ui/wiremann/mod.rs::{Wiremann::new, Render for Wiremann}` — root entity ownership, globals, fixed top-level page switch.
- `src/ui/pages/player/mod.rs::PlayerPage`; `src/ui/pages/library/mod.rs::{LibraryRoutes, LibraryPage}`; `src/ui/pages/library/dock.rs::Dock` — current page state and controller coupling.
- `crates/wiremann-plugin-api/src/lib.rs::{Plugin, PluginEvent, PluginAbiInfo}`; `crates/wiremann-plugin-api/build.rs` — API and build fingerprint.
- `src/plugins/manager.rs::{PluginManager, create_plugin_view, enable, disable, shutdown}`; `src/plugins/manifest.rs::read_and_validate` — current loading/lifecycle boundary.
- `src/plugins/tests.rs::independently_built_plugin_view_renders_and_invalidates` — matching-build UI proof-of-concept test.

### Pulsar

- [`crates/core/plugin_manager/src/loading.rs`](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/blob/d96044b028bfeaae63f1433d2d1cdce8310407a4/crates/core/plugin_manager/src/loading.rs) — prepare/install and dynamic library loading.
- [`crates/core/plugin_manager/src/dependencies.rs`](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/blob/d96044b028bfeaae63f1433d2d1cdce8310407a4/crates/core/plugin_manager/src/dependencies.rs) — dependency ordering/resolution.
- [`crates/core/plugin_manager/src/editors.rs`](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/blob/d96044b028bfeaae63f1433d2d1cdce8310407a4/crates/core/plugin_manager/src/editors.rs) — host editor creation and factory use.
- [`crates/core/plugin_manager/src/catalog.rs`](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/blob/d96044b028bfeaae63f1433d2d1cdce8310407a4/crates/core/plugin_manager/src/catalog.rs) — catalog and contribution/dependency diagnostics.
- [`crates/core/plugin_editor_api/src/plugin.rs`](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/blob/d96044b028bfeaae63f1433d2d1cdce8310407a4/crates/core/plugin_editor_api/src/plugin.rs), [`editor_element.rs`](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/blob/d96044b028bfeaae63f1433d2d1cdce8310407a4/crates/core/plugin_editor_api/src/editor_element.rs), [`panel_restore.rs`](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/blob/d96044b028bfeaae63f1433d2d1cdce8310407a4/crates/core/plugin_editor_api/src/panel_restore.rs) — plugin capabilities, editor factories, GPUI panel lifecycle, and restore registrations.
- [`crates/editor/ui_core/src/root.rs`](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/blob/d96044b028bfeaae63f1433d2d1cdce8310407a4/crates/editor/ui_core/src/root.rs) — host-owned root and editor window shell.
- [`crates/core/pulsar_plugins/src/builder.rs`](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/blob/d96044b028bfeaae63f1433d2d1cdce8310407a4/crates/core/pulsar_plugins/src/builder.rs) and [`lib.rs`](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/blob/d96044b028bfeaae63f1433d2d1cdce8310407a4/crates/core/pulsar_plugins/src/lib.rs) — origin-tagged plugin registrations and descriptors.
