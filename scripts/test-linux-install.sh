#!/bin/sh
# Exercise the installer without network, root access or the real home directory.
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work/test home" XDG_DATA_HOME="$work/share" fixtures="$work/assets"
mkdir -p "$work/bin" "$fixtures"
export PATH="$work/bin:$PATH"
export release=1.2.3 machine=x86_64 SENSEI_OMARCHY=0
cat > "$work/bin/uname" <<'SH'
#!/bin/sh
case "$1" in
    -s) echo Linux ;;
    -m) echo "$machine" ;;
esac
SH
cat > "$work/bin/curl" <<'SH'
#!/bin/sh
echo "$*" >> "$fixtures/downloads"
case "$2" in
    -w) echo "https://github.com/iwonderdesigns/sensei/releases/tag/v$release" ;;
    *) cp "$fixtures/${2##*/}" "$4" ;;
esac
SH
cat > "$work/bin/package-query" <<'SH'
#!/bin/sh
manager=${0##*/}
case "$1" in
    -S|-qf|-Qo) [ "${2:-}" = "${owned_path:-not-owned}" ] ;;
    *)
        [ "$manager" = "${installed_manager:-none}" ] || exit 1
        for arg do package=$arg; done
        [ "$package" = "${installed_package:-sensei-bundle}" ] || exit 1
        if [ "$manager" = dpkg-query ]; then
            echo "${package_status:-install ok installed}"
        fi
        ;;
esac
SH
for name in dpkg-query rpm pacman; do cp "$work/bin/package-query" "$work/bin/$name"; done
for name in apt-get dnf sudo; do
    printf '#!/bin/sh\necho "unexpected package mutation: %s" >&2\nexit 99\n' "$name" > "$work/bin/$name"
done
chmod +x "$work/bin/"*
id=com.iwonderdesigns.sensei
cp "packaging/linux/$id.desktop" desktop/icons/window.png "$fixtures"

make_assets() {
    version=$1
    cat > "$fixtures/sensei" <<SH
#!/bin/sh
case "\${1:-}" in
    --version) echo "sensei $version" ;;
    companion) exec "\$(dirname "\$0")/sensei-desktop" ;;
    omarchy) echo "\$*" >> "\$fixtures/plugin-invocations" ;;
    *) echo "headless $version" ;;
esac
SH
    printf '#!/bin/sh\necho "companion %s"\n' "$version" > "$fixtures/sensei-desktop"
    for cpu in amd64 arm64; do
        (cd "$fixtures" && tar czf "sensei_${version}_linux_$cpu.tar.gz" sensei sensei-desktop "$id.desktop" window.png)
    done
    (cd "$fixtures" && sha256sum ./*.tar.gz | sed 's|  \./|  |' > checksums.txt)
}
run() { sh scripts/install.sh "$@"; }
reject() {
    if run "$@" > "$work/rejected" 2>&1; then
        echo "unexpected installer success: $*" >&2
        exit 1
    fi
}
bin=$HOME/.local/bin
root=$HOME/.local/lib/sensei
launcher=$XDG_DATA_HOME/applications/$id.desktop
icon=$XDG_DATA_HOME/icons/hicolor/128x128/apps/$id.png
mkdir -p "$HOME/.config/sensei" "$HOME/recordings"
echo catalog > "$HOME/.config/sensei/sensei.db"
echo recording > "$HOME/recordings/keep.wav"
echo key-access > "$HOME/catalog-key-sentinel"
make_assets 1.2.3
make_assets 1.2.4

for machine in x86_64 aarch64 arm64; do
    export machine release=1.2.3
    run --cli-only
    test "$("$bin/sensei" --version)" = "sensei 1.2.3"
    test "$("$bin/sensei")" = "headless 1.2.3"
    test ! -e "$bin/sensei-desktop"
    test ! -e "$launcher"
    run --user
    run
    test "$("$root/sensei" companion)" = "companion 1.2.3"
    grep -Fx "Exec=\"$root/sensei\" companion" "$launcher"
    test -f "$icon"
    export release=1.2.4
    run
    test "$("$bin/sensei" --version)" = "sensei 1.2.4"
    test "$("$bin/sensei-desktop")" = "companion 1.2.4"
    reject --cli-only
    grep -F 'uninstall the user desktop bundle' "$work/rejected"
    run --uninstall
    test ! -L "$bin/sensei"
    test ! -L "$bin/sensei-desktop"
    test ! -e "$launcher"
    test ! -e "$icon"
    test ! -e "$root"
done
grep -F 'sensei_1.2.3_linux_amd64.tar.gz' "$fixtures/downloads"
grep -F 'sensei_1.2.3_linux_arm64.tar.gz' "$fixtures/downloads"

# A CLI-only install does not require any desktop files in the archive.
export release=1.2.5 machine=x86_64
make_assets 1.2.5
(cd "$fixtures" && tar czf sensei_1.2.5_linux_amd64.tar.gz sensei &&
    sha256sum ./*.tar.gz | sed 's|  \./|  |' > checksums.txt)
run --cli-only
reject
test ! -e "$root/sensei-desktop"
test "$("$bin/sensei" --version)" = "sensei 1.2.5"
run --uninstall

# Neither corruption nor an incomplete bundle may replace installed binaries.
export release=1.2.3
run
export release=1.2.4
cp "$fixtures/sensei_1.2.4_linux_amd64.tar.gz" "$work/good.tar.gz"
echo corrupted >> "$fixtures/sensei_1.2.4_linux_amd64.tar.gz"
reject
grep -F 'missing or incorrect checksum' "$work/rejected"
test "$("$bin/sensei" --version)" = "sensei 1.2.3"
test "$("$bin/sensei-desktop")" = "companion 1.2.3"
cp "$work/good.tar.gz" "$fixtures/sensei_1.2.4_linux_amd64.tar.gz"
cp "$fixtures/checksums.txt" "$work/checksums"
: > "$fixtures/checksums.txt"
reject
cp "$work/checksums" "$fixtures/checksums.txt"
cat "$work/checksums" >> "$fixtures/checksums.txt"
reject
cp "$work/checksums" "$fixtures/checksums.txt"
export release=1.2.5
reject
test "$("$bin/sensei" --version)" = "sensei 1.2.3"
test "$("$bin/sensei-desktop")" = "companion 1.2.3"

# Package-owned destinations remain untouched, even for --uninstall.
export owned_path="$launcher"
reject
grep -F 'is package-managed' "$work/rejected"
reject --uninstall
test -f "$launcher"
# Resolve parent-directory aliases before checking package ownership.
ln -s "$XDG_DATA_HOME" "$work/data-alias"
original_data=$XDG_DATA_HOME
export XDG_DATA_HOME="$work/data-alias"
reject
grep -F 'is package-managed' "$work/rejected"
export XDG_DATA_HOME=$original_data
unset owned_path
run --uninstall

# Migration requires explicit package removal, never apt/dnf/pacman mutations.
for installed_manager in dpkg-query rpm pacman; do
    export installed_manager
    for installed_package in sensei sensei-cli sensei-bundle sensei-desktop sensei-bin; do
        export installed_package
        before=$(wc -l < "$fixtures/downloads")
        reject
        grep -F 'installed by a package manager' "$work/rejected"
        reject --user --cli-only
        reject --uninstall
        test "$(wc -l < "$fixtures/downloads")" = "$before"
        test ! -e "$root"
    done
done
unset installed_manager installed_package
export release=1.2.3 installed_manager=dpkg-query package_status='deinstall ok config-files'
run
unset installed_manager package_status

# Preserve unrelated links and launchers during uninstall.
rm "$bin/sensei"
ln -s "$work/unrelated" "$bin/sensei"
echo '[Desktop Entry]' > "$launcher"
run --uninstall
test "$(readlink "$bin/sensei")" = "$work/unrelated"
test -f "$launcher"
test "$(cat "$HOME/.config/sensei/sensei.db")" = catalog
test "$(cat "$HOME/recordings/keep.wav")" = recording
test "$(cat "$HOME/catalog-key-sentinel")" = key-access

# Omarchy installs and replaces the widget through the new CLI, once per run.
rm -f "$bin/sensei" "$bin/sensei-desktop" "$launcher" "$icon"
rm -rf "$root"
: > "$fixtures/plugin-invocations"
export SENSEI_OMARCHY=1
run
run
grep -Fx 'omarchy install-plugin --auto --enable' "$fixtures/plugin-invocations"
test "$(wc -l < "$fixtures/plugin-invocations")" -eq 2
unset SENSEI_OMARCHY
echo 'Linux installer checks passed'
