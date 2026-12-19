# Developing external Wiremann plugins

This guide describes the plugin API currently implemented in Wiremann. For
architecture decisions and the original design investigation, see
[implementation.md](implementation.md) and [research.md](research.md).

## API crate and distribution

`wiremann-plugin-api` is already a standalone Cargo package at
`crates/wiremann-plugin-api`; it is not yet a separate Git repository or a
published crates.io package. A plugin in this repository uses a relative path
dependency. An independently hosted plugin can instead depend on a pinned
Wiremann repository revision:

```toml
[dependencies]
wiremann-plugin-api = {
    git = "https://github.com/wiremann/wiremann",
    package = "wiremann-plugin-api",
    rev = "<Wiremann release commit>"
}
```

The repository and selected revision must be reachable by Cargo. This does not
make the Rust ABI stable: the plugin must be built against the exact compatible
Wiremann API/build configuration. A separate API-only repository or crates.io
publication is not required to start external development; it may be useful
later for API release ownership and simpler dependency distribution.

The host rejects incompatible plugins before calling their factory. The
manifest's `api_version`, `abi_revision`, and `target` must match the host; the
library's ABI descriptor must also match its exact build hash. That hash
includes the API package version, Rust compiler identity, target, profile,
panic strategy, Rust flags, Cargo cfg/features and the pinned GPUI build
identity. The API revision must be bumped manually for ABI changes. For each
Wiremann release, build plugins using the matching API revision, compiler,
target and release profile; expect to rebuild when those compatibility inputs
change. Plugin SemVer does not relax this check.

The API crate currently re-exports GPUI and depends on Wiremann's pinned GPUI
fork even for plugins that do not create UI. UI plugins additionally need that
same GPUI type identity. `PluginHost`'s playback, library, storage, notification
and command services use owned API DTOs and do not expose `Controller`,
`AppState`, audio internals or worker channels.

## Plugin crate

A plugin is a Rust `cdylib`. The standalone template repository contains the
minimal logger example; the ListenBrainz reference implementation lives in the
separate `plugin_listenbrainz` repository:

- `plugin_template/plugin/src/lib.rs`
- `plugin_listenbrainz/plugin/src/lib.rs`

## Release triggers

The official plugin workflows run when a `vX.Y.Z` plugin tag is pushed, and
require that tag to match the plugin crate version in `plugin/Cargo.toml`.
They also accept a `wiremann_release` repository dispatch, sent by Wiremann's
release workflow after publishing a stable release. That dispatch builds
against the released Wiremann version's API metadata and lockfile. Manual
`workflow_dispatch` remains available for an explicit build.

To enable automatic dispatches, configure a fine-grained personal access token
with **Contents: write** access limited to `wiremann/plugin_template` and
`wiremann/plugin_listenbrainz`, then save it in the `wiremann/wiremann`
repository as the Actions secret `PLUGIN_REPOSITORY_DISPATCH_TOKEN`. Without
that secret, the stable Wiremann release itself still publishes, but the
notification step fails and the plugin builds are not triggered.

At minimum, its library exports `wiremann_plugin_abi` and
`wiremann_plugin_create` with the signatures used by those examples. Implement
the `wiremann_plugin_api::Plugin` lifecycle and catch panics at each exported
callback boundary with `catch_plugin_panic`. Keep `on_event` short; do network
and other blocking work on a plugin-owned or host-managed background task.
Plugins are trusted native code running in-process, not sandboxed.

For activation-scoped host-managed work, `PluginHost::spawn_background` and
`spawn_background_async` provide a cancellation context and ask the host to
stop and join tasks on deactivation. Tasks must check cancellation and must not
block indefinitely; native threads cannot be forcibly terminated. A plugin can
also own its worker threads and stop/join them in `on_disable`.

## Available host services

`PluginHost` is passed to `Plugin::on_enable` and offers:

- `playback()`: read a playback snapshot and execute play/pause/stop, seek,
  volume, track/album/artist/playlist playback, enqueue/clear queue, shuffle
  and repeat commands.
- `library()`: search tracks; page through tracks, albums, artists and
  playlists; set favorites; create, update and delete playlists. Page sizes are
  capped by the host.
- `storage()` / `settings()`: plugin-scoped persistent byte values, limited to
  1 MiB per value and namespaced by plugin ID. This is not a secrets store; use
  an operating-system credential store for tokens and passwords.
- `notifications()`: display a host notification with a severity and message.
- `commands()`: register and unregister plugin commands. A command requires
  the plugin to declare the `command_invoked` topic; registered commands are
  shown in the plugin manager and delivered as `PluginEvent::CommandInvoked`.

Service methods are asynchronous. They enqueue a request for the application's
event loop, which performs controller-facing work outside the audio worker.
Use them from an appropriate asynchronous/background context; do not block
GPUI rendering or audio processing while waiting for a response.

## Events

Declare only the topics the plugin needs in the package manifest. The currently
supported topic names are:

`track_changed`, `playback_state_changed`, `playback_progress`, `queue_changed`,
`library_changed`, `playlist_changed`, `favorites_changed`, `scan_progress`,
and `command_invoked`.

Events carry owned public DTOs and are delivered serially on the plugin worker,
not on GPUI or the audio thread. Playback progress is sampled at most once per
second while playing. Queue, favorites and playlist changes are projected from
host snapshots. Event delivery is bounded; plugins should keep callbacks fast
and handle backpressure/errors rather than assuming unbounded delivery.

## Package manifest and install layout

The package contains `wiremann-plugin.toml`, the compiled library and optional
resources. It is installed under a versioned directory:

```text
<plugin-root>/<plugin-id>/<plugin-version>/
  wiremann-plugin.toml
  lib/<platform-library>
  icon.png                 # optional
```

Minimal manifest:

```toml
id = "org.example.my-plugin"
name = "My Plugin"
version = "1.0.0"
api_version = 1
abi_revision = 10
target = "x86_64-unknown-linux-gnu"
library = "lib/libmy_plugin.so"
events = ["track_changed", "playback_progress"]
```

Optional fields are `author`, `description`, `icon`, and `action_label`.
`icon` and `library` are package-relative paths. `target` must be the exact
Rust target triple used to build the plugin. The manifest's ID and version must
match the parent directory names. Unknown manifest fields and undeclared event
names are rejected.

The loader searches the bundled plugin directory next to the executable and
the user's data-directory plugin root. The sample packaging script documents
the current Linux layout:

```sh
scripts/package-sample-plugin.sh
scripts/install-sample-plugin.sh
scripts/run-plugin-smoke.sh
```

Those scripts package only the in-tree examples; they are not yet a general
third-party publishing or installer tool. Build one artifact per supported
platform/target and package it with the matching manifest and resources.
Updating a loaded plugin takes effect after restarting Wiremann; libraries
remain mapped for the process lifetime.

## Capability and compatibility boundaries

The host API does not provide generic filesystem, HTTP, credential, or
real-time audio/DSP services. Because plugins are native and in-process, they
can still access operating-system facilities directly; the host API is not a
permission boundary. Keep audio-time processing out of plugin callbacks and
background tasks. Any future real-time DSP interface needs a separate
nonblocking, allocation-constrained contract.
