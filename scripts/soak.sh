#!/usr/bin/env bash
# soak.sh — long-run memory soak of our own release build (Phase 7.5).
# Usage: soak.sh [-d SECONDS=3600] [-i SECONDS=60] [-t TABS=6] [-s 0|1 split=1] [-o OUTDIR]
# Needs Hyprland (hyprctl) only for the split toggle; use -s 0 elsewhere.
# Writes OUTDIR/soak.csv (t_s,rss_mb,pss_mb,procs) and prints a summary table.
set -euo pipefail

DUR=3600 INT=60 TABS=6 SPLIT=1
OUT="$(mktemp -d /tmp/mmb-soak.XXXXXX)"
while getopts "d:i:t:s:o:" o; do
  case $o in
    d) DUR=$OPTARG ;; i) INT=$OPTARG ;; t) TABS=$OPTARG ;; s) SPLIT=$OPTARG ;; o) OUT=$OPTARG ;;
    *) echo "bad option" >&2; exit 2 ;;
  esac
done
HERE="$(cd "$(dirname "$0")" && pwd)"
BIN="$HERE/../crates/mmbrowser/target/release/mmbrowser"
[ -x "$BIN" ] || { echo "build first: cargo build --release" >&2; exit 1; }
mkdir -p "$OUT"
export XDG_DATA_HOME="$OUT/xdg"; rm -rf "$XDG_DATA_HOME"; mkdir -p "$XDG_DATA_HOME"

"$BIN" --tabs "$TABS" --url https://example.org --url2 https://example.com \
  --url3 https://www.iana.org >"$OUT/browser.log" 2>&1 &
PID=$!
trap 'kill $PID 2>/dev/null || true' EXIT
sleep 8
if [ "$SPLIT" = 1 ] && command -v hyprctl >/dev/null; then
  hyprctl dispatch 'hl.dsp.send_shortcut({mods="ALT", key="S", window="class:mmbrowser"})' >/dev/null || true
fi

echo "t_s,rss_mb,pss_mb,procs" >"$OUT/soak.csv"
start=$(date +%s)
while kill -0 "$PID" 2>/dev/null; do
  t=$(( $(date +%s) - start ))
  line=$("$HERE/mem_probe.sh" --root-pid "$PID" | tail -1)
  rss=$(sed -E 's/.*RSS: ([0-9]+) MB.*/\1/' <<<"$line")
  pss=$(sed -E 's/.*PSS: ([0-9]+) MB.*/\1/' <<<"$line")
  n=$(sed -E 's/.*PROCESSES: ([0-9]+).*/\1/' <<<"$line")
  echo "$t,$rss,$pss,$n" >>"$OUT/soak.csv"
  [ "$t" -ge "$DUR" ] && break
  sleep "$INT"
done

awk -F, 'NR>1 { n++; r+=$2; p+=$3; if(!rmin||$2<rmin)rmin=$2; if($2>rmax)rmax=$2;
  if(!pmin||$3<pmin)pmin=$3; if($3>pmax)pmax=$3; rl=$2; pl=$3 }
  NR==2 { r0=$2; p0=$3 }
  END { printf "samples=%d\nRSS MB first/avg/max/last = %d / %.0f / %d / %d\nPSS MB first/avg/max/last = %d / %.0f / %d / %d\n",
        n, r0, r/n, rmax, rl, p0, p/n, pmax, pl }' "$OUT/soak.csv" | tee "$OUT/summary.txt"
grep -c panicked "$OUT/browser.log" | sed 's/^/panics=/' | tee -a "$OUT/summary.txt" || true
echo "results: $OUT"
