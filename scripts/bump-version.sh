#!/usr/bin/env bash
# Set every checked-in version to one value, or check that they agree.
#   bash scripts/bump-version.sh 1.2.3
#   bash scripts/bump-version.sh --check
set -euo pipefail

fail() {
  printf 'bump-version: %s\n' "$*" >&2
  exit 1
}

cd "$(git rev-parse --show-toplevel)"

manifests=(Cargo.toml desktop/Cargo.toml)

# The [package] version is the first top-level `version = "..."` line.
manifest_version() {
  perl -ne 'if (/^version = "([^"]*)"\r?$/) { print $1; exit }' "$1"
}

plist_value() {
  perl -0ne 'print $1 if m{<key>\Q'"$2"'\E</key>\s*<string>([^<]*)</string>}' "$1"
}

lock_version() {
  perl -0ne 'print $1 if m{\[\[package\]\]\r?\nname = "\Q'"$2"'\E"\r?\nversion = "([^"]*)"}' "$1"
}

current() {
  printf 'Cargo.toml %s\n' "$(manifest_version Cargo.toml)"
  printf 'Cargo.lock %s\n' "$(lock_version Cargo.lock sensei)"
  printf 'desktop/Cargo.toml %s\n' "$(manifest_version desktop/Cargo.toml)"
  printf 'desktop/Cargo.lock %s\n' "$(lock_version desktop/Cargo.lock sensei-desktop)"
  printf 'macos/Info.plist:CFBundleVersion %s\n' "$(plist_value macos/Info.plist CFBundleVersion)"
  printf 'desktop/Info.plist:CFBundleVersion %s\n' "$(plist_value desktop/Info.plist CFBundleVersion)"
  printf 'desktop/Info.plist:CFBundleShortVersionString %s\n' \
    "$(plist_value desktop/Info.plist CFBundleShortVersionString)"
}

if [[ ${1:-} == --check ]]; then
  expected=$(manifest_version Cargo.toml)
  mismatched=$(current | awk -v v="$expected" '$2 != v')
  [[ -z $mismatched ]] || fail "versions disagree with Cargo.toml ($expected):
$mismatched
Run: task version:bump -- $expected"
  printf 'All versions are %s\n' "$expected"
  exit 0
fi

version=${1:-}
version=${version#v}
[[ $version =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
  fail "usage: bash scripts/bump-version.sh {X.Y.Z|--check}"

for manifest in "${manifests[@]}"; do
  perl -i -pe 'if (!$done && s/^version = "[^"]*"(?=\r?$)/version = "'"$version"'"/) { $done = 1 }' "$manifest"
done
for plist in macos/Info.plist desktop/Info.plist; do
  perl -0 -i -pe 's{(<key>(?:CFBundleVersion|CFBundleShortVersionString)</key>\s*<string>)[^<]*(</string>)}{${1}'"$version"'${2}}g' "$plist"
done
# Rewrite only the local package entries; never touch dependencies.
perl -0 -i -pe 's{(\[\[package\]\]\r?\nname = "sensei"\r?\nversion = ")[^"]*(")}{${1}'"$version"'${2}}' Cargo.lock
perl -0 -i -pe 's{(\[\[package\]\]\r?\nname = "sensei-desktop"\r?\nversion = ")[^"]*(")}{${1}'"$version"'${2}}' desktop/Cargo.lock

bash "$0" --check
