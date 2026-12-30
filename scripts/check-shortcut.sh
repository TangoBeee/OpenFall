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
inside="${HELPER_AT-Contents/Library/OpenfallShortcut.app/}"
mkdir -p "$app/Check.app/Contents/MacOS" "$app/Check.app/${inside}Contents/MacOS"
[ -z "$inside" ] || cp native/macos/ShortcutInfo.plist "$app/Check.app/${inside}Contents/Info.plist"
printf '<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>%s</string><key>CFBundleExecutable</key><string>Check</string><key>CFBundlePackageType</key><string>APPL</string><key>LSBackgroundOnly</key><true/></dict></plist>' $id > "$app/Check.app/Contents/Info.plist"
sed "s/static let domain = \"org.openfall.composer\"/static let domain = \"$id\"/" native/macos/Shortcut.swift > "$app/Shortcut.swift"
cp native/macos/ShortcutAgent.swift "$app/ShortcutAgent.swift"
swiftc -parse-as-library "$app/Shortcut.swift" "$app/ShortcutAgent.swift" -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __info_plist -Xlinker native/macos/ShortcutInfo.plist -o "$app/Check.app/${inside}Contents/MacOS/openfall-shortcut"
defaults write $id openfall.shortcut Off; defaults write $id openfall.dictation.off -bool true
defaults write $id openfall.shortcut.afterQuit -bool true; defaults write $id openfall.shortcut.path "$app/Check.app"
start() { bash -c 'cd / && exec -a "$1" "$0"' "$app/Check.app/${inside}Contents/MacOS/openfall-shortcut" "${inside}Contents/MacOS/openfall-shortcut" & helper=$!; sleep 2; }
# Something that says it was started.
printf 'import AppKit\ntry! "yes".write(toFile: Bundle.main.bundlePath + "/../started", atomically: true, encoding: .utf8)\n' > "$app/main.swift"
swiftc "$app/main.swift" -o "$app/Check.app/Contents/MacOS/Check"
start; kill -0 $helper 2>/dev/null || { echo "the helper left at once"; exit 1; }
# While the helper runs the app still opens by a click: macOS must not take the one for the other.
open -g "$app/Check.app"; i=0
while [ ! -e "$app/started" ] && [ $i -lt 20 ]; do i=$((i+1)); sleep 0.25; done
[ -e "$app/started" ] || { kill $helper; echo "the app does not open while the helper runs"; exit 1; }
kill $helper
# One that belongs to another copy of the app leaves by itself.
defaults write $id openfall.shortcut.path /elsewhere/Openfall.app
start; ! kill -0 $helper 2>/dev/null || { kill $helper; echo "the helper of another copy stayed"; exit 1; }
echo "helper checks passed"
