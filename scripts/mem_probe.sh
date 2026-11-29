#!/usr/bin/env bash
# mem_probe.sh — total RSS and PSS (KB) of a browser's UI + web processes.
# Usage:
#   mem_probe.sh --root-pid <pid>
#   mem_probe.sh [pattern]   (default: mmbrowser|mmb-web|WebKitWebProces|WebKitNetworkPr)
set -euo pipefail

ROOT_PID=""
PAT="mmbrowser|mmb-web|WebKitWebProces|WebKitNetworkPr"

if [ "${1:-}" = "--root-pid" ]; then
  ROOT_PID="${2:-}"
  if [ -z "$ROOT_PID" ]; then
    echo "Error: --root-pid requires a PID argument" >&2
    exit 1
  fi
elif [ -n "${1:-}" ]; then
  PAT="$1"
fi

get_tree_pids() {
  local parent="$1"
  echo "$parent"
  local children
  children=$(pgrep -P "$parent" 2>/dev/null || true)
  for child in $children; do
    get_tree_pids "$child"
  done
}

read_proc_mem() {
  local p="$1"
  local rss_kb=0
  local pss_kb=0
  local comm=""
  if [ ! -d "/proc/$p" ]; then
    return 1
  fi
  comm=$(cat "/proc/$p/comm" 2>/dev/null || echo "unknown")
  if [ -r "/proc/$p/smaps_rollup" ]; then
    rss_kb=$(awk '/^Rss:/ {print $2}' "/proc/$p/smaps_rollup" 2>/dev/null || echo 0)
    pss_kb=$(awk '/^Pss:/ {print $2}' "/proc/$p/smaps_rollup" 2>/dev/null || echo 0)
  else
    rss_kb=$(awk '{print $24 * 4}' "/proc/$p/stat" 2>/dev/null || echo 0)
    pss_kb="$rss_kb"
  fi
  rss_kb=${rss_kb:-0}
  pss_kb=${pss_kb:-0}
  printf '%8d KB RSS  %8d KB PSS  %-24s pid=%s\n' "$rss_kb" "$pss_kb" "$comm" "$p"
  echo "__DATA__ $rss_kb $pss_kb"
}

total_rss=0
total_pss=0
count=0

if [ -n "$ROOT_PID" ]; then
  pids=$(get_tree_pids "$ROOT_PID")
  for pid in $pids; do
    if [ -d "/proc/$pid" ]; then
      out=$(read_proc_mem "$pid") || continue
      while IFS= read -r line; do
        if [[ "$line" =~ ^__DATA__[[:space:]]+([0-9]+)[[:space:]]+([0-9]+) ]]; then
          r="${BASH_REMATCH[1]}"
          p="${BASH_REMATCH[2]}"
          total_rss=$((total_rss + r))
          total_pss=$((total_pss + p))
          count=$((count + 1))
        else
          echo "$line"
        fi
      done <<< "$out"
    fi
  done
else
  while read -r rss comm pid; do
    pss=0
    if [ -r "/proc/$pid/smaps_rollup" ]; then
      pss=$(awk '/^Pss:/ {print $2}' "/proc/$pid/smaps_rollup" 2>/dev/null || echo "$rss")
    else
      pss="$rss"
    fi
    printf '%8d KB RSS  %8d KB PSS  %-24s pid=%s\n' "$rss" "$pss" "$comm" "$pid"
    total_rss=$((total_rss + rss))
    total_pss=$((total_pss + pss))
    count=$((count + 1))
  done < <(ps -eo rss=,comm=,pid= | grep -E "$PAT" | grep -v grep || true)
fi

echo "---------------------------------------------------------"
printf 'TOTAL RSS: %d MB | TOTAL PSS: %d MB | PROCESSES: %d\n' "$((total_rss / 1024))" "$((total_pss / 1024))" "$count"
