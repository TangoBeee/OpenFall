#!/bin/sh
# A long log must not hide a failure at the start of the run.
set -eu
cd "$(dirname "$0")/../.."
mock_loop() {
    cat <<'MOCK'
set -eu
device() {
    case "$*" in
        *broadcast*list|*broadcast*secure) echo result=72 ;;
        *broadcast*) echo result=71 ;;
        logcat*) awk 'BEGIN {print "I OpenfallCheck: CASE list FAIL 23 ms at Check.java:42"; for(i=0;i<250;i++)print "later"}' ;;
    esac
}
t0=$(date +%s)
MOCK
    sed -n '/^failed=/,$p' scripts/check-android-device.sh
}
status=0
report=$(mock_loop | sh 2>&1) || status=$?
test "$status" = 1
printf '%s\n' "$report" | tail -1 | grep -Fx 'Failed cases: list secure'
printf '%s\n' "$report" | tail -5 | grep -F 'CASE list FAIL 23 ms at Check.java:42'
