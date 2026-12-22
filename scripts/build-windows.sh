#!/usr/bin/env bash
# Builds the Windows browser on Linux and packs it: dist/mmbrowser-setup.exe (for people)
# and dist/mmbrowser-windows-x64.zip (for install.ps1 and the automatic update)
# Needs: rustup target x86_64-pc-windows-gnu, zig, cargo-zigbuild, zip, makensis (NSIS 3). No Microsoft SDK.
set -euo pipefail
cd "$(dirname "$0")/../crates/mmbrowser-win"
for tool in zig cargo-zigbuild zip makensis; do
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
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
makensis -V2 -WX -DVERSION="$version" -DSTAGE="$PWD/$stage" -DASSETS="$PWD/assets" \
  -DOUT="$(realpath "$out")/mmbrowser-setup.exe" ../../packaging/windows-setup.nsi
ls -l "$out/mmbrowser-windows-x64.zip" "$out/mmbrowser-setup.exe" "$stage"
