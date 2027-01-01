#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
refuse() { echo "Use a fresh, unlocked ARM64 Android emulator (API 34+) with no accessibility services enabled." >&2; exit 1; }
[ "$#" -le 2 ] && [ "$#" -ge 1 ] || refuse
case ${2:-all} in all|record|record-saved|update|signin|closing) ;; *) refuse ;; esac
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
mkdir -p build
OPENFALL_UPDATE_KEY=$(java android/tests/Seal.java key build/update-check.key)
export OPENFALL_UPDATE_KEY OPENFALL_REPOSITORY=somebody/openfall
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
    device shell pm enable com.android.vending >/dev/null 2>&1 || :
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
broadcast_island() { device shell am broadcast -n org.openfall/.Check --es island "$1"; }
island_ok() { printf '%s\n' "$1" | grep -Eq '^Broadcast completed: result=71([[:space:]]|,|$)'; }
island() { broadcast_island "$1" | grep -q 'result=71'; }
record_fail() {
    printf '%s failed at %s (%s)\n' "$case_name" "$1" "$(printf '%s' "${2:-no output}" | tr '\r\n' '  ')" >&2
    return 1
}
resumed() {
    activities=$(device shell dumpsys activity activities 2>&1) || { printf '%s\n' "$activities"; return 1; }
    printf '%s\n' "$activities" | awk '/topResumedActivity|mResumedActivity/'
}
capture_service() {
    services=$(device shell dumpsys activity services org.openfall 2>&1) || { printf '%s\n' "$services"; return 1; }
    printf '%s\n' "$services" | awk '/ServiceRecord.*CaptureRecording/'
}
record() {
    case_name=record
    out=$(device shell pm grant org.openfall android.permission.POST_NOTIFICATIONS 2>&1) || { record_fail grant "$out"; return 1; }
    out=$(device shell am start -W -S -n org.openfall.fixture/.Page --es screen list 2>&1) || { record_fail fixture "$out"; return 1; }
    out=$(broadcast_island record 2>&1) && island_ok "$out" || { record_fail request "$out"; return 1; }
    for attempt in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do
        top=$(resumed) || { record_fail activity "$top"; return 1; }
        out=$(broadcast_island record-consent 2>&1) || { record_fail consent "$out"; return 1; }
        if printf '%s' "$top" | grep -q MediaProjection && island_ok "$out"; then break; fi
        [ "$attempt" -lt 15 ] || { record_fail consent "$top $out"; return 1; }
        sleep 0.5
    done
    # Withhold consent using the emulator's Back key. No fake token or capture runs.
    out=$(device shell input keyevent KEYCODE_BACK 2>&1) || { record_fail decline "$out"; return 1; }
    for attempt in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do
        out=$(broadcast_island record-clean 2>&1) || { record_fail decline-cleanup "$out"; return 1; }
        top=$(resumed) || { record_fail activity "$top"; return 1; }
        running=$(capture_service) || { record_fail service "$running"; return 1; }
        if island_ok "$out" && [ -z "$running" ] && printf '%s' "$top" | grep -q 'org.openfall.fixture/.Page'; then break; fi
        [ "$attempt" -lt 15 ] || { record_fail decline-cleanup "$out $top service=${running:-absent}"; return 1; }
        sleep 0.5
    done
    echo "record passed"
}
start_projection() {
    allow=
    top=
    for attempt in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do
        started=$(broadcast_island record-started 2>&1) || { record_fail start "$started"; return 1; }
        if island_ok "$started"; then return 0; fi
        top=$(resumed) || { record_fail activity "$top"; return 1; }
        if printf '%s' "$top" | grep -q MediaProjection; then
            allow=$(broadcast_island record-allow 2>&1) || { record_fail consent-click "$allow"; return 1; }
        fi
        sleep 0.25
    done
    record_fail consent-start "$started $top ${allow:-no consent click attempted}"
}
videos() {
    rows=$(device shell "content query --uri content://media/external/video/media --projection _id:_size:duration --where \"relative_path='Movies/Openfall/' AND owner_package_name='org.openfall' AND is_pending=0 AND mime_type='video/mp4'\"" 2>&1) || {
        printf '%s\n' "$rows"; return 1;
    }
    parsed=$(printf '%s\n' "$rows" | tr -d '\r' | awk '
        /^No result found[.]$/ { next }
        /^Row: [0-9]+ _id=[0-9]+, _size=[^,]+, duration=[^,]+$/ {
            sub(/^Row: [0-9]+ _id=/,""); sub(/, _size=/," "); sub(/, duration=/," "); print; next
        }
        { exit 1 }
    ') || { printf '%s\n' "$rows"; return 1; }
    printf '%s' "$parsed"
}
record_saved() {
    page=$1
    case_name="record-saved $page"
    out=$(device shell pm grant org.openfall android.permission.POST_NOTIFICATIONS 2>&1) || { record_fail grant "$out"; return 1; }
    before=$(videos) || { record_fail query-before "$before"; return 1; }
    out=$(device shell am start -W -S -n org.openfall.fixture/.Page --es screen "$page" 2>&1) || { record_fail fixture "$out"; return 1; }
    size=$(device shell wm size 2>&1) || { record_fail display-size "$size"; return 1; }
    swipe=$(printf '%s\n' "$size" | awk '/size: [0-9]+x[0-9]+/ {
        split($NF,s,"x"); x=int(s[1]/2); start=int(s[2]*.78); end=int(s[2]*.32)
    } END { if (x>0 && end>0) print x,start,x,end,350 }')
    [ -n "$swipe" ] || { record_fail display-size "$size"; return 1; }
    out=$(broadcast_island record-three 2>&1) && island_ok "$out" || { record_fail request "$out"; return 1; }
    start_projection || return 1
    # Check for fresh frames before scrolling, including at the top of the large tree.
    n=0
    while [ "$n" -lt 24 ]; do
        frames=$(broadcast_island record-frames 2>&1) || { record_fail frames "$frames"; return 1; }
        if island_ok "$frames"; then break; fi
        case $frames in *'phase=none'*) break ;; esac
        n=$((n+1))
        sleep 0.15
    done
    if island_ok "$frames"; then
        out=$(device shell "for n in 1 2 3 4; do input swipe $swipe || exit 1; done" 2>&1) || { record_fail swipe "$out"; return 1; }
    fi
    n=0
    while :; do
        out=$(broadcast_island record-saved 2>&1) || { record_fail saved "$out"; return 1; }
        running=$(capture_service) || { record_fail service "$running"; return 1; }
        if island_ok "$out" && [ -z "$running" ]; then break; fi
        n=$((n+1))
        if [ "$n" -ge 20 ]; then
            if ! island_ok "$frames"; then record_fail frames "$frames"; fi
            record_fail stop-and-save "$out service=${running:-absent}"
            return 1
        fi
        sleep 0.35
    done
    after=$(videos) || { record_fail query-after "$after"; return 1; }
    video=$(printf '%s\n' "$after" | awk -v before="$before" '
        BEGIN { split(before,rows,"\n"); for (i in rows) { split(rows[i],fields," "); old[fields[1]]=1 } }
        NF && !($1 in old) { print }
    ')
    set -- $video
    [ "$#" = 3 ] || { record_fail new-video "before=[$before] after=[$after]"; return 1; }
    id=$1
    out=$(device shell content delete --uri "content://media/external/video/media/$id" 2>&1) || { record_fail delete "$out"; return 1; }
    remaining=$(videos) || { record_fail query-after-delete "$remaining"; return 1; }
    if printf '%s\n' "$remaining" | grep -q "^$id "; then record_fail delete "$out remaining=[$remaining]"; return 1; fi
    island_ok "$frames" || { record_fail frames "$frames"; return 1; }
    if ! { [ "$2" -gt 10000 ] && [ "$3" -ge 2000 ] && [ "$3" -le 6000 ]; } 2>/dev/null; then
        record_fail video-size-or-duration "id=$id bytes=$2 duration_ms=$3"; return 1
    fi
    echo "record-saved $page passed"
}
if [ "${2:-}" = record ]; then record; exit; fi
if [ "${2:-}" = record-saved ]; then record_saved list && record_saved long; exit; fi
failed=0
failures=
case ${2:-} in update|signin|closing) ;; *)
if ! record; then failed=1; failures="$failures record"; fi
if ! record_saved list; then failed=1; failures="$failures record-saved"; fi
if ! record_saved long; then failed=1; failures="$failures record-long"; fi
for page in list web form touch password secure dialog toast clock number doubletap emoji typing select_edit back settings phone_settings resume_file phone_triggers window_watch learn_watch facts fetch mini engine; do
    p0=$(date +%s)
    case $page in settings|phone_settings|resume_file|phone_triggers|window_watch|learn_watch|facts|fetch|mini) ;; *)
        activity=org.openfall.fixture/.Page
        if [ "$page" = secure ]; then activity='org.openfall.fixture/.Page\$Locked'; fi
        target_screen=$page
        if [ "$page" = typing ]; then target_screen=form; fi
        device shell am start -W -S -n "$activity" --es screen "$target_screen" >/dev/null
    esac
    if [ "$page" = learn_watch ]; then (sleep 4; device shell input text Clouds) & fi
    result=$(device shell am broadcast -n org.openfall/.Check --es screen "$page")
    dt=$(( $(date +%s) - p0 ))
    case "$result" in
        *'result=71'*) echo "$page passed (${dt}s)" ;;
        *) echo "$page failed (${dt}s)" >&2; failed=1; failures="$failures $page" ;;
    esac
done;; esac
look() { device shell am broadcast -n org.openfall/.Check --es screen "$1" | grep -q 'result=71'; }
keypath() {
    for right in POST_NOTIFICATIONS RECORD_AUDIO; do device shell pm grant org.openfall android.permission.$right; done
    look reminder || { echo "reminder failed" >&2; return 1; }
    keep wrong null || return 1
    for pair in sk-or-pretend:OPENROUTER sk-ant-pretend:ANTHROPIC AIza-pretend:GEMINI; do
        keep "${pair%:*}" "${pair#*:}" && engine && one good || return 1
        island end || return 1
        echo "${pair#*:} passed"
    done
    keep sk-pretend OPENAI && engine || return 1
    # A touch beside the island, by the system and not by Openfall, counts as the person.
    device shell input tap 540 1500
    look touched || { echo "touched failed" >&2; return 1; }
    look idle || { echo "idle failed" >&2; return 1; }
    await live || return 1
    await live-check || return 1
    look pressed || { echo "live pressed nothing" >&2; return 1; }
    island live-off || return 1
    echo "live voice passed"
    # The real service answers that it does not know this key: the encrypted way there works.
    if device shell ping -c 1 -W 3 api.openai.com >/dev/null 2>&1; then
        page
        await live-tls && await live-refused || return 1
        island live-off || return 1
        echo "live voice connection passed"
    else echo "live voice connection skipped, no network"; fi
    game play-slow circles && game play-fast runner || return 1
    page
    for test in good 401; do one "$test" || return 1; done
    repair || return 1
    for test in 403 404 quota 429 500 cut network offline; do one "$test" || return 1; done
    island end
}
# Two games by a pretend model: one with single pictures, one with the screen as it is drawn.
game() {
    device shell am start -W -S -n org.openfall.fixture/.Page --es screen "$2" >/dev/null
    await "$1" && await play-asks || return 1
    if [ "$1" = play-fast ]; then await play-allow || return 1
    else sleep 1; device shell input keyevent KEYCODE_BACK; fi
    await play-check || return 1
    echo "$1 passed"
}
await() {
    n=0
    until island "$1"; do
        n=$((n+1))
        if [ "$n" -ge 25 ]; then echo "$1 timed out: $(broadcast_island "$1" | tail -1)" >&2; return 1; fi
        sleep 1
    done
}
# Paste a key and see whose it was taken for.
keep() {
    device shell am start -W -n org.openfall/.Main --ei page 6 >/dev/null
    island "save-$1" || return 1
    n=0
    until island "has-$2"; do
        n=$((n+1))
        if [ "$n" -ge 10 ]; then echo "key $1 was not taken for $2" >&2; return 1; fi
        sleep 0.5
    done
}
engine() {
    device shell am start -W -n org.openfall/.Main --ei page 4 >/dev/null
    island start || return 1
    sleep 1
    device shell input keyevent KEYCODE_HOME
    page
}
page() { device shell am start -W -S -n org.openfall.fixture/.Page --es screen engine --ez verify true >/dev/null; }
# After a refused key: a good one is put in, and what was asked is offered once more.
repair() {
    island repair && keep sk-pretend OPENAI && await offered || return 1
    page
    island again && await check || return 1
    device shell am broadcast -n org.openfall/.Check --es screen pressed | grep -q 'result=71' || { echo "asked again, but nothing was pressed" >&2; return 1; }
    echo "key repaired passed"
}
one() {
    test=$1
    n=0
    # A window that has just opened needs a moment.
    until island "$test"; do
        n=$((n+1))
        if [ "$n" -ge 5 ]; then echo "$test did not start" >&2; return 1; fi
        sleep 1
    done
    if [ "$test" = good ]; then
        sleep 1
        device shell input text Please%sfind%sthe%sstar%scontrol%son%sthis%sscreen%sand%sswitch%sit%son%sfor%sme
        device shell input keyevent KEYCODE_ENTER
    fi
    n=0
    until island check; do
        n=$((n+1))
        if [ "$n" -ge 35 ]; then echo "$test timed out" >&2; return 1; fi
        sleep 1
    done
    if [ "$test" = good ]; then
        device shell am broadcast -n org.openfall/.Check --es screen pressed | grep -q 'result=71' || return 1
    fi
    echo "key path $test passed"
}
# The app replaces itself by the same one, offered as a newer version. Android asks once.
renew() {
    keep sk-pretend OPENAI || return 1
    seal=$(java android/tests/Seal.java sign build/update-check.key v9.0.0 build/openfall-check.apk)
    installed() { device shell dumpsys package org.openfall | grep -m1 lastUpdateTime; }
    # Google's scan asks whether the app may be sent to it; not from here.
    device shell pm disable-user com.android.vending >/dev/null 2>&1 || :
    device shell appops set org.openfall REQUEST_INSTALL_PACKAGES allow
    device shell am start -W -n org.openfall/.Main --ei page 5 >/dev/null
    before=$(installed)
    device shell am broadcast -n org.openfall/.Check --es island update-look --es list "${seal% *}" --es seal "${seal#* }" | grep -q 'result=71' || return 1
    await update-found && island update-other && await update-refused || return 1
    [ "$(installed)" = "$before" ] || { echo "a changed file was installed" >&2; return 1; }
    island update-good && await update-asked || return 1
    n=0
    while [ "$(installed)" = "$before" ]; do
        n=$((n+1))
        if [ "$n" -ge 20 ]; then echo "the update was not installed" >&2; return 1; fi
        sleep 1
        # The last button of the question: Update.
        if [ $((n%5)) = 2 ]; then for key in TAB TAB ENTER; do device shell input keyevent KEYCODE_$key; done; fi
    done
    # Its key, settings and rights are still there.
    await update-kept || return 1
    echo "update passed"
}
# The sign-in goes through Chrome, which must not greet a new person first.
ai_page() { device shell am start -W -n org.openfall/.Main --ei page 3 >/dev/null; sleep 1; }
signin() {
    for right in POST_NOTIFICATIONS RECORD_AUDIO; do device shell pm grant org.openfall android.permission.$right; done
    device shell 'echo "_ --disable-fre --no-default-browser-check --no-first-run" > /data/local/tmp/chrome-command-line'
    device shell am set-debug-app --persistent com.android.chrome
    device shell am force-stop com.android.chrome
    ai_page
    island sign-rules || { echo "a wrong sign-in counted" >&2; return 1; }
    for no in sign-no sign-forged; do
        ai_page
        island $no && await signed-not || { broadcast_island signed-not >&2; return 1; }
    done
    ai_page
    island sign-plan && await signed-plan || { broadcast_island signed-plan >&2; return 1; }
    resumed | grep -q org.openfall/ || { echo "it did not come back from the browser" >&2; return 1; }
    engine
    island plan-ask && await plan-check || { broadcast_island plan-check >&2; return 1; }
    device shell am broadcast -n org.openfall/.Check --es screen pressed | grep -q 'result=71' || { echo "nothing was pressed" >&2; return 1; }
    island end
    ai_page
    island sign-router && await signed-router || { broadcast_island signed-router >&2; return 1; }
    island forget
    device shell am clear-debug-app
    echo "sign-in passed"
}
# Opened and closed by a spoken word, without an AI. The second time there is nothing to close, and both
# times the person is back where they were.
closing() {
    for right in POST_NOTIFICATIONS RECORD_AUDIO; do device shell pm grant org.openfall android.permission.$right; done
    device shell am start -W -n org.openfall/.Main --ei page 4 >/dev/null; sleep 1
    await begin || return 1
    device shell input keyevent KEYCODE_HOME; sleep 1
    for pair in heard-open:said-open heard-close:said-closed heard-close:said-absent; do
        island ${pair%:*} && await ${pair#*:} || { echo "${pair#*:} did not come" >&2; return 1; }
        sleep 1
    done
    resumed | grep -q NexusLauncherActivity || { echo "the recent apps stayed open" >&2; return 1; }
    device shell dumpsys activity activities | grep -q 'A=[0-9]*:com.android.chrome' && { echo "Chrome is still there" >&2; return 1; }
    island end
    echo "closing passed"
}
if [ "${2:-}" = update ]; then renew; exit; fi
if [ "${2:-}" = signin ]; then signin; exit; fi
if [ "${2:-}" = closing ]; then closing; exit; fi
if ! closing; then failed=1; failures="$failures closing"; fi
if ! signin; then failed=1; failures="$failures signin"; fi
if ! keypath; then failed=1; failures="$failures keypath"; fi
if ! renew; then failed=1; failures="$failures update"; fi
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
