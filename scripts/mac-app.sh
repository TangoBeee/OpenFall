#!/bin/sh
set -eu
mkdir -p build dist
# For this Mac alone, or for all that are named: MAC_ARCHS="arm64 x86_64".
archs=${MAC_ARCHS:-$(uname -m)}
if [ ! -s build/Openfall.icns ] || [ scripts/icon.sh -nt build/Openfall.icns ] ||
   [ scripts/icon.swift -nt build/Openfall.icns ] || [ site/brand/openfall.svg -nt build/Openfall.icns ]; then
  sh scripts/icon.sh
fi
stage=$(mktemp -d "$PWD/build/mac.XXXXXX")
app="$stage/Openfall.app"
exe="$app/Contents/MacOS"
mkdir -p "$exe" "$app/Contents/Resources"
cp native/macos/Info.plist "$app/Contents/"
version=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' crates/desktop/Cargo.toml | head -1)
mkdir -p "$app/Contents/Library/LaunchAgents"
cp native/macos/org.openfall.shortcut.plist "$app/Contents/Library/LaunchAgents/"
plutil -insert ShortcutBuild -string "$(uuidgen)" "$app/Contents/Info.plist"
bar="native/macos/Shortcut.swift native/macos/main.swift native/macos/Mini.swift native/macos/Menu.swift native/macos/PermissionDrag.swift native/macos/Welcome.swift native/macos/CursorOverlay.swift native/macos/Listening.swift native/macos/Answer.swift native/macos/Ear.swift native/macos/VoicePrint.swift native/macos/Meaning.swift native/macos/Meant.swift native/macos/Mic.swift native/macos/Hearing.swift native/macos/Turn.swift native/macos/Tasks.swift native/macos/BackgroundCard.swift native/macos/Island.swift native/macos/Motion.swift native/macos/Bubble.swift native/macos/Later.swift native/macos/Automatic.swift native/macos/Auto.swift native/macos/Watch.swift native/macos/Recording.swift native/macos/Window.swift"
# Slower to build and a sixth smaller; only packages need that.
export CARGO_PROFILE_RELEASE_LTO="${CARGO_PROFILE_RELEASE_LTO:-fat}" CARGO_PROFILE_RELEASE_CODEGEN_UNITS="${CARGO_PROFILE_RELEASE_CODEGEN_UNITS:-1}"
for arch in $archs; do
  part="$stage/$arch"
  mkdir "$part"
  case $arch in arm64) rust=aarch64-apple-darwin ;; *) rust=$arch-apple-darwin ;; esac
  if [ "$archs" = "$(uname -m)" ]; then
    cargo build --workspace --release --locked
    made=target/release
  else
    cargo build --workspace --release --locked --target "$rust"
    made=target/$rust/release
  fi
  cp "$made/openfall-runner" "$made/openfall" "$part/"
  CARGO_PKG_VERSION=$version rustc --edition 2021 -O --target "$rust" crates/desktop/src/net/local_server.rs -o "$part/openfall-tools"
  swift() { swiftc -module-cache-path "$PWD/build/swift-cache" -target "$arch-apple-macos14.0" -O "$@"; }
  swift -parse-as-library native/macos/Shortcut.swift native/macos/ShortcutAgent.swift \
    -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __info_plist -Xlinker native/macos/ShortcutInfo.plist -o "$part/openfall-shortcut"
  # shellcheck disable=SC2086
  xcrun clang -arch "$arch" -O2 -mmacosx-version-min=14.0 -c native/voice/print.c -o "$part/voice-print.o"
  rustc --edition 2021 -O --target "$rust" --crate-type staticlib crates/desktop/src/record_words.rs -o "$part/libwords.a"
  swift "$part/libwords.a" -import-objc-header native/voice/print.h $bar "$part/voice-print.o" -o "$part/OpenfallUI"
  swift -parse-as-library native/macos/Review.swift -o "$part/openfall-review"
  swift native/macos/Overlay.swift -o "$part/openfall-overlay"
done
# One program for all of them.
for bin in openfall openfall-runner openfall-tools OpenfallUI openfall-shortcut openfall-review openfall-overlay; do
  set --
  for arch in $archs; do set -- "$@" "$stage/$arch/$bin"; done
  lipo -create "$@" -output "$exe/$bin"
done
for arch in $archs; do rm -r "${stage:?}/$arch"; done
cp build/Openfall.icns site/brand/openfall.svg LICENSE THIRD-PARTY.md SECURITY.md "$app/Contents/Resources/"
cp -R native/macos/turn/smart_turn.mlmodelc "$app/Contents/Resources/"
cp native/macos/turn/LICENSE "$app/Contents/Resources/smart_turn-LICENSE"
cp native/macos/meant/meant.bin "$app/Contents/Resources/"
cp native/macos/meant/NOTICE "$app/Contents/Resources/meant-NOTICE"
# The helper is a small app of its own, or macOS takes it for Openfall while it runs and opens nothing.
helper="$app/Contents/Library/OpenfallShortcut.app"
mkdir -p "$helper/Contents/MacOS"
cp native/macos/ShortcutInfo.plist "$helper/Contents/Info.plist"
mv "$exe/openfall-shortcut" "$helper/Contents/MacOS/"
codesign --force --sign - "$helper"
# The main program last, with the whole app: it can only be signed when all the others are.
for bin in "$exe"/*; do
  [ "${bin##*/}" = OpenfallUI ] || codesign --force --sign - "$bin"
done
codesign --force --sign - "$app"
codesign --verify --deep "$app"
ditto -c -k --keepParent "$app" "dist/Openfall-macOS.zip"
# Keep the bundle URL stable. Renaming a registered .app can change its
# display name in System Settings. Archive only its old contents.
mkdir -p dist/Openfall.app
if [ -d dist/Openfall.app/Contents ]; then
  mv dist/Openfall.app/Contents "$stage/old-contents"
fi
if ! mv "$app/Contents" dist/Openfall.app/Contents; then
  if [ -d "$stage/old-contents" ]; then mv "$stage/old-contents" dist/Openfall.app/Contents; fi
  exit 1
fi
rmdir "$app"
codesign --verify --deep dist/Openfall.app
# The build before this one is kept, older ones would pile up.
ls -dt build/mac.* | tail -n +3 | while IFS= read -r old; do rm -rf "$old"; done
