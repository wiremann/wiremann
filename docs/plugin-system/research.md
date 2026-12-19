# Plugin architecture: source evidence

Source-backed companion to [implementation.md](implementation.md). This records inspected implementation facts, not proposed API behavior.

**Snapshots:** Pulsar-Native `10250dd5c` (2026-12-12); Wiremann worktree reviewed for this proposal; Wiremann WGPUI pin `afcb6bf3c73ed5a33077dc8544d7b6db9cb90619`. Pulsar first-party repositories were inspected at their submodule commits cited below.

## Pulsar: static roots and dynamic editor libraries

Pulsar has both linked plugin roots and dynamically loaded editor libraries; separate repositories do not imply independent binary distribution.

- `crates/core/pulsar_plugins` defines `PluginDescriptor`, `pulsar-plugin.toml`, project activation, `PluginBuilder`/`Contribution`. Roots call `pulsar_plugins::installed!("pulsar-plugin.toml", build)` with one `build(&mut PluginBuilder)`; contributions are tagged by root origin.
- `plugins/installed` is generated from descriptors and depends/re-exports plugin root crates. Editor with `editor` feature and generated games consume ordinary Cargo dependencies: roots compile into the executable.
- `plugins/linked` includes `render_bps_plugin`; `pulsar_engine/link-plugins` enables `linked_plugins/all`. `plugin_manager::linked::linked_plugins` obtains root IDs from `inventory`; `prepare_plugins_in_dir_except` skips DSOs for already-linked roots.
- Default editor is mixed-mode: render graph plugin statically linked; other installed roots built as DSOs; hub/third-party roots may be DSO-only. Disabling project registrations does not unload linked code or mapped libraries.
- Workspace includes plugin roots plus API/component/feature/editor crates (many are Git submodules), controlling versions/features. A plugin can be independently maintained in Git yet workspace-built and statically linked.

## Pulsar: build, package, discovery and load sequence

- DSO root is both `rlib` and `cdylib`; `dll` feature enables editor API/shared-dylib linkage. Pinned Plugin_Sprites `Cargo.toml`: package `sprites_plugin`, `crate-type = ["cdylib", "rlib"]`, `dll = ["editor", ...]`; `src/lib.rs` invokes same `installed!(..., build)` in either mode and exports DSO entry only under `dll`.
- `tools/plugin_builder` scans `plugins/vendor/*/pulsar-plugin.toml`; checks root's `dll` feature and `cdylib`; builds editor, roots, shared libraries and feature-pin package together to align Cargo features/dependencies. Copies artifacts to `<install>/plugins/editor/`, writes integrity/plugin-lock manifests and removes stale generated artifacts. Options include `--check`, `--only`, `--no-host`, `--out`.
- `crates/core/pulsar_install_layout::InstallLayout::plugins_dir()` is `<install>/plugins/editor`. `plugin_integrity.json` maps filenames to SHA-256; `plugins.lock.json` records source/release metadata. Loader rejects unlisted or hash-mismatched binaries by default. This is integrity, not publisher trust or sandboxing.
- First-party `.github/workflows/release.yml` calls Pulsar reusable `.github/workflows/plugin-release.yml`; builds release `cdylib`s for Linux x86_64, Windows x86_64/ARM64, macOS x86_64/ARM64; publishes library, `.sha256`, and `sdk-versions.json` per target using Pulsar workspace/shared-library SDK. Inspected source does not establish the Hub's full download/install flow.
- Entry: `crates/editor/ui_loading_screen/src/tasks.rs::task_prepare_plugins` resolves running engine install layout and calls `plugin_manager::prewarm_plugins`.
- `plugin_manager/src/loading.rs::prepare_plugins_in_dir` scans immediate children only for `.dll`, `.so`, `.dylib`; no recursive arbitrary user/project search. Preparation runs off UI, in parallel per library. `prepare_plugins_in_dir_except` filters linked roots. `prepare_plugin` canonicalizes path, hashes via `PinnedLibrary`, verifies integrity, then calls `libloading`; platform limitations are documented in `permanent_library.rs`. OS library initializers run before `_plugin_version` compatibility check.
- GPUI-thread installation: loading-screen `step_plugin_install` takes a prepared library per splash-screen turn and invokes `PluginManager::install_prepared_plugin`; checks compatibility/dependencies, attaches host state, imports registrations, calls `_plugin_create`, invokes `on_load`, gathers capabilities. `ui_core/src/app/plugin_startup.rs` publishes manager and restores layout after registration. Per-plugin failures are logged; remaining plugins are attempted.

## Pulsar: ABI, registration exports and lifetime

- `plugin_editor_api/src/plugin.rs`: named C-callable exports, but `_plugin_create` returns `Option<&'static mut dyn EditorPluginFull>`. `improper_ctypes_definitions` is explicitly allowed; this is a native Rust trait-object boundary, not a C-layout ABI.
- `VersionInfo` in `plugin_editor_api/src/version.rs` is `#[repr(C)]`, `[u32; 3]` plus `u64` hash. `is_compatible` gates engine major and exact hash; minor/patch do not gate. Hash uses rustc SemVer portion (not full commit) plus manual `PLUGIN_ABI_REVISION` (currently `2`), which must change with trait layout. Plugin version/dependency SemVer checks are separate and do not stabilize Rust ABI.
- Values crossing the entry include `PluginManifest`, `PluginMetadata`, `Vec`, `String`, `PathBuf`, `JsonValue`, errors, factories/closures/callbacks, GPUI `App`, `Window`, `Entity`, `AnyElement`, `PanelView`.
- `plugin_editor_api/src/library_plugin.rs`: `export_plugin!` / `export_plugin_build!` export editor instance plus registrations; `export_library_plugin!` generates an empty editor-plugin adapter plus root registration export for plugins without editor UI.
- `pulsar_plugins/src/library.rs` exports `_pulsar_plugins_export` as `#[repr(C)] FfiLibrary` (`LIBRARY_ABI = 1`): pointer/length pairs for plugins/entries, strings and type-erased registration pointers. Entries point into mapped library. Host fingerprints contribution type name, size, alignment, category and contract version before importing. This is guarded project-specific Rust integration, not a portable ABI.
- Before constructor, `plugin_manager/src/attach.rs` resolves optional attach symbols to pass plugin view, world runtimes, Helio task/runtime, `parking_lot` state, profiler, event bus, engine context and settings. Missing/failed services can reject library or be logged unavailable, depending on attach. API re-exports GPUI/App/Window/UI panel types; exact shared crate identity/features matter.
- Constructor and manifest export macros catch panics before crossing C-callable boundary. Optional preload worker panics are joined/contained. Errors distinguish library load, integrity, missing symbol, version, dependency, construction and shared-runtime refusal; startup continues per plugin.
- `EditorPlugin::on_load` runs after construction. `EditorPlugin::preload` is separate and can run concurrently for restored-tab files. `startup.rs::run_plugin_preloads` waits for plugin set and joins workers; loading screen currently waits up to 30 seconds.
- No shutdown/destroy hook or unload. `_plugin_create` intentionally leaks `Box` for `'static` trait object. `PermanentLibrary` holds `Library` in `ManuallyDrop`; `PluginManager::drop` does not destroy plugin instances/unload libraries. `reload_if_changed` refreshes catalog when installed-plugin revision or active-project generation changes; it is not binary reload.

## Pulsar event delivery

`crates/core/pulsar_events/src/host.rs::PluginEventBus` wraps the process event bus for plugin use; the host attaches a `RawBus`/`ForeignBus` into DSOs. `HostSubscription` unregisters on drop. This is synchronous event-bus integration, so it is not a direct fit for Wiremann's UI/audio-sensitive event sources. Pulsar's game `EventHub` in `hub.rs` supports deferred delivery at explicit tick flush points. Reusable concepts: owned subscription lifetime, namespaced event descriptors and explicit delivery timing; Wiremann should instead enqueue owned DTOs into bounded per-plugin workers.

## Pulsar: GPUI plugins and first-party structures

- `plugin_editor_api/src/editor_element.rs`: `EditorHandle` retains persistent editor state; each `render_frame` returns ephemeral `AnyElement` through GPUI layout/prepaint/paint. `EditorFactory` receives path, `&mut Window`, `&mut App`, settings/services, returns `Arc<dyn PanelView>`.
- Plugin_CodeEditor `3afcb570c04471faee3483c16025c516f283a1d4`: `src/lib.rs` implements `EditorPlugin`/`EditorPluginEditor`; factory calls `cx.new(...)`, returns `Arc<dyn ui::dock::PanelView>`, exports `export_plugin!(ScriptEditorPlugin)` and dynamic `export_plugin_build!()`. Manifest editor-only, advertises script file types. Cargo uses same workspace GPUI/UI dependencies to avoid incompatible duplicated `Window`/`Panel`.
- Plugin_Audio `56e4d444c108cc78af8ad9ca431e19edda3b2246`: empty `export_library_plugin!`; `runtime.rs` registers audio source/ambient/sound-effect components, update system, level-end hook, project settings and editor icon joins. It is game audio, not editor mixer or real-time DSP precedent.
- In-tree `plugins/vendor/sprite_editor` follows root/contribution pattern and registers a GPUI editor provider.
- Plugin_Sprites `8750f79bf5b5be15b2362ce350c94c3364447e7a`: root enables component/editor/feature crates; `feature/batch` owns Helio `Feature`; `sprites_component` owns component/data. Root `src/lib.rs` calls `installed!` and exports `build`; `runtime.rs::build` submits `RenderFeatureRegistration` with feature factory. Root `rlib`+`cdylib`; `dll` controls DSO entry, not static root behavior.

## Pulsar: renderer feature scheduling and hot path

Renderer plugins register graph features before frame execution; the frame loop does not search plugin libraries.

1. `engine_backend/.../render_features.rs::RenderFeatureRegistration` stores origin, `features: fn() -> FeatureSet`, renderer configurator. `plugin_features()` folds currently enabled registrations.
2. `pipelines.rs::node_set` builds node registry from Helio presets + plugin features keyed by `pulsar_plugins::generation()`. Changed project plugin set rebuilds it. Config function applies settings; disabled nodes become absent so graph errors identify disabled plugin.
3. Helio `434e097a156593c2204d783033d71a2caabf5eca`, `helio-feature-api/src/feature.rs::Feature` has `id()` and `register(&mut FeatureRegistrar)`. `FeatureSet::register_into` calls registration once, not per frame. Registrar accepts node descriptors, graph prepare/finish callbacks, per-renderer scene derivations, shared typed values, swap policies and typed buffer-consumption declarations (buffer key and row byte size).
4. `NodeDescriptor` stores build closure, generated pins, optional extension point/order, per-frame/editor-only flags and pass checks. Graph asset compiler invokes node builds to add concrete Helio passes; resource read/write declarations drive scheduling/validation. `RenderGraph` owns `Vec<Box<dyn RenderPass>>` and GPU resources.
5. `graph/execution.rs::RenderGraph::execute_with_registry` calls `prepare`/`execute` through trait objects: one ordinary virtual dispatch per scheduled pass. Plugin code can register targeted view callbacks (overscan/FOV) and editor line sets, not per-plugin loader lookups.

No inspected benchmark isolates pass dispatch or establishes significant DSO overhead. Both static/dynamic roots result in native pass objects and `dyn RenderPass` dispatch. Static linkage can permit whole-program optimization/inlining, but does not remove trait-object dispatch automatically. Loader/compatibility costs are outside frame loop. Helio typed buffer contracts are a useful pattern for explicit inputs/bounded snapshots; its WGPU graph/scheduler/GPU ownership is game-specific and absent in Wiremann.

## Wiremann: current source seams and limitations

- `src/main.rs::main` resolves/creates `AppPaths`, starts logging, calls `app::run`. `src/app/paths.rs::get_app_paths` uses `directories::ProjectDirs`; `AppPaths` has config/data/cache/state, no plugin root.
- `src/app/mod.rs::run` loads RON settings/themes/keybindings/layout before GPUI `Application`. Inside `cx.open_window`, constructs `Audio`, `Scanner`, `Cacher`, `ImageProcessor`, `SystemIntegration`, `LyricsManager`, `Controller`, then starts workers.
- `src/app/workers.rs::spawn_worker` creates named standard threads, catches/logs panics but discards `JoinHandle`; no shared app worker shutdown protocol.
- `src/audio/mod.rs::Audio` owns Rodio `Player` and `MixerDeviceSink`, chooses CPAL device, blocking receive loop. `controller/commands.rs::AudioCommand` covers load/play/pause/seek/volume/device selection; `controller/events.rs::AudioEvent` covers track/position/playback/device; no shutdown command. Do not execute plugin code there.
- `src/controller/mod.rs::Controller` owns GPUI `Entity<AppState>` and worker senders/receivers; `play`, `load_audio`, `seek`, `set_volume` coordinate playback, queue, persistence, lyrics, artwork, system integration.
- `src/app/events.rs::spawn_event_loop` polls worker channels; `subscribe_controller_events` dispatches through `ResHandler` to controller handlers on GPUI path. `src/controller/handlers/audio.rs::handle_audio_event` updates app/UI and schedules side effects.
- `src/controller/events.rs` includes internals/UI values (`AppState`, `RenderImage`, paths, scanner mutation details); it is not plugin DTO schema.
- `src/ui/wiremann/mod.rs::Wiremann` is root GPUI `Render`; `src/ui/pages/library/mod.rs` owns routes/child sections. `LibraryRoutes` is closed enum/fixed entities. `src/ui/pages/library/routes/plugins.rs::PluginsSection::render` only renders “Plugins”; no loader, manifest, config or API.
- `src/settings.rs::Settings` is RON with audio/playback/library/appearance/privacy etc.; `SettingsStore` validates and atomically saves; no plugin configuration. Data path is used for themes; config/state separate.
- `Cargo.toml` pins `gpui-ce` to WGPUI `afcb6bf3c73ed5a33077dc8544d7b6db9cb90619`. Fork `Render::render` returns `impl IntoElement`, not object-safe. `AnyView` erases `Entity<V>` and stores render function pointer; `AnyElement` is ephemeral/arena-backed. `App` uses `Rc` state, UI-thread bound. `App::spawn` is foreground, background executor separate. GPUI Cargo target is ordinary `rlib`; no shared `gpui_dylib`.

## Recommendation basis

Wiremann requires independent user installation, so use runtime-loaded DSOs; separate Git repositories alone would not require them (Pulsar often workspace-builds roots). Adopt Pulsar's staged validation, diagnostics, controlled build compatibility, manager-owned registries, explicit service attachment and permanent mapping. Do not copy game/editor hooks or assume Pulsar's shared-GPUI setup exists here.

No source/benchmark shows significant render-hot-path overhead from DSO loading. Direct UI is plausible through plugin-created `Entity<V>` -> `AnyView`, but Wiremann's missing shared WGPUI target/type identity makes a prototype a prerequisite before shipping UI support.

## Inspected source inventory

- Wiremann: `src/main.rs`; `src/app/{mod.rs,paths.rs,workers.rs,events.rs}`; `src/audio/mod.rs`; `src/controller/{mod.rs,commands.rs,events.rs,handlers/audio.rs,state.rs}`; `src/settings.rs`; `src/ui/wiremann/mod.rs`; `src/ui/pages/library/{mod.rs,routes/plugins.rs}`; `Cargo.toml`.
- Pulsar-Native: `tools/plugin_builder`; `crates/core/{plugin_manager,pulsar_plugins,plugin_editor_api,pulsar_install_layout,pulsar_events}`; `crates/editor/ui_loading_screen`; `crates/editor/ui_core/src/app/plugin_startup.rs`; `plugins/vendor/sprite_editor`; `.github/workflows/plugin-release.yml`.
- Pinned plugin repositories: Plugin_Audio `56e4d444c108cc78af8ad9ca431e19edda3b2246`; Plugin_CodeEditor `3afcb570c04471faee3483c16025c516f283a1d4`; Plugin_Sprites `8750f79bf5b5be15b2362ce350c94c3364447e7a`; Helio `434e097a156593c2204d783033d71a2caabf5eca`.
- Pinned WGPUI files: `src/{app.rs,app/context.rs,app/async_context.rs,app/entity_map.rs,element.rs,view.rs}` at `afcb6bf3c73ed5a33077dc8544d7b6db9cb90619`.
