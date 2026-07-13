#!/usr/bin/env bash
# Render static-site build: install the Rust/WASM toolchain, compile the
# solver to WebAssembly, then bundle the frontend with Vite.
set -euo pipefail

# Render's build image ships a preinstalled, read-only Rust at /usr/local/cargo
# (RUSTUP_HOME=/usr/local/rustup). Redirect to a writable, per-build home so
# the rustup installer below doesn't try to write into that read-only tree.
export RUSTUP_HOME="$HOME/.rustup"
export CARGO_HOME="$HOME/.cargo"
export PATH="$CARGO_HOME/bin:$PATH"

curl https://sh.rustup.rs -sSf | sh -s -- -y --profile minimal \
  --default-toolchain stable --target wasm32-unknown-unknown
source "$CARGO_HOME/env"

curl https://rustwasm.github.io/wasm-pack/installer/init.sh -sSf | sh

wasm-pack build crates/solver --target web --out-dir ../../web/src/pkg

cd web
npm ci
npm run build
