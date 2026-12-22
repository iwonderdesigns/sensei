#!/usr/bin/env bash
# Point the Arch recipe at a published release, with its published checksums.
# Usage: scripts/update-arch-package.sh [vX.Y.Z]   (default: the latest release)
set -euo pipefail
cd "$(dirname "$0")/.."
recipe=packaging/arch/PKGBUILD
url=https://github.com/iwonderdesigns/sensei

tag=${1:-}
if [[ -z $tag ]]; then
    latest=$(curl -fsSL -o /dev/null -w '%{url_effective}' "$url/releases/latest")
    tag=${latest##*/}
fi
version=${tag#v}
if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "Not a release version: $tag" >&2
    exit 1
fi

checksums=$(curl -fsSL "$url/releases/download/v$version/checksums.txt")
checksum() {
    local sum
    sum=$(awk -v name="sensei_${version}_linux_$1.tar.gz" '$2 == name { print $1 }' <<< "$checksums")
    if [[ ! $sum =~ ^[0-9a-f]{64}$ ]]; then
        echo "v$version has no valid checksum for linux_$1" >&2
        return 1
    fi
    echo "$sum"
}
amd64=$(checksum amd64)
arm64=$(checksum arm64)

pkgrel=1
# Keep a packaging-only revision when the version is unchanged.
if grep -Fxq "pkgver=$version" "$recipe"; then
    pkgrel=$(sed -n 's/^pkgrel=//p' "$recipe")
fi
sed -i.bak \
    -e "s/^pkgver=.*/pkgver=$version/" \
    -e "s/^pkgrel=.*/pkgrel=$pkgrel/" \
    -e "s/^sha256sums_x86_64=.*/sha256sums_x86_64=('$amd64')/" \
    -e "s/^sha256sums_aarch64=.*/sha256sums_aarch64=('$arm64')/" \
    "$recipe"
rm "$recipe.bak"
bash scripts/test-arch-package.sh
echo "$recipe now targets v$version"
