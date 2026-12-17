#!/bin/sh
# Exercise the installer without network, root access or the real home directory.
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work/test home" XDG_DATA_HOME="$work/share" fixtures="$work/assets"
mkdir -p "$work/bin" "$fixtures"
export PATH="$work/bin:$PATH"
cat > "$work/bin/uname" <<'SH'
#!/bin/sh
case "$1" in
    -s) echo Linux ;;
    -m) echo x86_64 ;;
esac
SH
cat > "$work/bin/curl" <<'SH'
#!/bin/sh
case "$2" in
    -w) echo https://github.com/iwonderdesigns/sensei/releases/tag/v1.2.3 ;;
    *) cp "$fixtures/${2##*/}" "$4" ;;
esac
SH
chmod +x "$work/bin/"*
id=com.iwonderdesigns.sensei
cp "packaging/linux/$id.desktop" desktop/icons/window.png "$fixtures"
(
    cd "$fixtures"
    echo cli > sensei
    echo gui > sensei-desktop
    tar czf sensei_1.2.3_linux_amd64.tar.gz sensei sensei-desktop "$id.desktop" window.png
    sha256sum ./*.tar.gz | sed 's|  \./|  |' > checksums.txt
)
run() { sh scripts/install.sh --user "$@"; }
bin=$HOME/.local/bin
launcher=$XDG_DATA_HOME/applications/$id.desktop
run --cli-only
test -x "$bin/sensei"
test ! -e "$bin/sensei-desktop"
test ! -e "$launcher"
run
run
test -x "$bin/sensei-desktop"
grep -F "Exec=\"$HOME/.local/lib/sensei/sensei\" companion" "$launcher"
test -f "$XDG_DATA_HOME/icons/hicolor/128x128/apps/$id.png"
echo corrupted >> "$fixtures/sensei_1.2.3_linux_amd64.tar.gz"
if run; then exit 1; fi
test "$(cat "$bin/sensei")" = cli
run --uninstall
test ! -L "$bin/sensei"
test ! -L "$bin/sensei-desktop"
test ! -e "$launcher"

# Fake privilege escalation and package managers. Never run a host installer.
cat > "$work/bin/sudo" <<'SH'
#!/bin/sh
exec "$@"
SH
cat > "$work/bin/dnf" <<'SH'
#!/bin/sh
echo "$@" > "$fixtures/call"
SH
chmod +x "$work/bin/sudo" "$work/bin/dnf"
cp "$work/bin/dnf" "$work/bin/apt-get"
# Isolate command lookup from the host package managers.
for cmd in mktemp rm grep awk cut sha256sum cp id; do
    ln -s "$(command -v "$cmd")" "$work/bin/$cmd"
done
for format in deb rpm; do
    if [ "$format" = rpm ]; then rm "$work/bin/apt-get"; fi
    for package in sensei-bundle sensei-cli; do
        set --
        if [ "$package" = sensei-cli ]; then set -- --cli-only; fi
        file=${package}_1.2.3_linux_amd64.$format
        (cd "$fixtures" && echo package > "$file" && sha256sum "$file" > checksums.txt)
        PATH="$work/bin" /bin/sh scripts/install.sh "$@"
        grep -F "/$file" "$fixtures/call"
        PATH="$work/bin" /bin/sh scripts/install.sh "$@" --uninstall
        grep -Fx "remove $package" "$fixtures/call"
    done
done
