#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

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

sh "$repo_root/scripts/package-sample-plugin.sh"
install_plugin() {
    plugin_id=$1
    plugin_version=1.0.0
    package_dir="$repo_root/target/plugin-package/$plugin_id/$plugin_version"
    installed_id_dir="$plugin_root/$plugin_id"
    installed_package_dir="$installed_id_dir/$plugin_version"

    mkdir -p "$installed_id_dir"
    for installed_version in "$installed_id_dir"/*; do
        [ -d "$installed_version" ] || continue
        if [ "$installed_version" != "$installed_package_dir" ]; then
            printf 'Another version of %s is installed at %s; remove it before installing %s\n' \
                "$plugin_id" "$installed_version" "$plugin_version" >&2
            return 1
        fi
    done
    mkdir -p "$installed_package_dir"
    cp -R "$package_dir/." "$installed_package_dir/"
    printf 'Installed %s %s under %s\n' "$plugin_id" "$plugin_version" "$plugin_root"
}

install_plugin "org.wiremann.example.logger"
install_plugin "org.wiremann.listenbrainz"
