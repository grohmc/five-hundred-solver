#!/bin/sh
# Compile the engine to WebAssembly and put it next to the web app.
set -e
cd "$(dirname "$0")/engine"
command -v cargo >/dev/null || PATH="$(brew --prefix rustup)/bin:$PATH"
cargo build --release --lib --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/five_hundred.wasm ../web/engine.wasm
