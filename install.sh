#!/bin/sh
# Installs or updates mmbrowser on Linux for the current user, without root:
#   curl -fsSL https://raw.githubusercontent.com/Yukaz0/mmbrowser/master/install.sh | sh
# MMB_URL replaces the package address (for tests).
set -eu

main() {
  url="${MMB_URL:-https://github.com/Yukaz0/mmbrowser/releases/latest/download/mmbrowser-linux-x64.tar.gz}"
  [ "$(uname -s)-$(uname -m)" = Linux-x86_64 ] || die "this package is for 64-bit Intel/AMD Linux only"
  for tool in curl tar bash; do
    command -v "$tool" >/dev/null || die "please install '$tool' first"
  done

  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  echo "Downloading mmbrowser..."
  curl -fL --progress-bar "$url" | tar -xz -C "$tmp" || die "download failed: $url"
  cd "$tmp/mmbrowser"

  missing=$(ldd crates/mmbrowser/target/release/mmbrowser 2>&1 | grep 'not found' || true)
  if [ -n "$missing" ]; then
    echo "$missing" >&2
    case "$missing" in *GLIBC_*) die "this system is too old for the package (it needs glibc 2.39); build from source instead" ;; esac
    die "install the missing libraries, then run this again:
  Debian/Ubuntu: sudo apt install libwebkit2gtk-4.1-0 libsecret-1-0
  Fedora:        sudo dnf install webkit2gtk4.1 libsecret
  Arch:          sudo pacman -S webkit2gtk-4.1 libsecret"
  fi

  bash scripts/install.sh --no-build >"$tmp/log" 2>&1 || { cat "$tmp/log" >&2; die "installation failed"; }
  if command -v python3 >/dev/null; then
    echo "Downloading ad block lists..."
    bash scripts/fetch-filters.sh >"$tmp/log" 2>&1 \
      || echo "The ad block lists could not be downloaded; the browser works without them and tries again later."
  else
    echo "Ads are not blocked: the ad block lists need python3. Install it; the browser then downloads them itself."
  fi
  echo "Done. Open mmbrowser from your application menu."
}

die() { echo "mmbrowser: $*" >&2; exit 1; }

# Called last, so a download cut off halfway runs nothing.
main
