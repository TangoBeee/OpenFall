#!/bin/sh
# Exercise packaging with stand-ins for the compiler and AppImage builder.
set -eu
tmp=$(mktemp -d "${TMPDIR:-/tmp}/bar ü.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/scripts" "$tmp/packaging" "$tmp/target/release"
cp scripts/package-linux.sh "$tmp/scripts/"
cp THIRD-PARTY.md "$tmp/"
cp -R packaging/linux "$tmp/packaging/"
cd "$tmp"
touch LICENSE README.md SECURITY.md
printf '#!/bin/sh\nexit 0\n' > cargo
printf '#!/bin/sh\nprintf "%%s" "$1"\n' > target/release/openfall
cp target/release/openfall target/release/openfall-runner
cat > appimagetool <<'TOOL'
#!/bin/sh
set -eu
test -x "$1/usr/bin/openfall-runner"
test -s "$1/openfall.desktop"
test -s "$1/openfall.svg"
cmp THIRD-PARTY.md "$1/THIRD-PARTY.md"
"$1/AppRun" 'two words' > "$2"
TOOL
chmod +x cargo appimagetool target/release/*
PATH="$PWD:$PATH" sh scripts/package-linux.sh
test "$(cat dist/*.AppImage)" = 'two words'
tar -xOzf dist/*.tar.gz THIRD-PARTY.md | cmp THIRD-PARTY.md -
tar -xzf dist/*.tar.gz openfall openfall-runner
test -x openfall
test -x openfall-runner
