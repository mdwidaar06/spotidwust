#!/usr/bin/env bash
# One app for Apple Silicon and Intel Macs: build both and join them with lipo
# where cargo-packager expects the binary (target/release/spotidwid).
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked -p spotidwid --target aarch64-apple-darwin
cargo build --release --locked -p spotidwid --target x86_64-apple-darwin
mkdir -p target/release
lipo -create -output target/release/spotidwid \
  target/aarch64-apple-darwin/release/spotidwid \
  target/x86_64-apple-darwin/release/spotidwid
lipo -info target/release/spotidwid
