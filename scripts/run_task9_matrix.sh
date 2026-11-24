#!/usr/bin/env bash
# run_task9_matrix.sh - Execute the complete GTK/WebKit behavior matrix
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"

EVIDENCE_FILE="$REPO_ROOT/.omo/evidence/full-repo-readiness-audit/task-9-full-repo-readiness-audit.txt"
mkdir -p "$(dirname "$EVIDENCE_FILE")"

TMP_DIR="$(mktemp -d /tmp/mmb-task9-XXXXXX)"
cleanup() {
  if [ -n "${SERVER_PID:-}" ]; then
    kill -9 "$SERVER_PID" 2>/dev/null || true
  fi
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT

FAILURES=0

echo "=== TASK 9 COMPLETE GTK/WEBKIT BEHAVIOR MATRIX ===" > "$EVIDENCE_FILE"
echo "Timestamp: $(date --iso-8601=seconds)" >> "$EVIDENCE_FILE"
echo "System: $(uname -a)" >> "$EVIDENCE_FILE"
echo "Display: ${DISPLAY:-none} / ${WAYLAND_DISPLAY:-none}" >> "$EVIDENCE_FILE"
echo "" >> "$EVIDENCE_FILE"

# Pre-build release binaries so tests run instantly and PID tracking is exact
cargo build --release --manifest-path crates/mmbrowser/Cargo.toml --bin mmbrowser --bin spike
BIN="$REPO_ROOT/crates/mmbrowser/target/release/mmbrowser"
SPIKE_BIN="$REPO_ROOT/crates/mmbrowser/target/release/spike"

# 1. Start local fixture server on dynamic port
python3 scripts/fixture_server.py 0 > "$TMP_DIR/server.log" 2>&1 &
SERVER_PID=$!
sleep 1
PORT=$(awk -F'=' '/READY port=/ {print $2}' "$TMP_DIR/server.log" | tr -d '\r')
if [ -z "$PORT" ]; then
  echo "Failed to start fixture server" | tee -a "$EVIDENCE_FILE"
  cat "$TMP_DIR/server.log" | tee -a "$EVIDENCE_FILE"
  exit 1
fi
echo "Fixture server running on port $PORT (PID $SERVER_PID)" | tee -a "$EVIDENCE_FILE"
echo "" >> "$EVIDENCE_FILE"

run_test() {
  local name="$1"
  local env_vars="$2"
  shift 2
  local cmd=("$@")
  
  local test_xdg="$TMP_DIR/$name"
  mkdir -p "$test_xdg/data" "$test_xdg/config" "$test_xdg/downloads"
  
  echo "---------------------------------------------------------" | tee -a "$EVIDENCE_FILE"
  echo "RUNNING: $name" | tee -a "$EVIDENCE_FILE"
  echo "COMMAND: env $env_vars XDG_DATA_HOME=$test_xdg/data XDG_CONFIG_HOME=$test_xdg/config MM_DOWNLOAD_DIR=$test_xdg/downloads ${cmd[*]}" >> "$EVIDENCE_FILE"
  
  local log="$TMP_DIR/$name.log"
  local exit_code=0
  (
    export XDG_DATA_HOME="$test_xdg/data"
    export XDG_CONFIG_HOME="$test_xdg/config"
    export MM_DOWNLOAD_DIR="$test_xdg/downloads"
    if [ -n "$env_vars" ]; then
      eval "export $env_vars"
    fi
    "${cmd[@]}"
  ) > "$log" 2>&1 || exit_code=$?
  
  cat "$log" >> "$EVIDENCE_FILE"
  echo "EXIT_CODE: $exit_code" | tee -a "$EVIDENCE_FILE"
  
  # Classify on the lab's own verdict line, not on any stderr containing "FAIL":
  # driver/GPU warnings such as VK_ERROR_INITIALIZATION_FAILED contain that
  # substring and used to fail the spike probe (which has no verdict and exits 0).
  local verdict
  verdict=$(grep -oE 'SUMMARY: (PASS|FAIL)' "$log" | tail -1 || true)
  if [ "$verdict" = "SUMMARY: PASS" ]; then
    echo "STATUS: PASS" | tee -a "$EVIDENCE_FILE"
  elif [ "$verdict" = "SUMMARY: FAIL" ] || [ "$exit_code" -ne 0 ]; then
    echo "STATUS: FAILED" | tee -a "$EVIDENCE_FILE"
    FAILURES=$((FAILURES + 1))
  else
    echo "STATUS: PASS (exit 0, no verdict line)" | tee -a "$EVIDENCE_FILE"
  fi
  echo "" >> "$EVIDENCE_FILE"
}

# Happy 1: Keyboard shortcuts
run_test "lab-keys" "" "$BIN" --tabs 1 --url "http://127.0.0.1:$PORT/" --lab-keys

# Happy 2: URL bar commit
run_test "lab-urlbar" "" "$BIN" --tabs 1 --url "http://127.0.0.1:$PORT/" --lab-urlbar

# Happy 3: Tab resume and scroll restoration
run_test "lab-resume" "" "$BIN" --tabs 2 --url "http://127.0.0.1:$PORT/long.html" --url2 about:blank --suspend-after 3 --lab-resume

# Happy 4: Tab zoom persistence
run_test "lab-zoom" "" "$BIN" --tabs 1 --url "http://127.0.0.1:$PORT/" --lab-zoom

# Happy 5: 10-tab admission and max_live capping
run_test "lab-10tab" "" "$BIN" --tabs 10 --max-live 5 --url "http://127.0.0.1:$PORT/long.html" --url2 "http://127.0.0.1:$PORT/long2.html" --lab-10tab

# Happy 6: Tab close middle and reindex
run_test "lab-close-middle" "" "$BIN" --tabs 3 --url "http://127.0.0.1:$PORT/" --lab-close-middle

# Happy 7: Adblock block test
run_test "lab-adblock-block" "" "$BIN" --tabs 3 --url "http://127.0.0.1:$PORT/t1.html" --url2 "http://127.0.0.1:$PORT/t2.html" --url3 "http://127.0.0.1:$PORT/t3.html" --lab-adblock

# Happy 8: Adblock control test (unfiltered asset)
run_test "lab-adblock-control" "MM_LAB_BLOCK=none" "$BIN" --tabs 3 --url "http://127.0.0.1:$PORT/t1.html" --url2 "http://127.0.0.1:$PORT/t2.html" --url3 "http://127.0.0.1:$PORT/t3.html" --lab-adblock

# Happy 9: Close during an in-flight suspend (Phase 7.6)
run_test "lab-close-suspend" "" "$BIN" --tabs 2 --url "http://127.0.0.1:$PORT/busy.html" --url2 about:home --suspend-after 1 --lab-close-suspend

# Happy 10: 200 randomized lifecycle operations over a 30-tab strip (Phase 7.6)
run_test "lab-stress" "" "$BIN" --tabs 30 --suspend-after 1 --url "http://127.0.0.1:$PORT/" --lab-stress

# Happy 11: Spike binary regression
run_test "spike-binary" "" "$SPIKE_BIN" --tabs 3 --url "http://127.0.0.1:$PORT/long.html"

# Failure 1: Malformed TOML config fallback
echo "---------------------------------------------------------" | tee -a "$EVIDENCE_FILE"
echo "RUNNING: failure-malformed-toml" | tee -a "$EVIDENCE_FILE"
FAIL_XDG="$TMP_DIR/fail_toml"
mkdir -p "$FAIL_XDG/config/mmbrowser" "$FAIL_XDG/data/mmbrowser"
cat > "$FAIL_XDG/config/mmbrowser/config.toml" << 'TOML'
[invalid_syntax
max_live_tabs = "not a number"
unknown_garbage = 12345
TOML
fail_log="$TMP_DIR/fail_toml.log"
(
  export XDG_CONFIG_HOME="$FAIL_XDG/config"
  export XDG_DATA_HOME="$FAIL_XDG/data"
  "$BIN" --run-for 2
) > "$fail_log" 2>&1 || true
cat "$fail_log" >> "$EVIDENCE_FILE"
if grep -q "\[config\]" "$fail_log" && grep -q "started:" "$fail_log"; then
  echo "STATUS: PASS (gracefully warned and loaded defaults without crashing)" | tee -a "$EVIDENCE_FILE"
else
  echo "STATUS: FAILED" | tee -a "$EVIDENCE_FILE"
  FAILURES=$((FAILURES + 1))
fi
echo "" >> "$EVIDENCE_FILE"

# Failure 2: Missing snapshot file before restore
echo "---------------------------------------------------------" | tee -a "$EVIDENCE_FILE"
echo "RUNNING: failure-missing-snapshot-file" | tee -a "$EVIDENCE_FILE"
FAIL_SNAP_XDG="$TMP_DIR/fail_snap"
mkdir -p "$FAIL_SNAP_XDG/config" "$FAIL_SNAP_XDG/data"
(
  export XDG_CONFIG_HOME="$FAIL_SNAP_XDG/config"
  export XDG_DATA_HOME="$FAIL_SNAP_XDG/data"
  "$BIN" --tabs 1 --url "http://127.0.0.1:$PORT/" --run-for 2
) > /dev/null 2>&1 || true

rm -f "$FAIL_SNAP_XDG/data/mmbrowser/snapshots/"*.png 2>/dev/null || true

snap_log="$TMP_DIR/fail_snap.log"
(
  export XDG_CONFIG_HOME="$FAIL_SNAP_XDG/config"
  export XDG_DATA_HOME="$FAIL_SNAP_XDG/data"
  "$BIN" --run-for 2
) > "$snap_log" 2>&1 || true
cat "$snap_log" >> "$EVIDENCE_FILE"
if grep -q "restored 1 tabs" "$snap_log"; then
  echo "STATUS: PASS (handled missing snapshot file safely)" | tee -a "$EVIDENCE_FILE"
else
  echo "STATUS: FAILED" | tee -a "$EVIDENCE_FILE"
  FAILURES=$((FAILURES + 1))
fi
echo "" >> "$EVIDENCE_FILE"

# Failure 3: SIGKILL recovery preserves DB state
echo "---------------------------------------------------------" | tee -a "$EVIDENCE_FILE"
echo "RUNNING: failure-sigkill-recovery" | tee -a "$EVIDENCE_FILE"
KILL_XDG="$TMP_DIR/kill_xdg"
mkdir -p "$KILL_XDG/data" "$KILL_XDG/config"
(
  export XDG_DATA_HOME="$KILL_XDG/data"
  export XDG_CONFIG_HOME="$KILL_XDG/config"
  "$BIN" --tabs 3 --url "http://127.0.0.1:$PORT/long.html" --url2 "http://127.0.0.1:$PORT/long2.html" --run-for 60
) > "$TMP_DIR/kill.log" 2>&1 &
KILL_APP=$!
sleep 5
kill -9 "$KILL_APP" 2>/dev/null || true
wait "$KILL_APP" 2>/dev/null || true
echo "SIGKILL delivered to PID $KILL_APP" | tee -a "$EVIDENCE_FILE"

restored_tabs=$(sqlite3 "$KILL_XDG/data/mmbrowser/state.db" "SELECT count(*) FROM tabs;")
echo "Tabs in database after SIGKILL: $restored_tabs" | tee -a "$EVIDENCE_FILE"

relaunch_log="$TMP_DIR/relaunch.log"
(
  export XDG_DATA_HOME="$KILL_XDG/data"
  export XDG_CONFIG_HOME="$KILL_XDG/config"
  "$BIN" --tab-list
) > "$relaunch_log" 2>&1 || true
cat "$relaunch_log" >> "$EVIDENCE_FILE"
relaunch_count=$(grep -c '^{"id":' "$relaunch_log" || true)
echo "Restored tab entries on relaunch: $relaunch_count" | tee -a "$EVIDENCE_FILE"
if [ "$relaunch_count" -ge 3 ]; then
  echo "STATUS: PASS (all tabs recovered after SIGKILL)" | tee -a "$EVIDENCE_FILE"
else
  echo "STATUS: FAILED" | tee -a "$EVIDENCE_FILE"
  FAILURES=$((FAILURES + 1))
fi
echo "" >> "$EVIDENCE_FILE"

if [ "$FAILURES" -eq 0 ]; then
  echo "=== ALL TASK 9 SCENARIOS EXECUTED AND PASSED CLEANLY (14/14) ===" | tee -a "$EVIDENCE_FILE"
  exit 0
else
  echo "=== TASK 9 SCENARIOS COMPLETED WITH $FAILURES FAILURES ===" | tee -a "$EVIDENCE_FILE"
  exit 1
fi
