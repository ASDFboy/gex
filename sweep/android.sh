#!/bin/bash
mkdir -p shots; adb logcat -G 16M; adb shell settings put secure immersive_mode_confirmations confirmed
for apk in "$@"; do app=$(aapt dump badging "$apk" | sed -n "s/^package: name='\([^']*\)'.*/\1/p"); n=${app##*.}
 adb install -r "$apk"; sleep 8; adb logcat -c; adb shell am start -n $app/android.app.NativeActivity >/dev/null
 for i in $(seq 110); do sleep 5; adb logcat -d > shots/$n.txt; grep -aq "SWEEP DONE\|ALL DONE" shots/$n.txt && break; adb shell pidof $app >/dev/null || break; done
 adb exec-out screencap -p > shots/$n.png
 echo "== $n $((i*5)) s, last: $(grep -a STEP shots/$n.txt | tail -1 | cut -c1-200) $(grep -aq "SWEEP DONE\|ALL DONE" shots/$n.txt && echo DONE)"
 adb shell pidof $app >/dev/null || echo "PROBLEM: not running"
 grep -aE "panicked|RustPanic|ANR in|FATAL EXCEPTION|Fatal signal|isn't a command|refused|stopped because|Abort message|#[0-9]+ pc" shots/$n.txt | cut -c1-300 | head -40
 adb uninstall $app >/dev/null; done; true
