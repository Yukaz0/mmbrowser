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
# script to refresh. An installed browser runs it every 4 days
# (adblock/refresh.rs) and compiles a new JSON at its next start.
set -euo pipefail

OUT="${1:-${XDG_DATA_HOME:-$HOME/.local/share}/mmbrowser/filters/easylist-rules.json}"
HERE="$(cd "$(dirname "$0")" && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "fetching EasyList..."
curl -fsSL --proto '=https' --max-time 120 -o "$TMP/easylist.txt" \
  https://easylist.to/easylist/easylist.txt
echo "fetching EasyPrivacy..."
curl -fsSL --proto '=https' --max-time 120 -o "$TMP/easyprivacy.txt" \
  https://easylist.to/easylist/easyprivacy.txt

# A sign-in page of a public network also answers, but not with a list.
for list in "$TMP"/*.txt; do
  case "$(head -c 1 "$list")" in
    '['|'!') ;;
    *) echo "fetch-filters: $(basename "$list") is not a filter list" >&2; exit 1 ;;
  esac
done

mkdir -p "$(dirname "$OUT")"
# Renamed when complete, so a stop halfway keeps the old rules.
python3 -B "$HERE/easylist_convert.py" -o "$OUT.new" \
  "$TMP/easylist.txt" "$TMP/easyprivacy.txt"
mv -f "$OUT.new" "$OUT"
echo "wrote $OUT ($(wc -c <"$OUT") bytes)"
