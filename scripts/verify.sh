#!/usr/bin/env bash
set -euo pipefail

# scripts/verify.sh - Run all quality gates and acceptance verification for mmbrowser

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CRATE_DIR="$ROOT_DIR/crates/mmbrowser"

# D8: the CLI smoke checks must never read/write the user's real profile, and
# must stay writable in sandboxed CI (XDG paths have to be absolute).
SMOKE_XDG="$(mktemp -d /tmp/mmb-verify.XXXXXX)"
export XDG_DATA_HOME="$SMOKE_XDG/data"
export XDG_CONFIG_HOME="$SMOKE_XDG/config"
export XDG_CACHE_HOME="$SMOKE_XDG/cache"
mkdir -p "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
trap 'rm -rf "$SMOKE_XDG"' EXIT

echo "=== 1. Cargo Build (dev, default + labs) ==="
cargo build --manifest-path "$CRATE_DIR/Cargo.toml"
cargo build --manifest-path "$CRATE_DIR/Cargo.toml" --features labs

echo "=== 2. Cargo Build (release, default) ==="
cargo build --manifest-path "$CRATE_DIR/Cargo.toml" --release

echo "=== 3. Cargo Tests ==="
cargo test --manifest-path "$CRATE_DIR/Cargo.toml" --workspace --all-targets
cargo test --manifest-path "$CRATE_DIR/Cargo.toml" --workspace --all-targets --features labs

echo "=== 4. Cargo Formatting Check ==="
cargo fmt --manifest-path "$CRATE_DIR/Cargo.toml" --all --check

echo "=== 5. Cargo Clippy (default + all-features) ==="
cargo clippy --manifest-path "$CRATE_DIR/Cargo.toml" --workspace --all-targets -- -D warnings
cargo clippy --manifest-path "$CRATE_DIR/Cargo.toml" --workspace --all-targets --all-features -- -D warnings

echo "=== 6. Python Scripts Unittests ==="
python3 -m unittest discover -s "$ROOT_DIR/scripts" -p "*test*.py"

node "$ROOT_DIR/scripts/test_youtube_ads.js"

echo "=== 7. CLI Acceptance Smoke Checks ==="
TARGET_BIN="$CRATE_DIR/target/debug/mmbrowser"

echo "- Checking --version"
"$TARGET_BIN" --version

echo "- Checking --help (release build excludes --lab-*)"
"$TARGET_BIN" --help > /dev/null
if "$CRATE_DIR/target/release/mmbrowser" --help | grep -q -- '--lab-'; then
  echo "FAIL: release build exposes --lab-* flags" >&2
  exit 1
fi

echo "- Checking --verify"
"$TARGET_BIN" --verify

echo "- Checking --tab-list"
"$TARGET_BIN" --tab-list

echo "- Checking --run-for 1"
"$TARGET_BIN" --run-for 1 --tabs 1

echo "- Checking the web extension library was built next to the binary (10.22)"
test -f "$CRATE_DIR/target/debug/libmmb_webext.so"

echo "- Checking clean shutdown leaves no WAL data behind (10.21)"
test ! -s "$XDG_DATA_HOME/mmbrowser/state.db-wal"

echo "=== ALL VERIFICATIONS PASSED CLEANLY ==="
