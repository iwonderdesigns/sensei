#!/usr/bin/env bash
set -euo pipefail
[[ ${1:-} =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || exit 1
export SENSEI_VERSION=$1
case "$RUNNER_OS" in
  macOS)
    # Prefer the Rustup compiler over a Homebrew rustc.
    PATH="$(dirname "$(rustup which --toolchain stable rustc)"):$PATH"
    xcodebuild -version
    targets=(aarch64-apple-darwin)
    ;;
  Linux)
    targets=(x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu)
    export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
    export CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc
    export CXX_aarch64_unknown_linux_gnu=aarch64-linux-gnu-g++
    export AR_aarch64_unknown_linux_gnu=aarch64-linux-gnu-ar
    export PKG_CONFIG_ALLOW_CROSS_aarch64_unknown_linux_gnu=1
    export PKG_CONFIG_SYSROOT_DIR_aarch64_unknown_linux_gnu=${ARM64_SYSROOT:?}
    export PKG_CONFIG_LIBDIR_aarch64_unknown_linux_gnu=$ARM64_SYSROOT/usr/lib/aarch64-linux-gnu/pkgconfig:$ARM64_SYSROOT/usr/share/pkgconfig
    ;;
  Windows)
    targets=(x86_64-pc-windows-msvc)
    export OPENSSL_SRC_PERL=C:/Strawberry/perl/bin/perl.exe
    ;;
  *) exit 1 ;;
esac
rustup target add --toolchain stable "${targets[@]}"
args=(--locked --release --target-dir target)
for triple in "${targets[@]}"; do
  args+=(--target "$triple")
done
rustup run stable cargo build "${args[@]}" --bin sensei
binary=sensei
if [[ $RUNNER_OS == Windows ]]; then binary=sensei.exe; fi
[[ $("target/${targets[0]}/release/$binary" --version | tr -d '\r') == "sensei $1" ]]
rustup run stable cargo build --manifest-path desktop/Cargo.toml "${args[@]}"

# Stage only executables, retaining the target directory even for Windows.
for triple in "${targets[@]}"; do
  dest="target/candidate/$triple/release"
  mkdir -p "$dest"
  cp "target/$triple/release/$binary" "$dest/"
  cp "target/$triple/release/${binary/sensei/sensei-desktop}" "$dest/"
done
