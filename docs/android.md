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

## Try it

Open Openfall and follow setup. Accessibility is powerful. This service can
notice which app changed windows, list launchable apps, open apps and pages,
show progress over apps, go Home or Back and show notifications or recent apps.
It does not request window contents, take screenshots, type into other apps or
press their buttons. Turn it off in Android Accessibility to revoke access.

Try “open settings”, “go home” or type “set alarm for 07:30”.
Dialing and sharing ask first and open Android’s dialer or chooser.
You finish the call or send yourself. General in-app control is unavailable.
Offline commands use exact matches. For more requests you can choose an OpenAI
API key. Requests and task context can then go to that provider and incur charges.
Android Keystore protects the saved key, which stays out of backups.
Choose offline in Setup to remove it. Computer pairing is unavailable.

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
