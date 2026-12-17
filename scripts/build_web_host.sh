#!/usr/bin/env bash
# Builds the minimal host-check page (crates/zelo-web/www-host/host.html)
# for WEB_CHECKLIST steps 10/11/16: a one-button app built on
# `zelo_web::mount` WITHOUT the catalog feature, keeping its WebHandle
# so the page can unmount for real. Output next to the tracked
# host.html is git-ignored; the bundle is a check artifact, not the
# demo bundle, so no size budget gate applies here.
#
# Serve + drive (headless Chrome; add --force-device-scale-factor
# 1.5/2.0 for the step-10 DPR runs):
#   python3 -m http.server --directory crates/zelo-web/www-host 8000
#   "Google Chrome" --headless=new --disable-gpu \
#     --virtual-time-budget=30000 --dump-dom http://localhost:8000/host.html \
#     | grep HOSTCHECK
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if ! command -v wasm-pack >/dev/null 2>&1; then
  echo "wasm-pack not found; install it (https://rustwasm.github.io/wasm-pack/installer/) and re-run." >&2
  exit 1
fi

# Only the host-check app, no catalog: wasm-pack passes the feature
# selection to cargo after `--`.
wasm-pack build crates/zelo-web \
  --target web \
  --release \
  --out-dir www-host \
  --out-name host_check \
  -- --no-default-features --features host-check

# Same lazy fallback fonts as the demo build (fetched on demand by the
# web font loader; harmless if a script subset is never requested).
fonts_src="$ROOT/crates/zelo-web/assets/fonts"
if [ -d "$fonts_src" ]; then
  mkdir -p "$ROOT/crates/zelo-web/www-host/fonts"
  cp -R "$fonts_src/." "$ROOT/crates/zelo-web/www-host/fonts/"
  echo "Copied lazy fallback fonts: $fonts_src -> crates/zelo-web/www-host/fonts/"
fi

echo "Serve it with: python3 -m http.server --directory crates/zelo-web/www-host 8000"
