#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
plugin_dir="$repo_root/target/plugin-smoke"
package_dir="$plugin_dir/org.wiremann.example.logger/1.0.0"
sample_package="$repo_root/target/plugin-package/org.wiremann.example.logger/1.0.0"

cd "$repo_root"
cargo build --release --bin wiremann
sh "$repo_root/scripts/package-sample-plugin.sh"

mkdir -p "$package_dir"
cp -R "$sample_package/." "$package_dir/"

WIREMANN_PLUGIN_DIR="$plugin_dir" cargo run --release --bin wiremann
