#!/bin/sh
# Install the optional Sensei bar widget into the current user's Omarchy
# configuration. Never touches packaged Omarchy files.
set -eu

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if [ -f "$script_dir/omarchy-plugin/manifest.json" ]; then
    src=$script_dir/omarchy-plugin
    # Release archives carry the CLI beside the plugin. Let it perform an
    # atomic replacement and enable the bar on first install.
    for candidate in "${SENSEI_BIN:-}" "$script_dir/sensei" "$(command -v sensei 2>/dev/null || :)"; do
        if [ -n "$candidate" ] && [ -x "$candidate" ] &&
            "$candidate" omarchy install-plugin --help >/dev/null 2>&1; then
            exec "$candidate" omarchy install-plugin --enable
        fi
    done
elif [ -f "$script_dir/../packaging/omarchy/plugins/iwonderdesigns.sensei/manifest.json" ]; then
    src=$script_dir/../packaging/omarchy/plugins/iwonderdesigns.sensei
else
    echo "Cannot find the Sensei Omarchy plugin beside this script." >&2
    exit 1
fi

config_home=${HOME:?HOME is required}/.config
plugins=$config_home/omarchy/plugins
dest=$plugins/iwonderdesigns.sensei

if [ -L "$plugins" ] || [ -L "$dest" ]; then
    echo "Refusing to install through a symbolic link: $dest" >&2
    exit 1
fi
if [ -d "$dest/.git" ]; then
    echo "$dest is managed by git; update it with: omarchy plugin update iwonderdesigns.sensei"
    exit 0
fi

mkdir -p "$plugins"
stage=$(mktemp -d "$plugins/.sensei-plugin.XXXXXX") || exit 1
backup=
trap 'rm -rf "$stage"' HUP INT TERM
for source in "$src"/*.qml "$src"/manifest.json "$src"/i18n/*.json; do
    [ -f "$source" ] || continue
    relative=${source#"$src"/}
    mkdir -p "$stage/$(dirname "$relative")"
    install -m 644 "$source" "$stage/$relative"
done
chmod 755 "$stage" "$stage/i18n"

if [ -e "$dest" ]; then
    backup=$(mktemp -d "$plugins/.sensei-plugin-old.XXXXXX") || exit 1
    rmdir "$backup"
    mv "$dest" "$backup"
fi
if mv "$stage" "$dest"; then
    [ -z "$backup" ] || rm -rf "$backup"
else
    [ -z "$backup" ] || mv "$backup" "$dest"
    exit 1
fi
trap - HUP INT TERM

echo "Installed the Sensei widget in $dest"
echo "Add it to the bar with: omarchy bar put iwonderdesigns.sensei --section right"