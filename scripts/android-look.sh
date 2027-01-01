#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
serial=${1:?Pass a running emulator serial}
printf '%s\n' "$serial" | grep -Eq '^emulator-[0-9]+$'
device() { adb -s "$serial" "$@"; }
shell() { device shell "$@"; }
[ "$(shell getprop ro.boot.qemu)" = 1 ]
[ "$(shell settings get secure enabled_accessibility_services)" = org.openfall/org.openfall.Hands ]
island() { shell am broadcast -n org.openfall/.Check --es island "$1" | grep -q 'result=71'; }
island clear || { echo 'Use the idle --device-test APK with its fixture and Accessibility enabled.' >&2; exit 1; }
shell pm path org.openfall.fixture | grep -q '^package:'
out=build/android-look
mkdir -p "$out"
night=$(shell cmd uimode night | awk '{print $NF}')
case "$night" in yes|no|auto) ;; *) exit 1 ;; esac
font=$(shell settings get system font_scale)
rotation=$(shell settings get system user_rotation)
auto=$(shell settings get system accelerometer_rotation)
restore() {
    if [ "$2" = null ]; then shell settings delete system "$1" >/dev/null
    else shell settings put system "$1" "$2"; fi
}
cleanup() {
    island clear || :
    restore font_scale "$font"
    restore user_rotation "$rotation"
    restore accelerometer_rotation "$auto"
    shell cmd uimode night "$night" >/dev/null
}
trap cleanup EXIT
capture() {
    sleep 1
    shell dumpsys activity activities | grep -E 'topResumedActivity|mResumedActivity' | grep -Eq 'org.openfall(\.fixture)?/'
    device exec-out screencap -p > "$out/$mode-$1.png"
    test -s "$out/$mode-$1.png"
}
shell settings put system accelerometer_rotation 0
for mode in light dark large landscape; do
    island clear
    case $mode in dark) nightmode=yes ;; *) nightmode=no ;; esac
    shell cmd uimode night "$nightmode" >/dev/null
    case $mode in large) scale=1.7 ;; *) scale=1 ;; esac
    shell settings put system font_scale "$scale"
    case $mode in landscape) angle=1 ;; *) angle=0 ;; esac
    shell settings put system user_rotation "$angle"
    sleep 1
    for page in 0 1 2 3 4 5 6 7 8 9 10; do
        shell am start -W -n org.openfall/.Main --ei page "$page" >/dev/null
        capture "setup-$page"
    done
    shell am start -W -n org.openfall.fixture/.Page --es screen engine >/dev/null
    for state in rest listening words working reply question text dot; do
        island "$state"
        capture "$state"
    done
done
