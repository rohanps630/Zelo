#!/usr/bin/env bash
# Failure-path tests for scripts/run_web_host_check.sh (P2-14 follow-up):
# a mock browser emits controlled fixture output, so the gate is exercised
# without Chrome or a real page.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SCRIPT="$ROOT/scripts/run_web_host_check.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

mkdir -p "$tmp/www"
echo '<html><body><pre>HOSTCHECK RUNNING</pre></body></html>' > "$tmp/www/host.html"

cat > "$tmp/mock-chrome" <<'EOF'
#!/usr/bin/env bash
mode="${MOCK_MODE:-pass}"
if [ "$mode" = "crash" ]; then
  echo "simulated browser failure" >&2
  exit 3
fi
if [ "$mode" = "empty" ]; then
  echo "<html><body><pre>no output</pre></body></html>"
  exit 0
fi
lines="HOSTCHECK PASS mounted label=count 0
HOSTCHECK PASS theme-css-var --zelo-bg=#123456
HOSTCHECK PASS backing-store dpr=1 backing=800x600
HOSTCHECK PASS mirror-click label=count 1
HOSTCHECK PASS canvas-click label=count 2 at 400,300
HOSTCHECK PASS unmount-removes-mirror mirror=null
HOSTCHECK PASS unmount-inert backing=800x600"
case "$mode" in
  fail-line)
    lines="$lines
HOSTCHECK FAIL canvas-click label=count 2" ;;
  missing-marker)
    lines="$(printf '%s\n' "$lines" | grep -v 'unmount-inert')" ;;
esac
if [ "$mode" != "missing-done" ]; then
  lines="$lines
HOSTCHECK DONE"
fi
if [ "$mode" = "script-only" ]; then
  printf '<pre id="result">HOSTCHECK RUNNING</pre><script>/*\n%s\n*/</script>\n' "$lines"
  exit 0
fi
echo '<html><body><pre id="result">'
printf '%s\n' "$lines"
echo '</pre></body></html>'
EOF
chmod +x "$tmp/mock-chrome"

failures=0
run_case() {
  local mode="$1" want="$2" port="$3"
  local status=0
  MOCK_MODE="$mode" CHROME="$tmp/mock-chrome" PORT="$port" \
    WEB_HOST_DIR="$tmp/www" START_TIMEOUT=5 \
    bash "$SCRIPT" >"$tmp/out-$mode.log" 2>&1 || status=$?
  if [ "$want" = "pass" ] && [ "$status" -ne 0 ]; then
    echo "FAIL: mode $mode should pass but exited $status" >&2
    cat "$tmp/out-$mode.log" >&2
    failures=$((failures + 1))
  elif [ "$want" = "fail" ] && [ "$status" -eq 0 ]; then
    echo "FAIL: mode $mode should fail but passed" >&2
    cat "$tmp/out-$mode.log" >&2
    failures=$((failures + 1))
  else
    echo "ok: mode $mode ($want, exit $status)"
  fi
}

run_case pass pass 18137
run_case fail-line fail 18138
run_case missing-done fail 18139
run_case missing-marker fail 18140
run_case crash fail 18141
run_case empty fail 18142
run_case script-only fail 18143

exit "$failures"
