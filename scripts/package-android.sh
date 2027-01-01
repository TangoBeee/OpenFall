#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
: "${ANDROID_HOME:?Set ANDROID_HOME to the installed SDK}"
latest() {
    for dir in "$1"/$2; do
        [ -d "$dir" ] && printf '%s\n' "$dir"
    done | sort -V | tail -1
}
ndk=${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-$(latest "$ANDROID_HOME/ndk" '27.*')}}
tools=$(latest "$ANDROID_HOME/build-tools" '[0-9]*')
platform=$(latest "$ANDROID_HOME/platforms" 'android-[0-9]*')
jar=$platform/android.jar
# SDK platform names can include a minor version.
api=${platform##*/android-}
api=${api%%.*}
case $api in ''|*[!0-9]*) api=0 ;; esac
[ -f "$jar" ] && [ "$api" -ge 35 ] || { echo "Install platform 35 or newer." >&2; exit 1; }
[ -x "$tools/aapt2" ] || { echo "Android build tools missing." >&2; exit 1; }
case $(uname -s) in
    Darwin) host=darwin-x86_64 ;;
    Linux) host=linux-x86_64 ;;
    *) echo "Build on macOS or Linux." >&2; exit 1 ;;
esac
bin=$ndk/toolchains/llvm/prebuilt/$host/bin
export CC_aarch64_linux_android=$bin/aarch64-linux-android30-clang
export AR_aarch64_linux_android=$bin/llvm-ar
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$bin/aarch64-linux-android30-clang
[ -x "$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER" ] || { echo "NDK 27 missing." >&2; exit 1; }
umask 077
mkdir -p build
work=$(mktemp -d "$PWD/build/android.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/classes" "$work/lib/arm64-v8a"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
# Slower to build and a sixth smaller; only packages need that.
export CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
cargo build --offline --locked --release --no-default-features --features live -p openfall --target aarch64-linux-android
"$bin/llvm-strip" -o "$work/lib/arm64-v8a/libopenfall.so" "${CARGO_TARGET_DIR:-target}/aarch64-linux-android/release/openfall"
"$CC_aarch64_linux_android" -O2 -shared -Wl,-z,max-page-size=16384 native/voice/print.c native/voice/android.c -lm -o "$work/lib/arm64-v8a/libopenfall_voice.so"
"$tools/aapt2" compile --dir android/res -o "$work/res.zip"
manifest=android/AndroidManifest.xml
out=build/openfall.apk
variant=${1:-normal}
case "$variant" in normal|--device-test) ;; *) exit 2 ;; esac
set -- android/src/org/openfall/*.java
if [ "$variant" = --device-test ]; then
    manifest=$work/AndroidManifest.xml
    sed -e 's/<application /<application android:usesCleartextTraffic="true" /' -e '/<\/application>/i\
        <receiver android:name=".Check" android:exported="true" android:permission="android.permission.DUMP"/>
' android/AndroidManifest.xml > "$manifest"
    set -- android/tests/Check.java android/tests/Endpoint.java android/tests/SignInTest.java
    for src in android/src/org/openfall/*.java; do
        case $src in */Endpoint.java) ;; *) set -- "$@" "$src" ;; esac
    done
    out=build/openfall-check.apk
fi
# 0.3.1 becomes 3001: a newer version has a higher number.
version=$(sed -n 's/^version = "\([0-9.]*\)".*/\1/p' crates/desktop/Cargo.toml | head -1)
code=$(printf '%s\n' "$version" | awk -F. '{ print $1*1000000 + $2*1000 + $3 }')
"$tools/aapt2" link --version-code "$code" --version-name "$version" -I "$jar" --java "$work" --manifest "$manifest" -o "$work/raw.apk" "$work/res.zip"
compile() {
    javac --release 17 -proc:none -encoding UTF-8 -classpath "$jar" -d "$work/classes" "$@"
}
compile "$@" "$work/org/openfall/R.java"
"$tools/d8" --lib "$jar" --min-api 30 --output "$work" "$work"/classes/org/openfall/*.class
cp THIRD-PARTY.md "$work/"
mkdir -p "$work/assets"
cp native/macos/meant/meant.bin "$work/assets/"
cp native/macos/meant/NOTICE "$work/assets/speech-NOTICE"
(cd "$work" && zip -q -0 raw.apk THIRD-PARTY.md assets/meant.bin assets/speech-NOTICE classes.dex lib/arm64-v8a/libopenfall.so lib/arm64-v8a/libopenfall_voice.so)
"$tools/zipalign" -f 4 "$work/raw.apk" "$work/aligned.apk"
# Android updates an installed app only with the same key. Give the permanent one for releases, with
# its password in a file; without it a debug key is made once and kept in the build folder.
if [ -n "${OPENFALL_ANDROID_KEYSTORE:-}" ] && [ "$variant" = normal ]; then
    key=$OPENFALL_ANDROID_KEYSTORE
    pass=file:${OPENFALL_ANDROID_PASSWORD_FILE:?Set OPENFALL_ANDROID_PASSWORD_FILE to the file with its password}
    [ -f "$key" ] && [ -f "${pass#file:}" ] || { echo "The signing key or its password file is missing." >&2; exit 1; }
else
    key=${OPENFALL_ANDROID_DEBUG_KEY:-build/android-debug.p12} pass=pass:android
    if [ ! -f "$key" ]; then
        keytool -genkeypair -keystore "$work/debug.p12" -alias debug -storepass android -keypass android \
            -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Openfall Debug"
        mv "$work/debug.p12" "$key"
    fi
fi
sign() { "$tools/apksigner" sign --ks "$key" --ks-pass "$pass" --out "$1" "$2"; }
sign "$out" "$work/aligned.apk"
"$tools/apksigner" verify "$out"
echo "$out"
if [ "$variant" = --device-test ]; then
    mkdir "$work/fixture"
    compile android/tests/fixture/Page.java
    "$tools/aapt2" link -I "$jar" --manifest android/tests/fixture/AndroidManifest.xml -o "$work/fixture/raw.apk"
    "$tools/d8" --lib "$jar" --min-api 30 --output "$work/fixture" "$work"/classes/org/openfall/fixture/*.class
    (cd "$work/fixture" && zip -q -0 raw.apk classes.dex)
    "$tools/zipalign" -f 4 "$work/fixture/raw.apk" "$work/fixture/aligned.apk"
    sign build/fixture.apk "$work/fixture/aligned.apk"
    "$tools/apksigner" verify build/fixture.apk
fi
