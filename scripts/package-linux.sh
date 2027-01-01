#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
# Slower to build and a sixth smaller; only packages need that.
export CARGO_PROFILE_RELEASE_LTO="${CARGO_PROFILE_RELEASE_LTO:-fat}" CARGO_PROFILE_RELEASE_CODEGEN_UNITS="${CARGO_PROFILE_RELEASE_CODEGEN_UNITS:-1}"
cargo build --workspace --release --locked
mkdir -p build dist
stage=$(mktemp -d "$PWD/build/linux.XXXXXX")
trap 'rm -rf "$stage"' EXIT
arch=$(uname -m)
out="dist/Openfall-Linux-$arch"
app="$stage/Openfall.AppDir"
mkdir -p "$app/usr/bin"
cp target/release/openfall target/release/openfall-runner "$app/usr/bin/"
cp LICENSE THIRD-PARTY.md README.md SECURITY.md "$app/"
tar -czf "$out.tar.gz" -C "$app" LICENSE THIRD-PARTY.md README.md SECURITY.md -C usr/bin openfall openfall-runner
if command -v appimagetool >/dev/null; then
  cp packaging/linux/AppRun packaging/linux/openfall.* "$app/"
  chmod +x "$app/AppRun"
  ARCH="$arch" appimagetool "$app" "$out.AppImage"
else
  echo 'appimagetool unavailable, created tarball only' >&2
fi
