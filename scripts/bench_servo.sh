#!/usr/bin/env bash
# bench_servo.sh — ROADMAP 5.4: Servo vs mmbrowser (WebKitGTK), one page each.
# Usage: bench_servo.sh [outdir] [settle_secs]
# Per site: (a) servoshell headless screenshot (render check), (b) PSS/RSS of
# the windowed process tree after SETTLE seconds, for servoshell and mmbrowser.
# Output: <outdir>/mem.tsv and <outdir>/servo-*.png. Opens real windows.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-/tmp/mmb-bench-servo}"
SETTLE="${2:-20}"
SERVO=/opt/servo/servoshell
MMB="$ROOT/crates/mmbrowser/target/release/mmbrowser"
[ -x "$MMB" ] || MMB="$ROOT/crates/mmbrowser/target/debug/mmbrowser"
mkdir -p "$OUT"

SITES=(
  'https://en.wikipedia.org/wiki/Rust_(programming_language)'
  https://github.com/rust-lang/rust
  https://docs.rs/gtk/0.18.2/gtk/
  https://news.ycombinator.com/
  https://www.reddit.com/
  https://www.detik.com/
  https://www.kompas.com/
  https://www.tokopedia.com/
  https://www.youtube.com/
  https://www.google.com/search?q=rust
  https://developer.mozilla.org/en-US/docs/Web/JavaScript
  https://stackoverflow.com/
)

slug() { echo "$1" | sed -E 's#https?://##; s#[^A-Za-z0-9]+#_#g' | cut -c1-40; }

measure() { # engine url cmd... -> appends a TSV row
  local eng="$1" url="$2"; shift 2
  "$@" >/dev/null 2>&1 &
  local pid=$!
  sleep "$SETTLE"
  local line; line=$("$ROOT/scripts/mem_probe.sh" --root-pid "$pid" | tail -1)
  # "TOTAL RSS: a MB | TOTAL PSS: b MB | PROCESSES: n"
  local rss pss n
  rss=$(sed -E 's/.*RSS: ([0-9]+).*/\1/' <<<"$line")
  pss=$(sed -E 's/.*PSS: ([0-9]+).*/\1/' <<<"$line")
  n=$(sed -E 's/.*PROCESSES: ([0-9]+).*/\1/' <<<"$line")
  printf '%s\t%s\t%s\t%s\t%s\n' "$eng" "$url" "$rss" "$pss" "$n" | tee -a "$OUT/mem.tsv"
  pkill -P "$pid" 2>/dev/null; kill "$pid" 2>/dev/null; sleep 2
  wait "$pid" 2>/dev/null
}

: > "$OUT/mem.tsv"; : > "$OUT/render.txt"
printf 'engine\turl\trss_mb\tpss_mb\tprocs\n' | tee -a "$OUT/mem.tsv"
for u in "${SITES[@]}"; do
  s=$(slug "$u")
  # render check: 60s cap, rc 124 = timeout (never finished loading)
  timeout 60 "$SERVO" -z -x -o "$OUT/servo-$s.png" "$u" >"$OUT/servo-$s.log" 2>&1
  printf "%s\trc=%s\n" "$u" "$?" >> "$OUT/render.txt"
  measure servo "$u" "$SERVO" "$u"
  measure webkit "$u" env XDG_DATA_HOME="$OUT/xdg-$s" "$MMB" --url "$u" --run-for $((SETTLE + 10))
done
echo "done -> $OUT/mem.tsv"
