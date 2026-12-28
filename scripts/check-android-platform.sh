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
