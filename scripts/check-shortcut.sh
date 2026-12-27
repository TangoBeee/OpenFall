#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p build
swiftc -module-cache-path "$PWD/build/swift-cache" -target "$(uname -m)-apple-macos14.0" -parse-as-library \
  native/macos/Shortcut.swift native/macos/tests/ShortcutCheck.swift -o build/shortcut-check
build/shortcut-check
