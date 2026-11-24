#!/usr/bin/env bash
# lab_idle.sh — Phase 7.7 regression: a background tab that keeps reloading must
# still be suspended once it is idle. Serves a page that reloads itself every
# 1.5 s, opens it in tab 1, focuses tab 2 (a click-equivalent), then waits.
#
# PASS = tab 1 gets `[suspend] tab 1 suspended` while still reloading on its own.
# Before 7.7 load events refreshed last_focus, so this tab never became idle.
#
# Usage: scripts/lab_idle.sh            (build first: cargo build --release)
#        MMB_BIN=/path/to/binary scripts/lab_idle.sh   (before/after comparison)
set -uo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
BIN="${MMB_BIN:-$HERE/../crates/mmbrowser/target/release/mmbrowser}"
[ -x "$BIN" ] || { echo "build first: cargo build --release" >&2; exit 1; }

OUT="$(mktemp -d /tmp/mmb-lab-idle.XXXXXX)"
APP_PID=""
SRV_PID=""
cleanup() {
  [ -n "$APP_PID" ] && kill "$APP_PID" 2>/dev/null || true
  [ -n "$SRV_PID" ] && kill "$SRV_PID" 2>/dev/null || true
  rm -rf "$OUT"
}
trap cleanup EXIT

mkdir -p "$OUT/www" "$OUT/xdg" "$OUT/cfg" "$OUT/cache"
cat > "$OUT/www/reload.html" <<'HTML'
<!doctype html><meta charset="utf-8"><title>reload-lab</title>
<body style="background:#1b1b20;color:#e6e6ea;font-family:system-ui">
<p>this page reloads itself every 1.5 s</p>
<script>setTimeout(function () { location.reload(); }, 1500);</script>
</body>
HTML

python3 - "$OUT/www" > "$OUT/server.log" 2>&1 <<'PY' &
import http.server, os, socketserver, sys
os.chdir(sys.argv[1])
class H(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass
with socketserver.TCPServer(("127.0.0.1", 0), H) as srv:
    print(f"PORT={srv.server_address[1]}", flush=True)
    srv.serve_forever()
PY
SRV_PID=$!
PORT=""
for _ in $(seq 1 50); do
  PORT="$(sed -n 's/^PORT=//p' "$OUT/server.log" | head -1)"
  [ -n "$PORT" ] && break
  sleep 0.1
done
[ -n "$PORT" ] || { echo "lab-idle: local server did not start" >&2; exit 2; }

export XDG_DATA_HOME="$OUT/xdg" XDG_CONFIG_HOME="$OUT/cfg" XDG_CACHE_HOME="$OUT/cache"
"$BIN" --tabs 2 --url "http://127.0.0.1:$PORT/reload.html" --url2 about:home \
  --suspend-after 5 --lab-idle > "$OUT/app.log" 2>&1 &
APP_PID=$!

# The lab itself waits 3 s + 20 s and quits; give it headroom.
for _ in $(seq 1 40); do
  kill -0 "$APP_PID" 2>/dev/null || break
  sleep 1
done
kill "$APP_PID" 2>/dev/null || true
wait "$APP_PID" 2>/dev/null || true

reloads=$(grep -c '\[perf\] tab 1 open load' "$OUT/app.log" 2>/dev/null || true)
hist=$(sqlite3 "$OUT/xdg/mmbrowser/state.db" \
  "SELECT COUNT(*) FROM history WHERE url LIKE '%reload.html%'" 2>/dev/null || echo "?")
suspend=$(grep -c '\[suspend\] tab 1 suspended' "$OUT/app.log" 2>/dev/null || true)
live_flag=$(sqlite3 "$OUT/xdg/mmbrowser/state.db" "SELECT live FROM tabs WHERE id=1" 2>/dev/null || echo "?")
verdict=$(grep -oE 'SUMMARY: (PASS|FAIL)' "$OUT/app.log" | tail -1)
echo "lab-idle: binary=$BIN"
echo "lab-idle: tab1 perf_loads=$reloads history_rows=$hist suspend_events=$suspend db_live=$live_flag verdict=${verdict:-none}"
if [ "$verdict" = "SUMMARY: PASS" ]; then
  echo "lab-idle: SUMMARY: PASS"
  exit 0
fi
echo "lab-idle: SUMMARY: FAIL (background auto-reload tab was not suspended)"
exit 1
