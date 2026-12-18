#!/usr/bin/env bash
# Drives the host-check page (built by scripts/build_web_host.sh) in
# headless Chrome at DPR 1, 1.5 and 2 and prints the HOSTCHECK lines
# the page writes into its DOM. Evidence for WEB_CHECKLIST steps
# 10 (DPR backing store + canvas-coordinate hit), 11 (unmount
# removes listeners/observer) and 16 (unmount removes the mirror).
#
# The check is a gate, not a printout: it exits non-zero when the
# browser fails, when no HOSTCHECK output appears, when any line
# reports FAIL, when the page never reaches HOSTCHECK DONE, or when
# a required PASS marker is missing for any DPR (P2-14 follow-up).
# Every requirement is read from the host page's own contract
# (crates/zelo-web/www-host/host.html: `report(name, pass, detail)`).
#
# Overrides for tests: CHROME (the browser command), PORT,
# WEB_HOST_DIR (served directory), START_TIMEOUT (seconds).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
PORT="${PORT:-8137}"
SERVE_DIR="${WEB_HOST_DIR:-$ROOT/crates/zelo-web/www-host}"
START_TIMEOUT="${START_TIMEOUT:-10}"

# One PASS line per check the host page reports (host.html `report(..)`).
REQUIRED=(mounted theme-css-var backing-store mirror-click canvas-click \
  held-enter held-space unmount-removes-mirror unmount-inert)

fail() {
  echo "host-check FAIL: $*" >&2
  exit 1
}

[ -d "$SERVE_DIR" ] || fail "missing host-check page directory: $SERVE_DIR (run scripts/build_web_host.sh)"
[ -f "$SERVE_DIR/host.html" ] || fail "missing $SERVE_DIR/host.html"
if [ ! -x "$CHROME" ] && ! command -v "$CHROME" >/dev/null 2>&1; then
  fail "browser not runnable: $CHROME (set CHROME=/path/to/chrome)"
fi

# Never reuse a foreign or stale server on the port: a leftover server
# would answer with old output and fake a pass.
if ! python3 - "$PORT" <<'PY'
import socket, sys
s = socket.socket()
try:
    s.bind(("127.0.0.1", int(sys.argv[1])))
except OSError:
    sys.exit(1)
finally:
    s.close()
PY
then
  fail "port $PORT is already in use; pick another with PORT=<port>"
fi

server_log="$(mktemp)"
python3 -m http.server --directory "$SERVE_DIR" --bind 127.0.0.1 "$PORT" >"$server_log" 2>&1 &
server_pid=$!
out_file=""
err_file=""
cleanup() {
  if [ -n "$out_file" ]; then rm -f "$out_file"; fi
  if [ -n "$err_file" ]; then rm -f "$err_file"; fi
  rm -f "$server_log"
  # Stop only the server this script started.
  kill "$server_pid" 2>/dev/null || true
  wait "$server_pid" 2>/dev/null || true
}
trap cleanup EXIT

# Reliable startup detection: poll until the page is actually served.
ready=0
for _ in $(seq 1 $((START_TIMEOUT * 10))); do
  if ! kill -0 "$server_pid" 2>/dev/null; then
    break
  fi
  if python3 - "$PORT" <<'PY' 2>/dev/null
import sys, urllib.request
urllib.request.urlopen(f"http://127.0.0.1:{sys.argv[1]}/host.html", timeout=1).read(1)
PY
  then
    ready=1
    break
  fi
  sleep 0.1
done
if [ "$ready" != 1 ]; then
  cat "$server_log" >&2 || true
  fail "host-check server did not start on port $PORT within ${START_TIMEOUT}s"
fi

status=0
# Each run pins the expected DPR (F21): the reported backing-store marker must
# agree with the requested ratio, not just be present.
for spec in "default|1|" "1.5|1.5|--force-device-scale-factor=1.5" "2|2|--force-device-scale-factor=2"; do
  label="${spec%%|*}"
  rest="${spec#*|}"
  expected_dpr="${rest%%|*}"
  dpr="${rest#*|}"
  echo "== DPR flag: $label (expected $expected_dpr) =="
  out_file="$(mktemp)"
  err_file="$(mktemp)"
  # shellcheck disable=SC2086  # ${dpr} is either empty or one chrome flag
  if ! "$CHROME" --headless=new --disable-gpu --hide-scrollbars \
      $dpr --virtual-time-budget=30000 --window-size=1000,800 \
      --dump-dom "http://127.0.0.1:$PORT/host.html" >"$out_file" 2>"$err_file"; then
    sed 's/^/  chrome: /' "$err_file" >&2 || true
    echo "host-check FAIL (${label}): browser exited non-zero" >&2
    status=1
    rm -f "$out_file" "$err_file"; out_file=""; err_file=""
    continue
  fi
  # Script text and comments in --dump-dom also contain marker strings.
  # Only the completed result element is evidence of a running host.
  lines="$(python3 - "$out_file" <<'PYTHON'
from html.parser import HTMLParser
import sys

class Results(HTMLParser):
    inside = False
    def handle_starttag(self, tag, attrs):
        if tag == "pre" and dict(attrs).get("id") == "result":
            self.inside = True
    def handle_endtag(self, tag):
        if tag == "pre":
            self.inside = False
    def handle_data(self, data):
        if self.inside:
            for line in data.splitlines():
                if line.startswith("HOSTCHECK "):
                    print(line)

with open(sys.argv[1], encoding="utf-8") as dom:
    Results().feed(dom.read())
PYTHON
)"
  if [ -z "$lines" ]; then
    sed 's/^/  chrome: /' "$err_file" >&2 || true
    echo "host-check FAIL (${label}): no HOSTCHECK output in the dumped DOM" >&2
    status=1
    rm -f "$out_file" "$err_file"; out_file=""; err_file=""
    continue
  fi
  printf '%s\n' "$lines" | sed 's/^/  /'
  if printf '%s\n' "$lines" | grep -q 'HOSTCHECK FAIL'; then
    echo "host-check FAIL (${label}): a host check reported FAIL" >&2
    status=1
  fi
  if ! printf '%s\n' "$lines" | grep -qx 'HOSTCHECK DONE'; then
    echo "host-check FAIL (${label}): the page did not finish (no HOSTCHECK DONE)" >&2
    status=1
  fi
  for name in "${REQUIRED[@]}"; do
    if ! printf '%s\n' "$lines" | grep -q "^HOSTCHECK PASS ${name} "; then
      echo "host-check FAIL (${label}): missing required marker: PASS ${name}" >&2
      status=1
    fi
  done
  if ! printf '%s\n' "$lines" | python3 -c '
import re, sys
lines = sys.stdin.read().splitlines()
expected = float(sys.argv[1])
for line in lines:
    if line.startswith("HOSTCHECK PASS backing-store "):
        match = re.search(r"(?:^| )dpr=([0-9.]+)", line)
        if match:
            actual = float(match.group(1))
            if abs(actual - expected) <= 0.01:
                sys.exit(0)
            print(f"reported dpr {actual} != expected {expected}", file=sys.stderr)
            sys.exit(1)
sys.exit(1)
' "$expected_dpr"; then
    echo "host-check FAIL (${label}): backing-store DPR does not match requested $expected_dpr" >&2
    status=1
  fi
  rm -f "$out_file" "$err_file"; out_file=""; err_file=""
done
exit "$status"
