#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
plugin_target="$repo_root/target/plugin-build"

case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*) library_extension="dll"; library_prefix="" ;;
    Darwin) library_extension="dylib"; library_prefix="lib" ;;
    *) library_extension="so"; library_prefix="lib" ;;
esac
target=$(rustc -vV | sed -n 's/^host: //p')

package_plugin() {
    plugin_id=$1
    plugin_name=$2
    plugin_description=$3
    plugin_crate=$4
    plugin_library=$5
    plugin_events=$6
    plugin_icon=${7:-}
    plugin_action_label=${8:-}
    plugin_version=1.0.0
    library_name="$library_prefix$plugin_library.$library_extension"
    package_dir="$repo_root/target/plugin-package/$plugin_id/$plugin_version"

    cargo build --locked --release \
        --manifest-path "$repo_root/test-plugins/$plugin_crate/Cargo.toml" \
        --target-dir "$plugin_target"
    mkdir -p "$package_dir/lib"
    cp "$plugin_target/release/$library_name" "$package_dir/lib/$library_name"
    cat > "$package_dir/wiremann-plugin.toml" <<EOF
id = "$plugin_id"
name = "$plugin_name"
version = "$plugin_version"
author = "Wiremann"
description = "$plugin_description"
api_version = 1
abi_revision = 10
target = "$target"
library = "lib/$library_name"
events = [$plugin_events]
EOF
    if [ -n "$plugin_icon" ]; then
        cp "$repo_root/test-plugins/$plugin_crate/$plugin_icon" "$package_dir/icon.png"
        printf 'icon = "icon.png"\n' >> "$package_dir/wiremann-plugin.toml"
    fi
    if [ -n "$plugin_action_label" ]; then
        printf 'action_label = "%s"\n' "$plugin_action_label" >> "$package_dir/wiremann-plugin.toml"
    fi
    printf 'Packaged plugin: %s\n' "$package_dir"
}

package_plugin \
    "org.wiremann.example.logger" \
    "Wiremann logging example" \
    "Logs track and playback events for plugin-system testing" \
    "logging-plugin" \
    "wiremann_test_plugin" \
    '"track_changed", "playback_state_changed"'
package_plugin \
    "org.wiremann.listenbrainz" \
    "ListenBrainz" \
    "Scrobbles local playback to ListenBrainz" \
    "listenbrainz-plugin" \
    "wiremann_listenbrainz_plugin" \
    '"track_changed", "playback_state_changed", "playback_progress"' \
    "icon.png" \
    "Manage authentication"
