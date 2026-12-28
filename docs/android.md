# Openfall on Android

For Android 11 or later on a 64-bit ARM phone. This is a development build.

## Build and install by hand

On macOS or Linux, use JDK 17, the Android SDK with platform 35 or newer,
build tools, platform tools, NDK 27, zip and Rust with the
`aarch64-linux-android` target. Set `ANDROID_HOME` to the SDK. The build
uses the locked Cargo dependencies and needs them cached already.

From the repository root, with your own test phone connected for USB debugging, run

```sh
sh scripts/package-android.sh
adb install build/openfall.apk
```

The script makes a new debug signing key on each build. A differently signed
build cannot replace the installed copy. Uninstalling erases local settings and the saved key.

## Platform and distribution limits

The manifest uses target SDK 35 even when built with a newer SDK. Test background
launches on Android 16 and 17 before release. A foreground service alone gives
no right to open activities. Notification and tile taps use explicit, immutable
pending intents. Openfall does not delegate its own background launch privileges.
Android 17 also requires sender opt-in for background launches through
[IntentSender.sendIntent](https://developer.android.com/guide/components/activities/secure-bal).

Work declares [specialUse and microphone](https://developer.android.com/develop/background-work/services/fgs/service-types).
Start a voice task with Openfall visible and microphone permission granted.
Android can reject a background microphone start even with permission.
Typed tasks use only specialUse on Android 14 and later.

This build is for manual installation. [Google Play’s accessibility policy](https://support.google.com/googleplay/android-developer/answer/10964491)
prohibits general autonomous planning and execution through accessibility.
The general agent falls outside the narrow deterministic automation exception.
Do not claim accessibility-tool status for this build.

## Try it

Open Openfall and follow setup. Accessibility is powerful. This service can
notice which app changed windows, list launchable apps, open apps and pages,
read controls and text (including web content) in the active window,
tap, long press, type, set text, press Enter, scroll, swipe, drag, show progress
over apps, go Home or Back and show notifications or recent apps. Turn it off
in Android Accessibility to revoke access.

Before reading a window for the first time (and again when the window id or
activity changes), Openfall takes one temporary screenshot to check whether the
window is protected (using `takeScreenshotOfWindow` on Android 14+ or a display
check on Android 11–13). That check image is dropped immediately and never saved
or sent. Secure windows and any window whose protection cannot be verified are
blocked. Password fields (`isPassword`, `accessibilityDataSensitive` on 14+),
card number, code and PIN fields, the lock screen, permission and installer dialogs,
Accessibility, device administration and credential pages, Openfall itself
and apps on the keep-out list are excluded. Ordinary Settings pages and the notification shade remain usable.
While idle, the service listens for window changes so it can identify protected
activities. It subscribes to content, scroll and input changes during work.

Every press and text entry goes through the same consent rules as on desktop
(paying, sending, deleting, calling and buying ask first). Controls that move,
change text or belong to another window are refused until observed again.

Offline commands use exact matches: “open settings”, “go home”, “go back”,
“show recent apps”, “show notifications”, “open alarms”, “set alarm for 07:30”,
“dial ...” or “share ...”. Dialing and sharing ask first and open Android’s
dialer or chooser so you finish the call or send yourself. For general multi-step
tasks across apps, choose an OpenAI API key in Setup. Requests, control text and
— only when controls are insufficient on Android 14+ and never for a secure or
blocked window — a separate window image can then go to that provider and incur
charges. Android Keystore protects the saved key, which stays out of backups.
Choose offline in Setup to remove it. Computer pairing is unavailable.

## Emulator check

To verify reading, actions, secure windows and screenshots against a fresh,
unlocked ARM64 Android 14+ emulator without a model or network:

```sh
sh scripts/check-android-device.sh emulator-5554
```

Only the explicit `package-android.sh --device-test` build includes the diagnostic receiver
and fixture. It writes `openfall-check.apk` separately from `openfall.apk`.
The script refuses anything that is not a clean emulator, installs debug test
builds, runs the checks, and restores settings and removes both APKs on exit.

Add the tile in Quick Settings, long press the launcher icon and drag **Ask Openfall**
to Home, assign the Accessibility shortcut, or choose the assistant role where offered.
With microphone access, the tile and Accessibility button start listening.
For launcher, shortcut and assistant launches, tap Listen. Type to interrupt. Android speech
recognition may use the network when on-device recognition is unavailable, even
with the offline agent. During voice tasks, say “stop” or add a detail. Recognition
quality and languages depend on the phone. Stop and spoken yes/no use English.
Use the buttons when speech is unavailable. Approval questions use a local
speech voice where available. Unlock to continue. Unanswered prompts expire.

Allow notifications for a quiet Stop control and tap the notification to return
to the full question. The black progress and reply bubbles let touches pass through
but may hide part of the screen. The microphone closes when work ends.
