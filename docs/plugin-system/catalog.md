# Plugin catalog and distribution

Wiremann reads the public catalog from
`https://raw.githubusercontent.com/wiremann/plugin-registry/main/catalog.json`.
The registry repository and its initial catalog still need to be created; this
change implements the client and documents the schema, but does not publish or
modify a remote repository.

## Catalog format

The catalog is UTF-8 JSON with `schema_version: 1` and a `plugins` array. Each
plugin has one entry for its own version and Wiremann major compatibility line.
Its `artifacts` array can retain builds for multiple Wiremann releases and
targets. The app chooses an artifact only when its target, API version, ABI
revision, and exact build hash match the running app.

```json
{
  "schema_version": 1,
  "plugins": [
    {
      "id": "org.example.listenbrainz",
      "name": "ListenBrainz",
      "version": "1.0.0",
      "author": "Example author",
      "description": "Scrobble listening activity to ListenBrainz.",
      "source": "official",
      "wiremann_major": 5,
      "artifacts": [
        {
          "wiremann_version": "5.2.1",
          "target": "x86_64-unknown-linux-gnu",
          "api_version": 1,
          "abi_revision": 10,
          "build_hash": "0x0123456789abcdef",
          "url": "https://github.com/example/listenbrainz/releases/download/example/plugin.tar.gz",
          "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        }
      ]
    }
  ]
}
```

The values above are illustrative. In particular, copy the build hash and
checksum from the generated `plugin-abi.json` and `SHA256SUMS` release assets;
do not use the example values. Every plugin artifact must be a gzip-compressed
tar archive containing:

```text
wiremann-plugin.toml
plugin-abi.json
lib/<target-native-library>
```

If the plugin manifest declares `icon = "icon.png"`, include that optional
`icon.png` file at the archive root.

The plugin release workflow creates a separate archive for each supported Rust
target and Wiremann release. Add one catalog artifact for each archive you want
to make discoverable. Keep older artifacts if users on older Wiremann builds
should continue to find a compatible release. The checksum is checked before
the app extracts any archive contents.

Set `source` to either `official` or `community`. Wiremann displays these in
separate groups; this label is informational and does not imply code signing or
publisher verification.

## Release workflow

Start from the standalone native plugin template repository and configure its
`plugin/` manifest and crate. The included GitHub Actions workflow builds the
plugin together with the tagged Wiremann source using that release's recorded
Rust toolchain and lockfile. It polls for the latest stable Wiremann release
daily, supports manual builds, and publishes versioned GitHub Release assets
with SHA-256 sums.

After a workflow release, update `catalog.json` in `wiremann/plugin-registry`
with the plugin metadata and the artifact URL, target, Wiremann version,
compatibility fields, and checksum. The current workflow does not write to the
registry automatically; that would require separately configured cross-repo
credentials and review policy.

## Install behavior and trust

Discover lists only catalog artifacts compatible with the running Wiremann
build. Installation verifies HTTPS, the catalog SHA-256, package identity,
target and ABI metadata, rejects archive links and unsafe paths, and installs
the package under the user's plugin data directory. Newly installed plugins
are persisted as disabled and must be enabled from the Installed tab.

Native plugins are in-process code, not sandboxed. A matching SHA-256 confirms
that the downloaded bytes match the catalog entry; it does not authenticate
who published those bytes. Users should install only plugins they trust.
