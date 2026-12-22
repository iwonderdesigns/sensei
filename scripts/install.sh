#!/bin/sh
# Linux installer. Keep this POSIX-compatible for curl | sh.
set -eu
die() { echo "sensei: $*" >&2; exit 1; }

main() {
    remove=false
    cli_only=false
    while [ "$#" -gt 0 ]; do
        case "$1" in
            --user) : ;; # All tarball installs are user-local.
            --cli-only) cli_only=true ;;
            --uninstall) remove=true ;;
            --help) echo 'Usage: sh install.sh [--cli-only] [--user] [--uninstall]'; return ;;
            *) die "unknown option $1" ;;
        esac
        shift
    done
    [ "$(uname -s)" = Linux ] || die "this installer requires Linux"
    case "$(uname -m)" in
        x86_64) arch=amd64 ;;
        aarch64|arm64) arch=arm64 ;;
        *) die "supported architectures are x86-64 and ARM64" ;;
    esac
    prefix=$HOME/.local
    root=$prefix/lib/sensei
    bin=$prefix/bin
    data=${XDG_DATA_HOME:-$prefix/share}
    id=com.iwonderdesigns.sensei
    launcher=$data/applications/$id.desktop
    icon=$data/icons/hicolor/128x128/apps/$id.png
    [ ! -L "$root" ] && [ ! -L "$root/.installed" ] || die "$root must not be a symbolic link"
    for path in "$root" "$root/.installed" "$root/sensei" "$root/sensei-desktop" \
        "$bin/sensei" "$bin/sensei-desktop" "$launcher" "$icon"; do
        assert_unmanaged "$path"
    done
    if $remove; then
        [ -f "$root/.installed" ] || {
            check_packages
            die "no user installation found; remove packaged installs with their package manager"
        }
        for name in sensei sensei-desktop; do
            if [ "$(readlink "$bin/$name" || :)" = "$root/$name" ]; then
                rm "$bin/$name"
            fi
        done
        if [ -f "$root/sensei-desktop" ] && [ -f "$launcher" ] &&
            grep -Fq "Exec=\"$root/sensei\" companion" "$launcher"; then
            rm -f "$launcher" "$icon"
        fi
        rm -f "$root/sensei" "$root/sensei-desktop" "$root/.installed" "$root/.sensei-update.lock"
        rmdir "$root" || :
        echo "Removed the user installation. Catalog, recordings and key access are unchanged."
        return
    fi
    check_packages
    check_destination

    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 1' HUP INT TERM
    releases=https://github.com/iwonderdesigns/sensei/releases
    url=$(curl -fsSL -w '%{url_effective}' -o /dev/null "$releases/latest")
    tag=${url##*/}
    echo "$tag" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || die "invalid release tag"
    base=$releases/download/$tag
    asset=sensei_${tag#v}_linux_$arch.tar.gz
    echo "Downloading $asset"
    curl -fsSL "$base/checksums.txt" -o "$tmp/checksums"
    curl -fsSL "$base/$asset" -o "$tmp/$asset"
    hash=$(awk -v file="$asset" '$2 == file {print $1}' "$tmp/checksums")
    [ -n "$hash" ] && [ "$hash" = "$(sha256sum "$tmp/$asset" | cut -d' ' -f1)" ] ||
        die "missing or incorrect checksum"
    install_user
    echo "Installed Sensei $tag. Restart any running server and companion."
}

omarchy_detected() {
    case "${SENSEI_OMARCHY:-auto}" in
        1|true|yes) return 0 ;;
        0|false|no) return 1 ;;
    esac
    [ -d /usr/share/omarchy ] && command -v omarchy >/dev/null 2>&1
}

check_packages() {
    for package in sensei sensei-cli sensei-bundle sensei-desktop sensei-bin; do
        if { command -v dpkg-query >/dev/null &&
            [ "$(dpkg-query -W -f='${Status}' "$package" 2>/dev/null || :)" = "install ok installed" ]; } ||
            { command -v rpm >/dev/null && rpm -q "$package" >/dev/null 2>&1; } ||
            { command -v pacman >/dev/null && pacman -Q "$package" >/dev/null 2>&1; }; then
            die "$package is installed by a package manager. Remove it explicitly before using this installer; do not purge your data. See https://github.com/iwonderdesigns/sensei#linux-package-migration"
        fi
    done
}

assert_unmanaged() {
    # Package databases may record the real path, not an XDG directory alias.
    for target in "$1" "$(readlink -f "$1" || :)"; do
        [ -n "$target" ] || continue
        if { command -v dpkg-query >/dev/null && dpkg-query -S "$target" >/dev/null 2>&1; } ||
            { command -v rpm >/dev/null && rpm -qf "$target" >/dev/null 2>&1; } ||
            { command -v pacman >/dev/null && pacman -Qo "$target" >/dev/null 2>&1; }; then
            die "$1 is package-managed; this installer will not change it"
        fi
    done
}

check_destination() {
    [ ! -e "$root" ] || [ -f "$root/.installed" ] || die "$root already exists"
    if [ -f "$root/sensei-desktop" ] && $cli_only; then
        die "uninstall the user desktop bundle before switching to CLI only"
    fi
    names=sensei
    if ! $cli_only; then
        names="sensei sensei-desktop"
        if [ ! -f "$root/sensei-desktop" ]; then
            [ ! -e "$launcher" ] && [ ! -L "$launcher" ] &&
                [ ! -e "$icon" ] && [ ! -L "$icon" ] || die "desktop files already exist"
        fi
        [ ! -L "$launcher" ] && [ ! -L "$icon" ] || die "desktop files must not be symbolic links"
    fi
    for name in $names; do
        [ ! -L "$root/$name" ] && [ ! -e "$root/$name.new" ] &&
            [ ! -L "$root/$name.new" ] || die "$root/$name has an unexpected symbolic link or staged file"
        if [ -e "$bin/$name" ] || [ -L "$bin/$name" ]; then
            [ "$(readlink "$bin/$name" || :)" = "$root/$name" ] || die "$bin/$name already exists"
        fi
    done
}

install_user() {
    members=sensei
    if ! $cli_only; then members="sensei sensei-desktop $id.desktop window.png"; fi
    tar -xzf "$tmp/$asset" -C "$tmp" $members
    for name in $members; do
        [ -f "$tmp/$name" ] && [ ! -L "$tmp/$name" ] || die "archive lacks a regular $name file"
    done
    mkdir -p "$root" "$bin"
    for name in $names; do
        install -m755 "$tmp/$name" "$root/$name.new"
    done
    touch "$root/.installed"
    for name in $names; do
        mv -f "$root/$name.new" "$root/$name"
        if [ ! -L "$bin/$name" ]; then ln -s "$root/$name" "$bin/$name"; fi
    done
    if ! $cli_only; then
        mkdir -p "$(dirname "$launcher")" "$(dirname "$icon")"
        install -m644 "$tmp/window.png" "$icon"
        escaped=$(printf '%s' "$root/sensei" | sed 's/[&|]/\\&/g')
        sed "s|/usr/bin/sensei|\"$escaped\"|" "$tmp/$id.desktop" > "$launcher"
        echo "Recording requires pactl and parec (libpulse on Arch, pulseaudio-utils on Debian/Fedora)."
    fi
    if ! $cli_only && omarchy_detected; then
        "$root/sensei" omarchy install-plugin --auto --enable ||
            echo "warning: could not install the Omarchy bar widget automatically" >&2
    fi
    case ":$PATH:" in
        *":$bin:"*) ;;
        *) echo "Add $bin to PATH to run sensei." ;;
    esac
}

main "$@"
