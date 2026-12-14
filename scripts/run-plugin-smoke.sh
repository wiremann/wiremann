#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
plugin_dir="$repo_root/target/plugin-smoke"
plugin_target="$repo_root/target/plugin-build"
package_dir="$plugin_dir/org.wiremann.example.logger/1.0.0"

cd "$repo_root"
cargo build --bin wiremann
cargo build --manifest-path test-plugins/logging-plugin/Cargo.toml --target-dir "$plugin_target"

case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*) library_name="wiremann_test_plugin.dll" ;;
    Darwin) library_name="libwiremann_test_plugin.dylib" ;;
    *) library_name="libwiremann_test_plugin.so" ;;
esac
target=$(rustc -vV | sed -n 's/^host: //p')

mkdir -p "$package_dir/lib"
cp "$plugin_target/debug/$library_name" "$package_dir/lib/$library_name"
cat > "$package_dir/wiremann-plugin.toml" <<EOF
id = "org.wiremann.example.logger"
name = "Wiremann logging example"
version = "1.0.0"
api_version = 1
abi_revision = 1
target = "$target"
library = "lib/$library_name"
events = ["track_changed", "playback_state_changed"]
EOF

WIREMANN_PLUGIN_DIR="$plugin_dir" cargo run --bin wiremann
