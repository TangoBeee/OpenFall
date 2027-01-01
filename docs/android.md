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

The first build makes a debug signing key and keeps it as `build/android-debug.p12`, so the next
build installs over the last one. For a release give the permanent key and a file with its password:

```sh
OPENFALL_ANDROID_KEYSTORE=/path/key.p12 OPENFALL_ANDROID_PASSWORD_FILE=/path/password sh scripts/package-android.sh
```

Keep that key safe and out of the repository: Android refuses an update signed with another one, and
uninstalling erases local settings and the saved key. The version comes from the engine's Cargo.toml.

## Platform and distribution limits

The manifest uses target SDK 35 even when built with a newer SDK. Test background
launches on Android 16 and 17 before release. A foreground service alone gives
no right to open activities. Notification and tile taps use explicit, immutable
pending intents. Openfall does not delegate its own background launch privileges.
Android 17 also requires sender opt-in for background launches through
[IntentSender.sendIntent](https://developer.android.com/guide/components/activities/secure-bal).

Work declares [specialUse and microphone](https://developer.android.com/develop/background-work/services/fgs/service-types).
Android starts the microphone only from a visible window, so a see-through one
opens for that moment and closes again.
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
(paying and buying ask first; what you ask for in plain words, such as a message to Ana, is done). Controls that move,
change text or belong to another window are refused until observed again.

Offline commands use exact matches: “open settings”, “go home”, “go back”,
“show recent apps”, “show notifications”, “open alarms”, “set an alarm for 7:30”,
“dial ...” or “share ...”. Dialing and sharing ask first and open Android’s
dialer or chooser so you finish the call or send yourself. For general multi-step
tasks across apps, sign in with ChatGPT or OpenRouter in
Setup, or paste a key of your own from OpenRouter, OpenAI, Anthropic or Gemini. The
sign-in happens in your browser, so Openfall never sees a password; with ChatGPT it
counts towards your plan's limits, and **Sign out** ends it. A pasted key is tried once, and a pasted key also tells which service it belongs to. Requests, control text and
— only when controls are insufficient on Android 14+ and never for a secure or
blocked window — a separate window image can then go to that provider and incur
charges. Android Keystore protects the saved key, which stays out of backups.
Choose offline in Setup to remove it. The phone can be linked with your computers:
they share what Openfall remembers, and the phone can send a task to a computer.

## What it does on the phone

- Reads a whole web page or list, also what is out of view, so “the cheapest” is chosen
  from all of it. A page of 400 offers took 79 ms on the emulator.
- Types what you say into the field you are in, and changes text that you selected.
- Changes settings. Where Android keeps a switch for you, it opens the right page.
- Records the screen by voice; Android asks for your leave each time.
- Reminders, timed tasks, mini apps and research in the background.
- A job for hours ("your job today is …"), while the phone is unlocked.
- Starts a task when you open or leave an app, plug in the charger, run low on battery
  or lose the network, and tells you when the window you are in shows what you wait for.
- Learns a task by watching you do it once: say “watch me”, then “done”, then a name.
- Attaches your resume to a form, after you chose the file once.
- Talks through OpenAI Realtime or Gemini Live, if you switch on **Live voice** and use a key of
  theirs. What you say then goes to them as sound, which costs more. Tested with a pretend
  service, and with the real one only up to the check of the key.

It cannot close other apps, install apps without your tap, or enter passwords and card codes.
## Games

"Play this game" works for games by turns and for games that move by themselves. The agent writes a small program, and that program plays with one finger: it taps, swipes and drags on the glass without asking the agent for every move.

For fast games Android asks once per task whether Openfall may see the screen. If you say no, Openfall still plays, but sees only about three pictures a second. The program looks at these pictures on the phone; some of them go to your AI provider, so that it can plan. They are not saved. Other windows above the game are covered in grey first. Touch the game yourself and Openfall lets go.

What it cannot do: two fingers at once, turning the view in 3D games, and reading words from the picture inside such a program. It has been tested with two small games of our own on an Android 15 emulator, not yet on a real phone or with a real model.

[All functions by system](features.md#on-which-system).

## Updates

A build that names its repository (`OPENFALL_REPOSITORY`) and the public update key (`OPENFALL_UPDATE_KEY`) looks once a day whether there is a newer version, and shows **Update to …** at the top of the settings; one press fetches and installs it. **Look for new versions** switches that off. The list of files is signed, a file that does not match is thrown away, and Android itself accepts only an app with the same signing key. Your key, settings and permissions stay.

The first time, Android asks whether Openfall may install apps and whether you want the update. Google Play Protect may ask as well, whether it may scan an app that it has not seen before. A build of your own has neither value and never asks.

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

## The island

Setup is needed once. After it, everything happens on a small black island over
whatever app is open:

- Tap: type what you want.
- Hold: the settings of Openfall.
- The small wave on it: microphone on or off. It keeps listening in every app until
  you pause it.
- Swipe up: end the session. A small dot stays at the edge, tap it to start again
  (Settings can hide it).
- While it works, the island shows the present step and a stop button.

The dot is back after a restart of the phone and after an update, with the microphone
off. The same start is on the Quick Settings tile, the shortcut under the launcher
icon and the assistant gesture. In full-screen apps the island shrinks to the dot,
over protected windows it goes away, and it pauses while the phone is locked.

Speech is recognised on the phone only. If its speech files are missing, Android is
asked to get them. Without on-device recognition, type.

Plain commands such as “open Chrome” and “close Chrome” need no AI. Closing pushes the
app out of the recent apps, as a finger would.
Say “stop” to stop, or add a detail during a task. Stop and spoken yes/no use
English. Recognition quality and languages depend on the phone.
