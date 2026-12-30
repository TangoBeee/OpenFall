#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
# One download for every Mac, with Apple silicon or Intel.
export MAC_ARCHS="${MAC_ARCHS:-arm64 x86_64}"
if command -v rustup >/dev/null; then rustup target add aarch64-apple-darwin x86_64-apple-darwin; fi
sh scripts/mac-app.sh

stage=$(mktemp -d "$PWD/build/dmg.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/root"
app="$stage/root/Openfall.app"
ditto dist/Openfall.app "$app"
ln -s /Applications "$stage/root/Applications"
identity=${MAC_SIGN_IDENTITY:-}
if [ -n "$identity" ]; then
  for item in "$app"/Contents/MacOS/* "$app"/Contents/Library/OpenfallShortcut.app "$app"; do
    codesign --force --options runtime --timestamp --sign "$identity" "$item"
  done
fi
codesign --verify --deep --strict "$app"
dmg="dist/Openfall-macOS.dmg"
# Not makehybrid: it gives every file Finder information, and then the signature no longer holds.
hdiutil create -ov -volname Openfall -srcfolder "$stage/root" -fs APFS -format UDZO "$dmg"
if [ -n "$identity" ]; then
  codesign --force --timestamp --sign "$identity" "$dmg"
  # Credentials stay in the keychain.
  if [ -n "${MAC_NOTARY_PROFILE:-}" ]; then
    xcrun notarytool submit "$dmg" --keychain-profile "$MAC_NOTARY_PROFILE" --wait
    xcrun stapler staple "$dmg"
  fi
fi
