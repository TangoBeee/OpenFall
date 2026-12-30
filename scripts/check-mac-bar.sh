#!/bin/sh
# Builds the Mac bar with its checks and runs them, or only the ones named. Nothing shows on the
# screen, no microphone is opened, nothing is sent to a model, and the installed Openfall is left
# alone. "look" draws the island and its bubbles into build/look, "film" what moves, moment by moment, and
# "tour" the window of the first start.
# "menu" needs a built engine, because the menu lists what that finds.
# MAC_ARCH=x86_64 checks the build for Macs with Intel. SHOW=1 also prints what a check that passed has to say, such as how long things took.
set -eu
cd "$(dirname "$0")/.."
mkdir -p build
dir=$(mktemp -d "$PWD/build/check.XXXXXX")
trap 'rm -rf "$dir"' EXIT
# Run the field and pasteboard checks without starting AppKit.
if [ "${1:-}" = typing ] && [ "$#" -eq 1 ]; then
  { echo 'import Foundation'
    sed -n '/^final class VoiceTyping {/,/^private enum TypingTarget {/ { /^private enum TypingTarget {/!p; }' native/macos/Listening.swift
    sed -n '/^func checkVoiceTyping()/,/^}/p' native/macos/Checks.swift
    echo 'checkVoiceTyping()'
  } > "$dir/main.swift"
  swiftc -module-cache-path "$PWD/build/swift-cache" "$dir/main.swift" -o "$dir/typing-check"
  "$dir/typing-check"
  exit 0
fi
# Exercise the launch path with a fake Process. No bar or watcher is started.
if [ "${1:-}" = watch-launch ] && [ "$#" -eq 1 ]; then
  { echo 'import Foundation'; echo 'extension Composer {'
    sed -n '/^  func spawnWindowWatch(/,/^  }$/p' native/macos/Later.swift
    echo '}'
  } > "$dir/launch.swift"
  swiftc -module-cache-path "$PWD/build/swift-cache" -parse-as-library native/macos/tests/WatchLaunchCheck.swift "$dir/launch.swift" -o "$dir/watch-check"
  "$dir/watch-check"
  exit 0
fi
# This check only uses the HTML parser and JavaScriptCore. It creates no app or window.
if [ "${1:-}" = mini ] && [ "$#" -eq 1 ]; then
  if grep -nE 'NSApp.activate\(|\.makeKey(AndOrderFront)?\(' native/macos/Mini.swift native/macos/BackgroundCard.swift; then
    echo "A mini app or card could take the keyboard"; exit 1
  fi
  swiftc -module-cache-path "$PWD/build/swift-cache" -target "${MAC_ARCH:-$(uname -m)}-apple-macos14.0" -parse-as-library \
    native/macos/Mini.swift native/macos/tests/MiniCheck.swift -o "$dir/mini-check"
  "$dir/mini-check"
  exit 0
fi
case ${MAC_ARCH:-$(uname -m)} in arm64) rust=aarch64 ;; *) rust=x86_64 ;; esac
rustc --edition 2021 --target "$rust-apple-darwin" --crate-type staticlib crates/desktop/src/record_words.rs -o "$dir/libwords.a"
# Run fake recording requests and privacy results, then type-check the bar without launching it.
if [ "${1:-}" = recording ] && [ "$#" -eq 1 ]; then
  {
    echo 'import Foundation'
    echo 'import CoreGraphics'
    sed -n '/^enum RecordingCommand:/,/^}/p; /^struct RecordingWindow:/,/^}/p; /^struct RecordingSegments /,/^}/p; /^enum RecordingReference /,/^}/p' native/macos/Recording.swift
    sed -n '/^func checkRecording()/,/^}/p' native/macos/Checks.swift
    echo 'checkRecording()'
  } > "$dir/main.swift"
  swiftc -module-cache-path "$PWD/build/swift-cache" -import-objc-header native/voice/print.h "$dir/main.swift" "$dir/libwords.a" -o "$dir/recording-check"
  "$dir/recording-check"
  set --
  for f in main Mini Shortcut Menu PermissionDrag Welcome CursorOverlay Listening Answer Ear VoicePrint Meaning Meant Mic Hearing Turn Tasks BackgroundCard Island Motion Bubble Later Automatic Auto Watch Recording; do
    set -- "$@" "native/macos/$f.swift"
  done
  swiftc -typecheck -import-objc-header native/voice/print.h -suppress-warnings -module-cache-path "$PWD/build/swift-cache" \
    -target "${MAC_ARCH:-$(uname -m)}-apple-macos14.0" "$@"
  echo 'recording: passed'
  exit 0
fi
app="$dir/Check.app/Contents"
mkdir -p "$dir/src" "$app/MacOS" "$app/Resources"
for f in main Mini Shortcut Menu PermissionDrag Welcome CursorOverlay Listening Answer Ear VoicePrint Meaning Meant Mic Hearing Turn Tasks BackgroundCard Island Motion Bubble Later Automatic Auto Watch Recording Window Checks; do
  # The same code, with windows that stay invisible and no icon in the Dock.
  sed -e 's/setActivationPolicy(\.regular)/setActivationPolicy(.accessory)/g' -e 's/activationPolicy() == \.regular/activationPolicy() == .accessory/g' \
    -e 's/\.orderFrontRegardless()/.unseenFront()/g' -e 's/\.makeKeyAndOrderFront(nil)/.unseenFront()/g' -e 's/alphaValue = 1/alphaValue = 0/g' "native/macos/$f.swift" > "$dir/src/$f.swift"
done
# Whatever could still show a window or take the keyboard stops here, before anything runs.
if grep -nE '(orderFront|orderFrontRegardless|orderWindow|makeKey|makeKeyAndOrderFront)\(|alphaValue = [^0]' "$dir"/src/*.swift; then
  echo "A window of the checks could be seen"; exit 1
fi
cat > "$dir/src/Unseen.swift" <<'S'
import AppKit
extension NSWindow { func unseenFront() { alphaValue = 0; ignoresMouseEvents = true; orderFrontRegardless() } }
S
cp native/macos/meant/meant.bin "$app/Resources/"
# A name of its own keeps it away from the settings of the installed one.
sed -e 's/org\.openfall\.composer/org.openfall.uicheck/' native/macos/Info.plist > "$app/Info.plist"
/usr/libexec/PlistBuddy -c 'Add :LSUIElement bool true' "$app/Info.plist" 2>/dev/null || true
grep -q org.openfall.uicheck "$app/Info.plist"
xcrun clang -arch "${MAC_ARCH:-$(uname -m)}" -O2 -mmacosx-version-min=14.0 -c native/voice/print.c -o "$dir/voice-print.o"
swiftc -import-objc-header native/voice/print.h -suppress-warnings -D CHECK_UI -module-cache-path "$PWD/build/swift-cache" -target "${MAC_ARCH:-$(uname -m)}-apple-macos14.0" "$dir"/src/*.swift "$dir/voice-print.o" "$dir/libwords.a" -o "$app/MacOS/OpenfallUI"
codesign --force --sign - "$dir/Check.app" 2>/dev/null
failed=0
# In this order: "resume" and "finished" go on from what "save" left.
for check in ${*:-voice away island bubble save resume finished later auto welcome $([ ! -x target/release/openfall ] || echo menu)}; do
  [ "$check" != menu ] || cp target/release/openfall "$app/MacOS/"
  if "$app/MacOS/OpenfallUI" "--check-$check" > "$dir/$check.txt" 2>&1; then echo "$check: passed"; [ -z "${SHOW:-}" ] || cat "$dir/$check.txt"; else failed=1; echo "$check: FAILED"; tail -5 "$dir/$check.txt"; fi
done
exit $failed
