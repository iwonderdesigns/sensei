#!/usr/bin/env bash
# The same seven executables feed the CLI archives and universal Mac app.
set -euo pipefail
[[ ${1:-} =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || exit 1
export SENSEI_CANDIDATE=${1#v}
goreleaser build --snapshot --clean --timeout=45m
[[ $(target/aarch64-apple-darwin/release/sensei --version) == "sensei $1" ]]
cargo build --manifest-path desktop/Cargo.toml --locked --release \
  --target-dir target --target aarch64-apple-darwin --target x86_64-apple-darwin
