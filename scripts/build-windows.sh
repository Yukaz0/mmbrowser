#!/usr/bin/env bash
# Builds the Windows browser on Linux and packs it: dist/mmbrowser-windows-x64.zip
# Needs: rustup target x86_64-pc-windows-gnu, zig, cargo-zigbuild, zip. No Microsoft SDK.
set -euo pipefail
cd "$(dirname "$0")/../crates/mmbrowser-win"
for tool in zig cargo-zigbuild zip; do
  command -v "$tool" >/dev/null || { echo "missing: $tool" >&2; exit 1; }
done
target=x86_64-pc-windows-gnu
mkdir -p target
export MMB_WIN_RES="$PWD/target/app.res"
(cd assets && zig rc /:auto-includes none app.rc "$MMB_WIN_RES")
# Keep the builder's home folder out of the published binary.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build"
cargo zigbuild --release --locked --target "$target"
out=../../dist
stage=target/mmbrowser
rm -rf "$stage" && mkdir -p "$stage" "$out"
cp "target/$target/release/mmbrowser.exe" "$stage/"
# The GNU target links WebView2Loader as a DLL, which must sit beside the exe.
loader=$(find "target/$target/release/build" -path '*/x64/WebView2Loader.dll' -print -quit)
cp "$loader" "$stage/"
rm -f "$out/mmbrowser-windows-x64.zip"
(cd target && zip -qr "$OLDPWD/$out/mmbrowser-windows-x64.zip" mmbrowser)
ls -l "$out/mmbrowser-windows-x64.zip" "$stage"
