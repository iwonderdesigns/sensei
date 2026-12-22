#!/usr/bin/env bash
# Inspect the recipe and stage its payload without pacman or network access.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
source packaging/arch/PKGBUILD
[[ $pkgname == sensei-bin && ${arch[*]} == 'x86_64 aarch64' ]]
[[ ${source_x86_64[0]} == "$url/releases/download/v$pkgver/sensei_${pkgver}_linux_amd64.tar.gz" ]]
[[ ${source_aarch64[0]} == "$url/releases/download/v$pkgver/sensei_${pkgver}_linux_arm64.tar.gz" ]]
[[ ${sha256sums_x86_64[0]} =~ ^[0-9a-f]{64}$ && ${sha256sums_aarch64[0]} =~ ^[0-9a-f]{64}$ ]]
[[ ${sha256sums_x86_64[0]} != "${sha256sums_aarch64[0]}" ]]
srcdir=$work/src
pkgdir=$work/pkg
mkdir -p "$srcdir"
printf '#!/bin/sh\necho cli\n' > "$srcdir/sensei"
printf '#!/bin/sh\necho desktop\n' > "$srcdir/sensei-desktop"
cp packaging/linux/com.iwonderdesigns.sensei.desktop desktop/icons/window.png README.md "$srcdir"
cp -r packaging/omarchy/plugins/iwonderdesigns.sensei "$srcdir/omarchy-plugin"
cp scripts/install-omarchy-plugin.sh "$srcdir"
package
[[ $("$pkgdir/usr/bin/sensei") == cli ]]
[[ $("$pkgdir/usr/bin/sensei-desktop") == desktop ]]
cmp "$srcdir/com.iwonderdesigns.sensei.desktop" "$pkgdir/usr/share/applications/com.iwonderdesigns.sensei.desktop"
cmp "$srcdir/window.png" "$pkgdir/usr/share/icons/hicolor/128x128/apps/com.iwonderdesigns.sensei.png"
cmp "$srcdir/omarchy-plugin/manifest.json" "$pkgdir/usr/share/sensei/omarchy-plugin/manifest.json"
cmp "$srcdir/omarchy-plugin/SenseiIcon.qml" "$pkgdir/usr/share/sensei/omarchy-plugin/SenseiIcon.qml"
[[ -x "$pkgdir/usr/share/sensei/install-omarchy-plugin.sh" ]]
[[ $(find "$pkgdir" -type f | wc -l) == 13 ]]
echo 'Arch recipe checks passed'
