#!/usr/bin/env bash
# uninstall.sh - remove the mmbrowser binary, icon, and desktop entry.
#
# Usage:
#   scripts/uninstall.sh                 # remove launcher + binary
#   scripts/uninstall.sh --purge         # also delete browser state and config
#   scripts/uninstall.sh --prefix /usr/local
#
# State removed only with --purge:
#   $XDG_DATA_HOME/mmbrowser  (or ~/.local/share/mmbrowser): state.db, snapshots, filters
#   $XDG_CONFIG_HOME/mmbrowser (or ~/.config/mmbrowser): config.toml
set -euo pipefail

PREFIX="${PREFIX:-$HOME/.local}"
PURGE=0

usage() {
  sed -n '2,11p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --prefix)
      [ "$#" -ge 2 ] || { echo "uninstall: --prefix needs a value" >&2; exit 2; }
      PREFIX="$2"; shift 2 ;;
    --prefix=*)
      PREFIX="${1#*=}"; shift ;;
    --purge)
      PURGE=1; shift ;;
    -h|--help)
      usage; exit 0 ;;
    *)
      echo "uninstall: unknown option '$1'" >&2; usage >&2; exit 2 ;;
  esac
done

BIN="$PREFIX/bin/mmbrowser"
LAUNCHER="$PREFIX/lib/mmbrowser/mmbrowser-launch"
ICON="$PREFIX/share/icons/hicolor/scalable/apps/mmbrowser.svg"
DESKTOP="$PREFIX/share/applications/mmbrowser.desktop"

WEBEXT="$PREFIX/lib/mmbrowser/webext/libmmb_webext.so"

for f in "$BIN" "$ICON" "$DESKTOP" "$WEBEXT" "$LAUNCHER" \
  "$PREFIX"/lib/mmbrowser/{fetch-filters.sh,easylist_convert.py}; do
  if [ -e "$f" ]; then
    rm -f "$f"
    echo "removed $f"
  fi
done
rmdir "$PREFIX/lib/mmbrowser/webext" "$PREFIX/lib/mmbrowser" 2>/dev/null || true

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1 && [ -d "$PREFIX/share/icons/hicolor" ]; then
  gtk-update-icon-cache -f -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
fi

if [ "$PURGE" -eq 1 ]; then
  DATA="${XDG_DATA_HOME:-$HOME/.local/share}/mmbrowser"
  CONF="${XDG_CONFIG_HOME:-$HOME/.config}/mmbrowser"
  for d in "$DATA" "$CONF"; do
    if [ -d "$d" ]; then
      rm -rf "$d"
      echo "purged $d"
    fi
  done
else
  echo "state kept. Re-run with --purge to delete tabs, snapshots, filters, and config."
fi
