#!/usr/bin/env bash
# mem_probe.sh — total RSS (KB) of a browser's UI + web processes.
# Usage: mem_probe.sh [pattern]   (default: mmbrowser|WebKitWebProces)
# Output: per-process lines + TOTAL_MB. Paste raw output in commits; never
# quote a number this script did not print.
set -euo pipefail
PAT="${1:-mmbrowser|WebKitWebProces|WebKitNetworkPr}"
total=0
while read -r rss comm pid; do
  printf '%8d KB  %-24s pid=%s\n' "$rss" "$comm" "$pid"
  total=$((total + rss))
done < <(ps -eo rss=,comm=,pid= | grep -E "$PAT" | grep -v grep)
echo "----------------------------------"
echo "TOTAL: $((total / 1024)) MB"
