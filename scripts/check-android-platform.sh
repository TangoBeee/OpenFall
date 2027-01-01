#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p target
sdk=$(mktemp -d "$PWD/target/sdk.XXXXXX")
trap 'rm -rf "$sdk"' EXIT
check() {
    mkdir -p "$sdk/$1/platforms/android-$1"
    touch "$sdk/$1/platforms/android-$1/android.jar"
    # Stop before building. Only an accepted platform reaches the tools check.
    if result=$(ANDROID_HOME="$sdk/$1" sh scripts/package-android.sh 2>&1); then exit 1; fi
    [ "$result" = "$2" ] || { echo "android-$1: $result" >&2; exit 1; }
}
check 34 "Install platform 35 or newer."
check 35 "Android build tools missing."
check 34.9 "Install platform 35 or newer."
check 37.0 "Android build tools missing."
# The APK ships the same notices as the desktop packages.
test -s THIRD-PARTY.md || { echo "Missing THIRD-PARTY.md" >&2; exit 1; }

# A failed build must leave no staging directory behind.
fixture=$sdk/fixture
sdk35=$sdk/35
ndk=$fixture/ndk
case $(uname -s) in Darwin) host=darwin-x86_64 ;; Linux) host=linux-x86_64 ;; esac
bin=$ndk/toolchains/llvm/prebuilt/$host/bin
mkdir -p "$fixture/scripts" "$fixture/bin" "$fixture/crates/desktop" "$sdk35/build-tools/35" "$bin"
cp scripts/package-android.sh "$fixture/scripts/"
cp crates/desktop/Cargo.toml "$fixture/crates/desktop/"
printf '#!/bin/sh\necho "test cargo failure" >&2\nexit 42\n' > "$fixture/bin/cargo"
for tool in "$sdk35/build-tools/35/aapt2" "$bin/aarch64-linux-android30-clang"; do
    printf '#!/bin/sh\nexit 1\n' > "$tool"
    chmod +x "$tool"
done
chmod +x "$fixture/bin/cargo"
status=0
result=$(PATH="$fixture/bin:$PATH" ANDROID_HOME="$sdk35" ANDROID_NDK_HOME="$ndk" sh "$fixture/scripts/package-android.sh" 2>&1) || status=$?
[ "$status" -eq 42 ] && [ "$result" = "test cargo failure" ] || { echo "$result" >&2; exit 1; }
for staging in "$fixture"/build/android.*; do
    [ ! -d "$staging" ] || { echo "Android staging directory was left behind." >&2; exit 1; }
done

# Stop at resource linking and inspect the selected manifest without signing or installing.
cp -R android "$fixture/"
printf '#!/bin/sh\nexit 0\n' > "$fixture/bin/cargo"
cp "$fixture/bin/cargo" "$bin/llvm-strip"
cat > "$bin/aarch64-linux-android30-clang" <<'TOOL'
#!/bin/sh
case "$*" in
    *native/voice/print.c*native/voice/android.c*libopenfall_voice.so) exit 0 ;;
    *) exit 44 ;;
esac
TOOL
cat > "$sdk35/build-tools/35/aapt2" <<'TOOL'
#!/bin/sh
[ "$1" = link ] || exit 0
while [ "$1" != --manifest ]; do shift; done
if grep -q 'android:name=".Check"' "$2"; then echo diagnostic; else echo normal; fi
exit 43
TOOL
variant() {
    expected=$1
    shift
    status=0
    result=$(PATH="$fixture/bin:$PATH" ANDROID_HOME="$sdk35" ANDROID_NDK_HOME="$ndk" OPENFALL_DEVICE_TEST=1 sh "$fixture/scripts/package-android.sh" "$@" 2>&1) || status=$?
    [ "$status" -eq 43 ] && [ "$result" = "$expected" ] || { echo "Expected $expected, got $result" >&2; exit 1; }
}
variant normal
variant diagnostic --device-test
