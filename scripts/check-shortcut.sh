#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p build
swiftc -module-cache-path "$PWD/build/swift-cache" -target "$(uname -m)-apple-macos14.0" -parse-as-library \
  native/macos/Shortcut.swift native/macos/tests/ShortcutCheck.swift -o build/shortcut-check
build/shortcut-check

# The helper itself, inside an app and started as macOS starts it: from "/" and by a path without the app's folder.
# It has a name of its own here and takes no keys.
app="$(mktemp -d "${TMPDIR:-/tmp}/openfall-shortcut-check.XXXXXX")"; id=org.openfall.shortcut.check
app="$(cd "$app" && pwd -P)"; trap 'defaults delete $id >/dev/null 2>&1 || true; rm -rf "${app:?}"' EXIT
mkdir -p "$app/Check.app/Contents/MacOS"
printf '<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>%s</string></dict></plist>' $id > "$app/Check.app/Contents/Info.plist"
sed "s/static let domain = \"org.openfall.composer\"/static let domain = \"$id\"/" native/macos/Shortcut.swift > "$app/Shortcut.swift"
cp native/macos/ShortcutAgent.swift "$app/ShortcutAgent.swift"
swiftc -parse-as-library "$app/Shortcut.swift" "$app/ShortcutAgent.swift" -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __info_plist -Xlinker native/macos/ShortcutInfo.plist -o "$app/Check.app/Contents/MacOS/openfall-shortcut"
defaults write $id openfall.shortcut Off; defaults write $id openfall.dictation.off -bool true
defaults write $id openfall.shortcut.afterQuit -bool true; defaults write $id openfall.shortcut.path "$app/Check.app"
start() { bash -c 'cd / && exec -a Contents/MacOS/openfall-shortcut "$0"' "$app/Check.app/Contents/MacOS/openfall-shortcut" & helper=$!; sleep 2; }
start; kill -0 $helper 2>/dev/null || { echo "the helper left at once"; exit 1; }
kill $helper
# One that belongs to another copy of the app leaves by itself.
defaults write $id openfall.shortcut.path /elsewhere/Openfall.app
start; ! kill -0 $helper 2>/dev/null || { kill $helper; echo "the helper of another copy stayed"; exit 1; }
echo "helper checks passed"
