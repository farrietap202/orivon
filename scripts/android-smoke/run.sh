#!/usr/bin/env bash
# Runs inside the emulator job: installs the debug app, pairs it with the fake PC, opens every tab,
# saves screenshots in shots/ and fails if the office tab is a flat colour.
set -uo pipefail
cd "$(dirname "$0")/../.."
mkdir -p shots
node scripts/android-smoke/fake-pc.mjs > shots/fake-pc.log 2>&1 &
adb reverse tcp:47821 tcp:47821
adb install -r apps/android/app/build/outputs/apk/debug/app-debug.apk
adb shell dumpsys package com.google.android.webview | grep -m1 versionName | tee shots/webview.txt
adb shell settings put global hide_error_dialogs 1
adb logcat -c
adb shell am start -W -n com.orivon.remote/.SmokeActivity --es endpoint http://127.0.0.1:47821 --es token smoke
sleep 12
for i in 0 1 2 3 4 5 6; do
  adb shell am force-stop com.orivon.remote
  adb shell am start -W -n com.orivon.remote/.SmokeActivity --es endpoint http://127.0.0.1:47821 --es token smoke --ei tab $i
  sleep $([ "$i" = 3 ] || [ "$i" = 5 ] && echo 25 || echo 10)
  adb exec-out screencap -p > "shots/tab_$i.png"
done
adb logcat -d | grep -iE "orivon|chromium|AndroidRuntime" | tail -200 > shots/logcat.txt
grep -q "GET /api/v1/office" shots/fake-pc.log || { echo "The office tab never opened"; exit 1; }
set -e
node scripts/android-smoke/check-office.mjs shots/tab_3.png
grep -q "GET /api/v1/plan" shots/fake-pc.log || { echo "The calendar never asked for the week"; exit 1; }
node scripts/android-smoke/check-office.mjs shots/tab_5.png 12 0.95
node scripts/android-smoke/check-office.mjs shots/tab_6.png 12 0.95
# Without moving icons the screen can be read by the test
for k in window_animation_scale transition_animation_scale animator_duration_scale; do adb shell settings put global $k 0; done
# The owner takes a video out of the calendar from the phone: the order must reach the PC, once.
adb shell am force-stop com.orivon.remote
adb shell am start -W -n com.orivon.remote/.SmokeActivity --es endpoint http://127.0.0.1:47821 --es token smoke --ei tab 5
sleep 15
node scripts/android-smoke/tap.mjs "La historia secreta" || { adb exec-out screencap -p > shots/tap_fail.png; exit 1; }
sleep 2
node scripts/android-smoke/tap.mjs "Quitar del calendario" 256 1088 || { adb exec-out screencap -p > shots/tap_fail.png; exit 1; }
sleep 1
node scripts/android-smoke/tap.mjs "Sí, quitar" 195 1423 || { adb exec-out screencap -p > shots/tap_fail.png; exit 1; }
sleep 3
adb exec-out screencap -p > shots/removed.png
n=$(grep -c "POST /api/v1/plan/slot/.*/remove" shots/fake-pc.log || true)
[ "$n" = 1 ] || { echo "The order to remove a video reached the PC $n times"; exit 1; }
