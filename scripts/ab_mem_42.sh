#!/usr/bin/env bash
# ab_mem_42.sh - A/B mem probe for task 4.2 (adblock on vs off).
# Method: per-run XDG_CONFIG_HOME/XDG_DATA_HOME override (config is read
# from $XDG_CONFIG_HOME/mmbrowser/config.toml — NOT any MM_CONFIG var),
# filter state proven afterwards from the app's [adblock] stderr lines.
# Usage: bash scripts/ab_mem_42.sh   (from repo root; lab server on :8099)
set -euo pipefail
cd "$(dirname "$0")/.."   # repo root
RUST_DIR=crates/mmbrowser

PORT="${PORT:-8099}"
DISPLAY_VAL="${DISPLAY:-:0}"

probe_run() { # $1=root dir  $2=adblock bool  $3=extra env  $4=label
  local root="$1" ab="$2" extra="$3" label="$4"
  rm -rf "$root"; mkdir -p "$root/mmbrowser"
  cat > "$root/mmbrowser/config.toml" <<EOF
max_live_tabs = 6
suspend_after_secs = 90
adblock = $ab
EOF
  (
    cd "$RUST_DIR"
    env $extra XDG_DATA_HOME="$root" XDG_CONFIG_HOME="$root" DISPLAY="$DISPLAY_VAL" \
      timeout 40 cargo run -q --bin mmbrowser -- \
      --tabs 3 --url "http://127.0.0.1:${PORT}/t1.html" \
      --url2 "http://127.0.0.1:${PORT}/t2.html" --run-for 30
  ) > "$root/app.stderr" 2>&1 &
  local app=$!
  sleep 18   # tabs up, pages loaded, filters compiled/loaded
  echo "== $label =="
  bash scripts/mem_probe.sh | tail -1
  wait "$app" || true
  # Proof of filter state for this run (stderr diagnostics only):
  if grep -q '^\[adblock\]' "$root/app.stderr"; then
    grep '^\[adblock\]' "$root/app.stderr" | head -3 | sed 's/^/    /'
  else
    echo "    (no [adblock] lines => filters OFF)"
  fi
}

echo "== A: adblock OFF =="
probe_run /tmp/mmb42-memA false "" "A adblock=false"
echo "== B: adblock ON (easylist ~50k rules) =="
probe_run /tmp/mmb42-memB true "MM_RULES=/tmp/mmb42/rules.json" "B adblock=true"
