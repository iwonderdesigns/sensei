#!/usr/bin/env bash
set -euo pipefail
script="$(cd "$(dirname "$0")" && pwd)/release-binary.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export SENSEI_PREBUILT_DIR="$work/prebuilt"
export SENSEI_VERSION=v1.2.3
export GITHUB_REF_NAME=v1.2.3
cd "$work"

for target in aarch64-apple-darwin x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu; do
  mkdir -p "$SENSEI_PREBUILT_DIR/$target/release"
  for binary in sensei sensei-desktop; do
    printf '%s\n' "$target/$binary" > "$SENSEI_PREBUILT_DIR/$target/release/$binary"
    args=(build "--target=$target")
    if [[ $binary == sensei-desktop ]]; then
      args+=(--manifest-path=desktop/Cargo.toml)
    fi
    bash "$script" "${args[@]}"
    cmp "$SENSEI_PREBUILT_DIR/$target/release/$binary" "target/$target/release/$binary"
    test -x "target/$target/release/$binary"
    # A prebuilt directory can already be Cargo's output directory.
    SENSEI_PREBUILT_DIR="$work/target" bash "$script" "${args[@]}"
  done
done

if SENSEI_VERSION=v1.2.4 bash "$script" build --target=aarch64-apple-darwin; then
  echo "Accepted mismatched release versions" >&2
  exit 1
fi
for target in x86_64-pc-windows-gnu x86_64-pc-windows-msvc; do
  if bash "$script" build "--target=$target"; then
    echo "Accepted retired target: $target" >&2
    exit 1
  fi
  test ! -e "target/$target"
done
echo "Release binary staging checks passed"
