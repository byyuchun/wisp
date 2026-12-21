#!/usr/bin/env bash
set -euo pipefail

export PATH="${HOME}/.cargo/bin:/opt/homebrew/opt/rustup/bin:${PATH}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
rustup target add wasm32-unknown-unknown >/dev/null
cargo build --release --target wasm32-unknown-unknown --lib
rm -rf web/pkg dist
wasm-bindgen --target web --out-dir web/pkg target/wasm32-unknown-unknown/release/wisp.wasm
mkdir -p dist
cp web/index.html web/style.css web/app.js dist/
cp -R web/pkg dist/pkg
