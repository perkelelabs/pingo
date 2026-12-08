#!/bin/sh
# Build and test inside Podman, copy the release binary to ~/.local/bin.
set -eu
cd "$(dirname "$0")"
podman run --rm \
  -v "$PWD":/src:Z -w /src \
  -v pingo-cargo-home:/usr/local/cargo/registry \
  -v pingo-cargo-target:/target -e CARGO_TARGET_DIR=/target \
  docker.io/library/rust:latest \
  sh -c 'cargo test --release && cargo build --release && cp /target/release/pingo /src/pingo.out'
mkdir -p "$HOME/.local/bin"
mv pingo.out "$HOME/.local/bin/pingo"
echo "installed $HOME/.local/bin/pingo"
