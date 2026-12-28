#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p target/control
javac --release 11 -encoding UTF-8 -d target/control android/src/org/openfall/Control.java android/src/org/openfall/WindowRead.java android/tests/ControlTest.java
java -ea -cp target/control org.openfall.ControlTest
