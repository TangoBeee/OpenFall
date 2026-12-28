#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
refuse() { echo "Use a fresh, unlocked ARM64 Android emulator (API 34+) with no accessibility services enabled." >&2; exit 1; }
[ "$#" = 1 ] || refuse
serial=$1
printf '%s\n' "$serial" | grep -Eq '^emulator-[0-9]+$' || refuse
device() { adb -s "$serial" "$@"; }
verify() {
    [ "$(device get-state)" = device ] || refuse
    [ "$(device shell getprop ro.boot.qemu)" = 1 ] || refuse
    device emu avd name | grep -q '^OK' || refuse
    [ "$(device shell getprop ro.build.version.sdk)" -ge 34 ] || refuse
    [ "$(device shell getprop ro.product.cpu.abi)" = arm64-v8a ] || refuse
    [ "$(device shell am get-current-user)" = 0 ] || refuse
}
verify
t0=$(date +%s)
sh scripts/package-android.sh --device-test
verify
packages=$(device shell pm list packages)
if printf '%s\n' "$packages" | grep -Eq '^package:org\.openfall(\.fixture)?$'; then refuse; fi
setting() { device shell settings --user 0 "$1" secure "$2" "${3:-}"; }
old=$(device shell settings --user 0 get secure enabled_accessibility_services)
enabled=$(device shell settings --user 0 get secure accessibility_enabled)
case $old in null|'') ;; *) refuse ;; esac
case $enabled in null|0) ;; *) refuse ;; esac
restore() {
    if [ "$2" = null ]; then device shell settings --user 0 delete secure "$1" >/dev/null
    else device shell "settings --user 0 put secure $1 '$2'"; fi
}
cleanup() {
    verify
    device shell input keyevent KEYCODE_HOME >/dev/null || :
    restore enabled_accessibility_services "$old"
    restore accessibility_enabled "$enabled"
    device uninstall org.openfall.fixture >/dev/null || :
    device uninstall org.openfall >/dev/null || :
}
device install build/openfall-check.apk
trap cleanup EXIT
device install build/fixture.apk
setting put enabled_accessibility_services org.openfall/org.openfall.Hands
setting put accessibility_enabled 1
sleep 1
device logcat -c
failed=0
failures=
for page in list form password secure dialog toast clock number back settings engine; do
    p0=$(date +%s)
    if [ "$page" != settings ]; then
        activity=org.openfall.fixture/.Page
        if [ "$page" = secure ]; then activity='org.openfall.fixture/.Page\$Locked'; fi
        device shell am start -W -S -n "$activity" --es screen "$page" >/dev/null
    fi
    result=$(device shell am broadcast -n org.openfall/.Check --es screen "$page")
    dt=$(( $(date +%s) - p0 ))
    case "$result" in
        *'result=71'*) echo "$page passed (${dt}s)" ;;
        *) echo "$page failed (${dt}s)" >&2; failed=1; failures="$failures $page" ;;
    esac
done
echo "total $(( $(date +%s) - t0 ))s"
device logcat -d -s 'OpenfallCheck:*' AndroidRuntime:E | awk '
    /OpenfallCheck: CASE [a-z]+ FAIL [0-9]+ ms at Check[.]java:-?[0-9]+$/ { failures[++count] = $0; next }
    { logline[++lines % 200] = $0 }
    END {
        for (i = lines > 200 ? lines - 199 : 1; i <= lines; i++) print logline[i % 200]
        for (i = 1; i <= count; i++) print failures[i]
    }'
if [ "$failed" = 1 ]; then echo "Failed cases:$failures" >&2; fi
exit $failed
