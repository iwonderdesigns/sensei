#!/usr/bin/env bash
# GoReleaser's Rust builder expects Cargo's target/<triple>/release layout.
set -euo pipefail
[[ ${2:-} == --target=* ]] || exit 1
target=${2#--target=}
case "$target" in
  aarch64-apple-darwin|aarch64-unknown-linux-gnu|x86_64-unknown-linux-gnu) binary=sensei ;;
  x86_64-pc-windows-gnu) binary=sensei.exe ;;
  *) echo "Unexpected target: $target" >&2; exit 1 ;;
esac

for arg in "$@"; do
  if [[ $arg == --manifest-path=desktop/Cargo.toml ]]; then
    binary=${binary/sensei/sensei-desktop}
  fi
done

# Never silently mix a downloaded build and a locally compiled one.
if [[ $SENSEI_VERSION != "$GITHUB_REF_NAME" ]]; then
  echo "Expected $GITHUB_REF_NAME, GoReleaser requested $SENSEI_VERSION" >&2
  exit 1
fi
path="$target/release/$binary"
# Local snapshots cross-compile with MinGW. Release CI uses native MSVC.
source_path=${path/x86_64-pc-windows-gnu/x86_64-pc-windows-msvc}
mkdir -p "target/$target/release"
if [[ ! "$SENSEI_PREBUILT_DIR/$source_path" -ef "target/$path" ]]; then
  install -m 755 "$SENSEI_PREBUILT_DIR/$source_path" "target/$path"
fi
