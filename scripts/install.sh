#!/bin/sh
# Linux installer. Keep this POSIX-compatible for curl | sh.
set -eu
die() { echo "sensei: $*" >&2; exit 1; }

main() {
    local_install=false
    remove=false
    package=sensei-bundle
    while [ "$#" -gt 0 ]; do
        case "$1" in
            --user) local_install=true ;;
            --cli-only) package=sensei-cli ;;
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
    if $local_install; then
        format=tar.gz
    elif command -v apt-get >/dev/null; then
        format=deb
    elif command -v dnf >/dev/null; then
        format=rpm
    else
        format=tar.gz
    fi
    prefix=$HOME/.local
    root=$prefix/lib/sensei
    bin=$prefix/bin
    data=${XDG_DATA_HOME:-$prefix/share}
    id=com.iwonderdesigns.sensei
    launcher=$data/applications/$id.desktop
    icon=$data/icons/hicolor/128x128/apps/$id.png
    if $remove; then
        case "$format" in
            deb) elevated apt-get remove "$package" ;;
            rpm) elevated dnf remove "$package" ;;
            tar.gz)
                [ -f "$root/.installed" ] || die "no user installation found"
                for name in sensei sensei-desktop; do
                    if [ "$(readlink "$bin/$name" || :)" = "$root/$name" ]; then
                        rm "$bin/$name"
                    fi
                done
                if [ -f "$root/sensei-desktop" ]; then rm -f "$launcher" "$icon"; fi
                rm -f "$root/sensei" "$root/sensei-desktop" "$root/.installed" "$root/.sensei-update.lock"
                rmdir "$root" || :
                ;;
        esac
        return
    fi

    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 1' HUP INT TERM
    releases=https://github.com/iwonderdesigns/sensei/releases
    url=$(curl -fsSL -w '%{url_effective}' -o /dev/null "$releases/latest")
    tag=${url##*/}
    echo "$tag" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || die "invalid release tag"
    base=$releases/download/$tag
    asset=${package}_${tag#v}_linux_$arch.$format
    if [ "$format" = tar.gz ]; then asset=sensei_${tag#v}_linux_$arch.tar.gz; fi
    echo "Downloading $asset"
    curl -fsSL "$base/checksums.txt" -o "$tmp/checksums"
    curl -fsSL "$base/$asset" -o "$tmp/$asset"
    hash=$(awk -v file="$asset" '$2 == file {print $1}' "$tmp/checksums")
    [ -n "$hash" ] && [ "$hash" = "$(sha256sum "$tmp/$asset" | cut -d' ' -f1)" ] ||
        die "missing or incorrect checksum"
    case "$format" in
        deb) elevated apt-get install --no-remove -y "$tmp/$asset" ;;
        rpm) elevated dnf install -y "$tmp/$asset" ;;
        tar.gz) install_user ;;
    esac
    echo "Installed Sensei $tag. Restart any running server and companion."
}

elevated() {
    if [ "$(id -u)" = 0 ]; then "$@"; else sudo "$@"; fi
}

install_user() {
    [ ! -e "$root" ] || [ -f "$root/.installed" ] || die "$root already exists"
    if [ -f "$root/sensei-desktop" ] && [ "$package" = sensei-cli ]; then
        die "uninstall the user desktop bundle before switching to CLI only"
    fi
    names=sensei
    if [ "$package" = sensei-bundle ]; then
        names="sensei sensei-desktop"
        if [ ! -f "$root/sensei-desktop" ]; then
            [ ! -e "$launcher" ] && [ ! -e "$icon" ] || die "desktop files already exist"
        fi
    fi
    for name in $names; do
        if [ -e "$bin/$name" ] || [ -L "$bin/$name" ]; then
            [ "$(readlink "$bin/$name" || :)" = "$root/$name" ] || die "$bin/$name already exists"
        fi
    done
    tar -xzf "$tmp/$asset" -C "$tmp" sensei sensei-desktop "$id.desktop" window.png
    mkdir -p "$root" "$bin"
    touch "$root/.installed"
    for name in $names; do
        install -m755 "$tmp/$name" "$root/$name.new"
        mv -f "$root/$name.new" "$root/$name"
        if [ ! -L "$bin/$name" ]; then ln -s "$root/$name" "$bin/$name"; fi
    done
    if [ "$package" = sensei-bundle ]; then
        mkdir -p "$(dirname "$launcher")" "$(dirname "$icon")"
        install -m644 "$tmp/window.png" "$icon"
        escaped=$(printf '%s' "$root/sensei" | sed 's/[&|]/\\&/g')
        sed "s|/usr/bin/sensei|\"$escaped\"|" "$tmp/$id.desktop" > "$launcher"
        echo "Recording requires pactl and parec (pulseaudio-utils)."
    fi
    case ":$PATH:" in
        *":$bin:"*) ;;
        *) echo "Add $bin to PATH to run sensei." ;;
    esac
}

main "$@"
