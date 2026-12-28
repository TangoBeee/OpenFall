#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p target/person
javac --release 11 -encoding UTF-8 -d target/person android/src/org/openfall/Turn.java android/src/org/openfall/Envelope.java android/tests/PersonTest.java
java -ea -cp target/person org.openfall.PersonTest
