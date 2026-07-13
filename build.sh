#!/usr/bin/env bash
# Render static-site build: install the Rust/WASM toolchain, compile the
# solver to WebAssembly, then bundle the frontend with Vite.
set -euo pipefail

curl https://sh.rustup.rs -sSf | sh -s -- -y --profile minimal \
  --default-toolchain stable --target wasm32-unknown-unknown
source "$HOME/.cargo/env"

curl https://rustwasm.github.io/wasm-pack/installer/init.sh -sSf | sh

wasm-pack build crates/solver --target web --out-dir ../../web/src/pkg

cd web
npm ci
npm run build
