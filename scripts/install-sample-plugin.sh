#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
plugin_id="org.wiremann.example.logger"
plugin_version="1.0.0"

if [ "$#" -gt 1 ]; then
    printf 'Usage: %s [plugin-root]\n' "$0" >&2
    exit 2
fi

if [ "$#" -eq 1 ]; then
    plugin_root=$1
elif [ -n "${WIREMANN_PLUGIN_DIR:-}" ]; then
    plugin_root=$WIREMANN_PLUGIN_DIR
else
    data_home=${XDG_DATA_HOME:-"$HOME/.local/share"}
    plugin_root="$data_home/wiremann/plugins"
fi

package_dir="$repo_root/target/plugin-package/$plugin_id/$plugin_version"
installed_id_dir="$plugin_root/$plugin_id"
installed_package_dir="$installed_id_dir/$plugin_version"

sh "$repo_root/scripts/package-sample-plugin.sh"
mkdir -p "$installed_id_dir"
for installed_version in "$installed_id_dir"/*; do
    [ -d "$installed_version" ] || continue
    if [ "$installed_version" != "$installed_package_dir" ]; then
        printf 'Another version of %s is installed at %s; remove it before installing %s\n' \
            "$plugin_id" "$installed_version" "$plugin_version" >&2
        exit 1
    fi
done

mkdir -p "$installed_package_dir"
cp -R "$package_dir/." "$installed_package_dir/"
printf 'Installed %s %s under %s\n' "$plugin_id" "$plugin_version" "$plugin_root"
