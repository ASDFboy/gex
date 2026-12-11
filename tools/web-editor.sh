#!/usr/bin/env bash
# Builds the browser GEX editor into a folder ready for a web server (GitHub Pages):
#   tools/web-editor.sh [out dir, default target/web-editor]
# Needs the wasm32-unknown-unknown target and wasm-bindgen-cli at the version in Cargo.lock.
# (No wasm-opt: it saved nothing and broke the page's function table.)
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-target/web-editor}"
cargo build --release --target wasm32-unknown-unknown -p gex-editor --bin gex
cargo build --release --target wasm32-unknown-unknown -p gex-web
rm -rf "$out" && mkdir -p "$out/play"
wasm-bindgen --target web --no-typescript --out-dir "$out" target/wasm32-unknown-unknown/release/gex.wasm
# Build's tab: the web player of this same build.
wasm-bindgen --target web --no-typescript --out-dir "$out/play" target/wasm32-unknown-unknown/release/gex_web.wasm
cp crates/gex-editor/web/play.html "$out/play/index.html"
cp crates/gex-editor/web/index.html "$out/"
cp crates/gex-editor/assets/icon.png "$out/icon.png"
ls -la "$out"
