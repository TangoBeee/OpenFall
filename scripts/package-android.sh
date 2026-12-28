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
cargo build --offline --locked --release --no-default-features -p openfall --target aarch64-linux-android
"$bin/llvm-strip" -o "$work/lib/arm64-v8a/libopenfall.so" "${CARGO_TARGET_DIR:-target}/aarch64-linux-android/release/openfall"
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
    set -- android/tests/Check.java android/tests/Endpoint.java
    for src in android/src/org/openfall/*.java; do
        case $src in */Endpoint.java) ;; *) set -- "$@" "$src" ;; esac
    done
    out=build/openfall-check.apk
fi
"$tools/aapt2" link -I "$jar" --java "$work" --manifest "$manifest" -o "$work/raw.apk" "$work/res.zip"
compile() {
    javac --release 17 -proc:none -encoding UTF-8 -classpath "$jar" -d "$work/classes" "$@"
}
compile "$@" "$work/org/openfall/R.java"
"$tools/d8" --lib "$jar" --min-api 30 --output "$work" "$work"/classes/org/openfall/*.class
cp THIRD-PARTY.md "$work/"
(cd "$work" && zip -q -0 raw.apk THIRD-PARTY.md classes.dex lib/arm64-v8a/libopenfall.so)
"$tools/zipalign" -f 4 "$work/raw.apk" "$work/aligned.apk"
keytool -genkeypair -keystore "$work/debug.p12" -alias debug -storepass android -keypass android \
    -keyalg RSA -keysize 2048 -validity 365 -dname "CN=Openfall Debug"
"$tools/apksigner" sign --ks "$work/debug.p12" --ks-pass pass:android --out "$out" "$work/aligned.apk"
"$tools/apksigner" verify "$out"
echo "$out"
if [ "$variant" = --device-test ]; then
    mkdir "$work/fixture"
    compile android/tests/fixture/Page.java
    "$tools/aapt2" link -I "$jar" --manifest android/tests/fixture/AndroidManifest.xml -o "$work/fixture/raw.apk"
    "$tools/d8" --lib "$jar" --min-api 30 --output "$work/fixture" "$work"/classes/org/openfall/fixture/*.class
    (cd "$work/fixture" && zip -q -0 raw.apk classes.dex)
    "$tools/zipalign" -f 4 "$work/fixture/raw.apk" "$work/fixture/aligned.apk"
    "$tools/apksigner" sign --ks "$work/debug.p12" --ks-pass pass:android --out build/fixture.apk "$work/fixture/aligned.apk"
    "$tools/apksigner" verify build/fixture.apk
fi
