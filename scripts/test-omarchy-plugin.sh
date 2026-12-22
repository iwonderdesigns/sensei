#!/usr/bin/env bash
# Exercise the opt-in Omarchy plugin install without touching the real config.
set -euo pipefail
cd "$(dirname "$0")/.."
sh -n scripts/install-omarchy-plugin.sh
cargo build --locked --bin sensei >/dev/null
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work/home"
mkdir -p "$HOME"

sh scripts/install-omarchy-plugin.sh >/dev/null
dest="$HOME/.config/omarchy/plugins/iwonderdesigns.sensei"
for file in BarWidget.qml SenseiPanel.qml SenseiIcon.qml PlainText.qml RecentRow.qml manifest.json i18n/en.json; do
    cmp "packaging/omarchy/plugins/iwonderdesigns.sensei/$file" "$dest/$file"
done
# Reinstalling is safe and picks up changed files.
printf '\n' >> "$dest/BarWidget.qml"
sh scripts/install-omarchy-plugin.sh >/dev/null
cmp packaging/omarchy/plugins/iwonderdesigns.sensei/BarWidget.qml "$dest/BarWidget.qml"

rm -rf "$dest"
mkdir -p "$work/elsewhere"
ln -s "$work/elsewhere" "$dest"
if sh scripts/install-omarchy-plugin.sh >"$work/out" 2>&1; then
    echo 'Installed through a plugin directory symlink' >&2
    exit 1
fi
grep -q 'Refusing to install through a symbolic link' "$work/out"
[[ -z $(find "$work/elsewhere" -type f -print -quit) ]]

# The CLI used by automatic installs replaces the whole directory and only
# adds the bar entry on the first install.
mkdir -p "$work/bin"
cat > "$work/bin/omarchy" <<'SH'
#!/bin/sh
echo "$*" >> "$BAR_LOG"
SH
cat > "$work/bin/omarchy-shell" <<'SH'
#!/bin/sh
exit 0
SH
chmod +x "$work/bin/omarchy" "$work/bin/omarchy-shell"
export HOME="$work/cli-home" BAR_LOG="$work/bar.log" SENSEI_OMARCHY=1
mkdir -p "$HOME"
: > "$BAR_LOG"
PATH="$work/bin:$PATH" target/debug/sensei omarchy install-plugin --auto --enable >/dev/null
PATH="$work/bin:$PATH" target/debug/sensei omarchy install-plugin --auto --enable >/dev/null
[[ $(wc -l < "$BAR_LOG") -eq 1 ]]
grep -Fx 'bar put iwonderdesigns.sensei --section right' "$BAR_LOG"
dest="$HOME/.config/omarchy/plugins/iwonderdesigns.sensei"
printf 'old\n' > "$dest/BarWidget.qml"
printf 'stale\n' > "$dest/stale.qml"
PATH="$work/bin:$PATH" target/debug/sensei omarchy install-plugin --auto --enable >/dev/null
cmp packaging/omarchy/plugins/iwonderdesigns.sensei/BarWidget.qml "$dest/BarWidget.qml"
[[ ! -e "$dest/stale.qml" ]]
[[ $(wc -l < "$BAR_LOG") -eq 1 ]]
echo 'Omarchy plugin checks passed'