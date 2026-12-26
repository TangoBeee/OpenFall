#!/bin/sh
set -eu
mkdir -p build/Openfall.iconset
swiftc -module-cache-path "$PWD/build/swift-cache" scripts/icon.swift -o build/icon-tool
build/icon-tool
iconutil -c icns build/Openfall.iconset -o build/Openfall.icns
cp build/Openfall.iconset/icon_128x128@2x.png site/brand/icon.png
