#!/usr/bin/env bash
# Packs a prebuilt Linux browser: dist/mmbrowser-linux-x64.tar.gz
# The user unpacks it and runs: scripts/install.sh --no-build
set -euo pipefail
cd "$(dirname "$0")/.."
# Keep the builder's home folder out of the published binary.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build"
# Own target folder: changed flags would otherwise rebuild the everyday one each time.
target=crates/mmbrowser/target/package
cargo build --release --locked --manifest-path crates/mmbrowser/Cargo.toml --target-dir "$target"
stage=$target/mmbrowser
rm -rf "$stage"
install -Dm755 -t "$stage/crates/mmbrowser/target/release" "$target/release/mmbrowser" "$target/release/libmmb_webext.so"
install -Dm755 -t "$stage/scripts" scripts/{install,uninstall,fetch-filters}.sh scripts/easylist_convert.py
install -Dm644 -t "$stage/packaging" packaging/mmbrowser.svg packaging/*.in
install -Dm644 -t "$stage" README.md
mkdir -p dist
tar -C "$target" --owner=0 --group=0 -czf dist/mmbrowser-linux-x64.tar.gz mmbrowser
ls -l dist/mmbrowser-linux-x64.tar.gz
