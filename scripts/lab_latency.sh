#!/usr/bin/env bash
# lab_latency.sh — Phase 7.7 "speed kept" measurement.
# Opens 2 local fixture pages, runs the scroll/suspend/resume lab, and reports
# first-open load time and resume (tab switch back) load time from [perf] lines.
# Usage: MMB_BIN=/path/to/binary scripts/lab_latency.sh [runs=3]
# Run the same script against the before/after builds and compare.
set -uo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
BIN="${MMB_BIN:-$HERE/../crates/mmbrowser/target/release/mmbrowser}"
RUNS="${1:-3}"
[ -x "$BIN" ] || { echo "build first: cargo build --release" >&2; exit 1; }
ALL="$(mktemp -d /tmp/mmb-lat.XXXXXX)"
trap 'rm -rf "$ALL"' EXIT

for run in $(seq 1 "$RUNS"); do
  OUT="$ALL/$run"; mkdir -p "$OUT/xdg" "$OUT/cfg" "$OUT/cache"
  python3 "$HERE/fixture_server.py" 0 > "$OUT/server.log" 2>&1 &
  SRV=$!
  PORT=""
  for _ in $(seq 1 50); do
    PORT="$(awk -F'=' '/READY port=/ {print $2}' "$OUT/server.log" 2>/dev/null | tr -d '\r')"
    [ -n "$PORT" ] && break
    sleep 0.1
  done
  if [ -z "$PORT" ]; then
    echo "lab-latency: fixture server failed" >&2
    kill "$SRV" 2>/dev/null || true
    exit 2
  fi
  XDG_DATA_HOME="$OUT/xdg" XDG_CONFIG_HOME="$OUT/cfg" XDG_CACHE_HOME="$OUT/cache" \
    "$BIN" --tabs 2 --url "http://127.0.0.1:$PORT/long.html" \
    --url2 "http://127.0.0.1:$PORT/long2.html" --suspend-after 4 --lab-resume \
    > "$OUT/app.log" 2>&1 || true
  kill "$SRV" 2>/dev/null || true
  wait "$SRV" 2>/dev/null || true
  echo "run $run: $(grep -oE 'SUMMARY: (PASS|FAIL)' "$OUT/app.log" | tail -1)"
done

awk '/\[perf\] tab .* (open|resume) load/ {kind=$4; v=$(NF-1); n[kind]++; s[kind]+=v;
      if(!min[kind]||v<min[kind])min[kind]=v; if(v>max[kind])max[kind]=v}
     END {for (k in n) printf "%s_load_ms min/avg/max = %d / %.0f / %d (n=%d)\n",
                       k, min[k], s[k]/n[k], max[k], n[k]}' "$ALL"/*/app.log | sort
