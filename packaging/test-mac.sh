#!/bin/sh
set -eu
mount=$(mktemp -d)
hdiutil attach -nobrowse -readonly -mountpoint "$mount" "dist/Openfall-macOS.dmg"
trap 'hdiutil detach "$mount"' EXIT
test "$(readlink "$mount/Applications")" = /Applications
app="$mount/Openfall.app"
codesign --verify --deep --strict "$app"
for bin in OpenfallUI openfall openfall-runner openfall-tools openfall-review openfall-overlay; do
  test -x "$app/Contents/MacOS/$bin"
  # shellcheck disable=SC2086
  lipo "$app/Contents/MacOS/$bin" -verify_arch ${MAC_ARCHS:-arm64 x86_64}
done
