#!/usr/bin/env bash
# Reproducible web catalog build: produces crates/zelo-web/www/zelo_web.js
# and the .wasm next to the tracked index.html (output is git-ignored).
# wasm-pack drives the wasm-bindgen CLI version pinned by Cargo.lock
# (wasm-bindgen 0.2.130), so no separate install is needed.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if ! command -v wasm-pack >/dev/null 2>&1; then
  echo "wasm-pack not found; install it (https://rustwasm.github.io/wasm-pack/installer/) and re-run." >&2
  exit 1
fi

wasm-pack build crates/zelo-web \
  --target web \
  --release \
  --out-dir www \
  -- --features catalog

wasm_file="$ROOT/crates/zelo-web/www/zelo_web_bg.wasm"
if [ -f "$wasm_file" ]; then
  size="$(stat -f %z "$wasm_file" 2>/dev/null || stat -c %s "$wasm_file")"
  echo "Built web catalog: $wasm_file ($size bytes)"
fi
echo "Serve it with: python3 -m http.server --directory crates/zelo-web/www 8000"
