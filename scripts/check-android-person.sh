#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
jar=$(ls "$sdk"/platforms/android-3?/android.jar 2>/dev/null | tail -1)
[ -n "$jar" ] || { echo "The Android SDK is needed: set ANDROID_HOME" >&2; exit 1; }
mkdir -p target/person
javac --release 11 -cp "$jar" -encoding UTF-8 -d target/person android/src/org/openfall/Turn.java android/src/org/openfall/Meaning.java android/src/org/openfall/Envelope.java android/tests/PersonTest.java android/src/org/openfall/Provider.java android/src/org/openfall/Ai.java android/tests/ProviderTest.java android/src/org/openfall/Endpoint.java android/src/org/openfall/SignIn.java android/tests/SignInTest.java
java -ea -cp "target/person:$jar" org.openfall.PersonTest
java -ea -cp "target/person:$jar" org.openfall.ProviderTest
java -ea -cp "target/person:$jar" org.openfall.SignInTest
