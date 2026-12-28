#!/bin/sh
set -eu
mkdir -p build
archive=$(mktemp -d "$PWD/build/source.XXXXXX")
mkdir -p "$archive/openfall/native/runner" "$archive/openfall/site"
mkdir -p "$archive/openfall/.github"
cp -R .github/workflows "$archive/openfall/.github/"
cp -R .gitignore .gitattributes CONTRIBUTING.md Cargo.toml Cargo.lock rust-toolchain.toml README.md LICENSE THIRD-PARTY.md SECURITY.md docs crates scripts "$archive/openfall/"
cp -R native/macos "$archive/openfall/native/"
cp -R native/runner/src native/runner/tests native/runner/Cargo.toml "$archive/openfall/native/runner/"
cp -R site/index.html site/404.html site/privacy.html site/terms.html site/page.js site/lost.js site/app.js site/links.js site/_headers site/style.css site/plain.css site/robots.txt site/sitemap.xml site/brand site/fonts site/art "$archive/openfall/site/"
(cd "$archive" && zip -qr source.zip openfall -x '*.DS_Store')
# Beside the site, not in it: whatever lies in site/ goes online.
mv "$archive/source.zip" build/openfall-source.zip
