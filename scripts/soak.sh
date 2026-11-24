#!/usr/bin/env bash
# soak.sh — long-run memory soak of our own release build (Phase 7.5, extended 7.7).
# Usage: soak.sh [-d SECONDS=3600] [-i SECONDS=60] [-t TABS=6] [-s 0|1 split=1] [-o OUTDIR]
# Needs Hyprland (hyprctl) only for the split toggle; use -s 0 elsewhere.
# MMB_BIN=/path/to/binary measures another build (before/after comparison).
# SOAK_URL1/2/3 override the seeded pages (e.g. all three the same site for a
# like-for-like memory comparison between two builds).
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
BIN="${MMB_BIN:-$HERE/../crates/mmbrowser/target/release/mmbrowser}"
[ -x "$BIN" ] || { echo "build first: cargo build --release" >&2; exit 1; }
mkdir -p "$OUT"
# XDG paths must be absolute: dirs::data_dir() ignores a relative XDG_DATA_HOME
# and the app would silently open the real profile instead of the isolated one.
OUT="$(cd "$OUT" && pwd)"
# Full XDG isolation: a warm shared WebKit cache would hide network/load cost.
export XDG_DATA_HOME="$OUT/xdg" XDG_CONFIG_HOME="$OUT/cfg" XDG_CACHE_HOME="$OUT/cache"
rm -rf "$XDG_DATA_HOME" "$XDG_CACHE_HOME"; mkdir -p "$XDG_DATA_HOME" "$XDG_CACHE_HOME"

"$BIN" --tabs "$TABS" --url "${SOAK_URL1:-https://example.org}" \
  --url2 "${SOAK_URL2:-https://example.com}" \
  --url3 "${SOAK_URL3:-https://www.iana.org}" >"$OUT/browser.log" 2>&1 &
PID=$!
trap 'kill $PID 2>/dev/null || true' EXIT
sleep 8
if [ "$SPLIT" = 1 ] && command -v hyprctl >/dev/null; then
  hyprctl dispatch 'hl.dsp.send_shortcut({mods="ALT", key="S", window="class:mmbrowser"})' >/dev/null || true
fi

echo "t_s,rss_mb,pss_mb,procs,tabs" >"$OUT/soak.csv"
DB="$XDG_DATA_HOME/mmbrowser/state.db"
tabs0="?"
for _ in $(seq 1 50); do
  [ -f "$DB" ] || { sleep 0.2; continue; }
  tabs0=$(sqlite3 "$DB" "SELECT COUNT(*) FROM tabs" 2>/dev/null || echo "?")
  [ -n "$tabs0" ] && break
done
tabs_last="$tabs0"
start=$(date +%s)
while kill -0 "$PID" 2>/dev/null; do
  t=$(( $(date +%s) - start ))
  line=$("$HERE/mem_probe.sh" --root-pid "$PID" | tail -1)
  rss=$(sed -E 's/.*RSS: ([0-9]+) MB.*/\1/' <<<"$line")
  pss=$(sed -E 's/.*PSS: ([0-9]+) MB.*/\1/' <<<"$line")
  n=$(sed -E 's/.*PROCESSES: ([0-9]+).*/\1/' <<<"$line")
  tabs_last=$(sqlite3 "$DB" "SELECT COUNT(*) FROM tabs" 2>/dev/null || echo "?")
  echo "$t,$rss,$pss,$n,$tabs_last" >>"$OUT/soak.csv"
  [ "$t" -ge "$DUR" ] && break
  sleep "$INT"
done

awk -F, 'NR>1 { n++; r+=$2; p+=$3; if(!rmin||$2<rmin)rmin=$2; if($2>rmax)rmax=$2;
  if(!pmin||$3<pmin)pmin=$3; if($3>pmax)pmax=$3; rl=$2; pl=$3 }
  NR==2 { r0=$2; p0=$3 }
  END { printf "samples=%d\nRSS MB first/avg/max/last = %d / %.0f / %d / %d\nPSS MB first/avg/max/last = %d / %.0f / %d / %d\n",
        n, r0, r/n, rmax, rl, p0, p/n, pmax, pl }' "$OUT/soak.csv" >"$OUT/summary.txt"
cat "$OUT/summary.txt"
echo "tabs first/last = $tabs0 / $tabs_last" | tee -a "$OUT/summary.txt"
if [ "$tabs0" != "?" ] && [ "$tabs_last" != "$tabs0" ]; then
  echo "WARNING: tab count changed ($tabs0 -> $tabs_last): run polluted by user interaction" |
    tee -a "$OUT/summary.txt"
fi
echo "suspends=$(grep -c '\[suspend\] tab' "$OUT/browser.log" || true) resumes=$(grep -c '\[resume\] tab' "$OUT/browser.log" || true) panics=$(grep -c panicked "$OUT/browser.log" || true)" | tee -a "$OUT/summary.txt"
awk '/\[perf\] tab .* resume load/ {print $(NF-1)}' "$OUT/browser.log" |
  awk 'NR==1{min=$1} {n++; s+=$1; if($1<min)min=$1; if($1>max)max=$1}
       END {if(n) printf "resume_load_ms min/avg/max = %d / %.0f / %d (n=%d)\n", min,s/n,max,n;
            else print "resume_load_ms = no samples"}' | tee -a "$OUT/summary.txt"
awk '/\[perf\] tab .* open load/ {print $(NF-1)}' "$OUT/browser.log" |
  awk 'NR==1{min=$1} {n++; s+=$1; if($1<min)min=$1; if($1>max)max=$1}
       END {if(n) printf "open_load_ms min/avg/max = %d / %.0f / %d (n=%d)\n", min,s/n,max,n;
            else print "open_load_ms = no samples"}' | tee -a "$OUT/summary.txt"
echo "results: $OUT"
