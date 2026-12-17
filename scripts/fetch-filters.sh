#!/usr/bin/env bash
# fetch-filters.sh - download ad/tracker filter lists and convert them to
# WebKitGTK content-blocker JSON (task 4.2).
#
# Output: $XDG_DATA_HOME/mmbrowser/filters/easylist-rules.json
#         (default XDG_DATA_HOME: ~/.local/share)
# Override: fetch-filters.sh /path/to/out.json
#
# Lists: EasyList (ads) + EasyPrivacy (trackers) - the standard ABP pairing.
# The generated JSON is a build artifact: NOT committed to git; re-run this
# script to refresh. The app compiles it once into WebKit's binary filter
# cache on first launch (see crates/mmbrowser/src/adblock.rs).
set -euo pipefail

OUT="${1:-${XDG_DATA_HOME:-$HOME/.local/share}/mmbrowser/filters/easylist-rules.json}"
HERE="$(cd "$(dirname "$0")" && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "fetching EasyList..."
curl -fsSL --max-time 120 -o "$TMP/easylist.txt" \
  https://easylist.to/easylist/easylist.txt
echo "fetching EasyPrivacy..."
curl -fsSL --max-time 120 -o "$TMP/easyprivacy.txt" \
  https://easylist.to/easylist/easyprivacy.txt

mkdir -p "$(dirname "$OUT")"
python3 "$HERE/easylist_convert.py" -o "$OUT" \
  "$TMP/easylist.txt" "$TMP/easyprivacy.txt"
echo "wrote $OUT ($(wc -c <"$OUT") bytes)"
