#!/usr/bin/env bash
# install.sh - install mmbrowser for the current user (no root needed) with a
# desktop launcher entry. Default prefix: ~/.local
#
# Usage:
#   scripts/install.sh                      # build release, install to ~/.local
#   scripts/install.sh --prefix /usr/local  # system-wide (needs write access)
#   scripts/install.sh --no-build           # reuse existing target/release binary
#   scripts/install.sh --with-filters       # also download EasyList/EasyPrivacy
#
# What it writes:
#   <prefix>/bin/mmbrowser
#   <prefix>/lib/mmbrowser/webext/libmmb_webext.so
#   <prefix>/lib/mmbrowser/mmbrowser-launch
#   <prefix>/lib/mmbrowser/{fetch-filters.sh,easylist_convert.py}
#   <prefix>/share/icons/hicolor/scalable/apps/mmbrowser.svg
#   <prefix>/share/applications/mmbrowser.desktop
#
# It never touches browser state. Remove state with scripts/uninstall.sh --purge.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CRATE_DIR="$ROOT_DIR/crates/mmbrowser"
PREFIX="${PREFIX:-$HOME/.local}"
DO_BUILD=1
WITH_FILTERS=0

usage() {
  sed -n '2,17p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --prefix)
      [ "$#" -ge 2 ] || { echo "install: --prefix needs a value" >&2; exit 2; }
      PREFIX="$2"; shift 2 ;;
    --prefix=*)
      PREFIX="${1#*=}"; shift ;;
    --no-build)
      DO_BUILD=0; shift ;;
    --with-filters)
      WITH_FILTERS=1; shift ;;
    -h|--help)
      usage; exit 0 ;;
    *)
      echo "install: unknown option '$1'" >&2; usage >&2; exit 2 ;;
  esac
done

[ -n "${HOME:-}" ] || { echo "install: HOME is not set" >&2; exit 1; }

BIN_SRC="$CRATE_DIR/target/release/mmbrowser"
if [ "$DO_BUILD" -eq 1 ]; then
  echo "[1/5] building release binary"
  cargo build --manifest-path "$CRATE_DIR/Cargo.toml" --release
fi
[ -x "$BIN_SRC" ] || { echo "install: missing $BIN_SRC (run without --no-build)" >&2; exit 1; }

BIN_DIR="$PREFIX/bin"
LAUNCHER="$PREFIX/lib/mmbrowser/mmbrowser-launch"
ICON_DIR="$PREFIX/share/icons/hicolor/scalable/apps"
APPS_DIR="$PREFIX/share/applications"

if [ ! -d "$PREFIX" ]; then
  if ! mkdir -p "$PREFIX" 2>/dev/null; then
    echo "install: cannot create $PREFIX (use a writable prefix or sudo for system install)" >&2
    exit 1
  fi
fi
[ -w "$PREFIX" ] || { echo "install: $PREFIX is not writable (try sudo for a system prefix)" >&2; exit 1; }

echo "[2/5] installing binary -> $BIN_DIR/mmbrowser"
install -Dm755 "$BIN_SRC" "$BIN_DIR/mmbrowser"
# 10.22: the web extension that names web processes mmb-web. The browser looks for it in
# <exe dir>/../lib/mmbrowser/webext; without it everything works, processes keep WebKit's name.
WEBEXT_SRC="$CRATE_DIR/target/release/libmmb_webext.so"
if [ -f "$WEBEXT_SRC" ]; then
  install -Dm755 "$WEBEXT_SRC" "$PREFIX/lib/mmbrowser/webext/libmmb_webext.so"
else
  echo "install: $WEBEXT_SRC missing; web processes keep WebKit's name" >&2
fi
mkdir -p "$PREFIX/lib/mmbrowser"
sed "s|@EXEC@|$BIN_DIR/mmbrowser|g" \
  "$ROOT_DIR/packaging/mmbrowser-launch.sh.in" > "$LAUNCHER"
chmod 755 "$LAUNCHER"
# The browser renews its ad block lists with these.
install -m755 "$ROOT_DIR"/scripts/{fetch-filters.sh,easylist_convert.py} "$PREFIX/lib/mmbrowser/"

echo "[3/5] installing icon -> $ICON_DIR/mmbrowser.svg"
install -Dm644 "$ROOT_DIR/packaging/mmbrowser.svg" "$ICON_DIR/mmbrowser.svg"

echo "[4/5] installing desktop entry -> $APPS_DIR/mmbrowser.desktop"
mkdir -p "$APPS_DIR"
sed -e "s|@EXEC@|$BIN_DIR/mmbrowser|g" \
  -e "s|@LAUNCHER@|$LAUNCHER|g" \
  "$ROOT_DIR/packaging/mmbrowser.desktop.in" > "$APPS_DIR/mmbrowser.desktop"
chmod 644 "$APPS_DIR/mmbrowser.desktop"

if command -v desktop-file-validate >/dev/null 2>&1; then
  desktop-file-validate "$APPS_DIR/mmbrowser.desktop"
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1 && [ -d "$PREFIX/share/icons/hicolor" ]; then
  gtk-update-icon-cache -f -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "[5/5] smoke check"
"$BIN_DIR/mmbrowser" --version
"$BIN_DIR/mmbrowser" --verify

case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) echo "note: add $BIN_DIR to PATH to run 'mmbrowser' from a terminal" ;;
esac

if [ "$WITH_FILTERS" -eq 1 ]; then
  echo "downloading adblock filter lists"
  bash "$ROOT_DIR/scripts/fetch-filters.sh"
else
  echo "note: the browser downloads the ad block lists itself (needs python3 and curl) and uses"
  echo "      them from its next start. --with-filters downloads them now; adblock = false in"
  echo "      config.toml turns this off."
fi

echo "installed: $BIN_DIR/mmbrowser"
echo "launcher:  $APPS_DIR/mmbrowser.desktop (search 'mmbrowser' in your app menu)"
