#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
plugin_id="org.wiremann.example.logger"
plugin_version="1.0.0"
plugin_target="$repo_root/target/plugin-build"
package_dir="$repo_root/target/plugin-package/$plugin_id/$plugin_version"

cargo build --release \
    --manifest-path "$repo_root/test-plugins/logging-plugin/Cargo.toml" \
    --target-dir "$plugin_target"

case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*) library_name="wiremann_test_plugin.dll" ;;
    Darwin) library_name="libwiremann_test_plugin.dylib" ;;
    *) library_name="libwiremann_test_plugin.so" ;;
esac
target=$(rustc -vV | sed -n 's/^host: //p')

mkdir -p "$package_dir/lib"
cp "$plugin_target/release/$library_name" "$package_dir/lib/$library_name"
cat > "$package_dir/wiremann-plugin.toml" <<EOF
id = "$plugin_id"
name = "Wiremann logging example"
version = "$plugin_version"
author = "Wiremann"
description = "Logs track and playback events for plugin-system testing"
api_version = 1
abi_revision = 1
target = "$target"
library = "lib/$library_name"
events = ["track_changed", "playback_state_changed"]
EOF

printf 'Packaged sample plugin: %s\n' "$package_dir"
