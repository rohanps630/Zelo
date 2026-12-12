#!/usr/bin/env bash
# Reproducible web catalog build: produces crates/zelo-web/www/zelo_web.js
# and the .wasm next to the tracked index.html (output is git-ignored).
# wasm-pack drives the wasm-bindgen CLI version pinned by Cargo.lock
# (wasm-bindgen 0.2.130), so no separate install is needed. wasm-pack
# already runs wasm-opt on the release binary when it can fetch/find
# it, so this script adds no separate wasm-opt dependency.
#
# Bundle budget (V6-17): the gzipped demo wasm must stay within
# ZELO_WEB_GZ_BUDGET_BYTES (default 1.5 MiB = 1572864 bytes). Measured
# 2026-12-11: raw 3,401,790 B / gz 1,354,666 B. Raise the budget only
# deliberately, with the new size recorded (see docs/WEB_CHECKLIST.md).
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
if [ ! -f "$wasm_file" ]; then
  echo "error: expected wasm output missing at $wasm_file" >&2
  exit 1
fi

# Size report + budget gate (gzip at the default level, matching the
# numbers recorded in docs/WEB_CHECKLIST.md).
raw_bytes="$(stat -f %z "$wasm_file" 2>/dev/null || stat -c %s "$wasm_file")"
gz_bytes="$(gzip -c "$wasm_file" | wc -c | tr -d ' ')"
budget_bytes="${ZELO_WEB_GZ_BUDGET_BYTES:-1572864}"
mib() { awk -v b="$1" 'BEGIN { printf "%.2f", b / 1048576 }'; }
echo "Built web catalog: $wasm_file"
echo "  wasm raw: $raw_bytes bytes ($(mib "$raw_bytes") MiB)"
echo "  wasm gz:  $gz_bytes bytes ($(mib "$gz_bytes") MiB) (budget $budget_bytes bytes / $(mib "$budget_bytes") MiB)"
if [ "$gz_bytes" -gt "$budget_bytes" ]; then
  echo "error: gzipped bundle ($(mib "$gz_bytes") MiB) exceeds the $(mib "$budget_bytes") MiB budget; trim the demo or raise ZELO_WEB_GZ_BUDGET_BYTES deliberately (see docs/WEB_CHECKLIST.md)." >&2
  exit 1
fi
echo "Serve it with: python3 -m http.server --directory crates/zelo-web/www 8000"
