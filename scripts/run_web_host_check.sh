#!/usr/bin/env bash
# Drives the host-check page (built by scripts/build_web_host.sh) in
# headless Chrome at DPR 1, 1.5 and 2 and prints the HOSTCHECK lines
# the page writes into its DOM. Evidence for WEB_CHECKLIST steps
# 10 (DPR backing store + canvas-coordinate hit), 11 (unmount
# removes listeners/observer) and 16 (unmount removes the mirror).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
PORT="${PORT:-8137}"

python3 -m http.server --directory "$ROOT/crates/zelo-web/www-host" "$PORT" >/dev/null 2>&1 &
server_pid=$!
trap 'kill "$server_pid" 2>/dev/null || true' EXIT
sleep 1

for dpr in "" "--force-device-scale-factor=1.5" "--force-device-scale-factor=2"; do
  echo "== DPR flag: ${dpr:-default} =="
  # shellcheck disable=SC2086  # ${dpr} is either empty or one chrome flag
  "$CHROME" --headless=new --disable-gpu --hide-scrollbars \
    $dpr --virtual-time-budget=30000 --window-size=1000,800 \
    --dump-dom "http://localhost:$PORT/host.html" 2>/dev/null \
    | grep -o 'HOSTCHECK [^<]*' || true
done
