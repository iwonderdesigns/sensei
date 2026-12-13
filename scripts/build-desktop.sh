#!/bin/sh
# Build a self-contained local macOS app, without modifying the installed CLI.
set -eu
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
profile="${PROFILE:-debug}"
case "$profile" in
    debug) set -- ;;
    release) set -- --release ;;
    *) echo "PROFILE must be debug or release" >&2; exit 1 ;;
esac
cargo build --locked --bin sensei "$@"
CARGO_TARGET_DIR="$CARGO_TARGET_DIR/desktop" CARGO_HOME="${DESKTOP_CARGO_HOME:-${CARGO_HOME:-$HOME/.cargo}}" cargo build --locked --manifest-path desktop/Cargo.toml "$@"
out="$CARGO_TARGET_DIR/$profile"
app="$out/Sensei.app"
bin="$app/Contents/MacOS"
mkdir -p "$bin" "$app/Contents/Resources"
cp desktop/icons/Sensei.icns "$app/Contents/Resources/Sensei.icns"
cp desktop/Info.plist "$app/Contents/Info.plist"
install -m 755 "$out/sensei" "$bin/sensei"
install -m 755 "$CARGO_TARGET_DIR/desktop/$profile/sensei-desktop" "$bin/sensei-desktop"
identity=${SENSEI_SIGN_IDENTITY:--}
codesign --force --sign "$identity" --options runtime --entitlements macos/sensei.entitlements "$bin/sensei"
codesign --force --sign "$identity" --options runtime --entitlements macos/sensei.entitlements "$app"
codesign --verify --deep --strict "$app"
echo "$app"
