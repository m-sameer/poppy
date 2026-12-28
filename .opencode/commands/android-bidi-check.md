---
description: Build Android debug APK, trigger ACTION_PROCESS_TEXT with a word, and visually inspect the screenshot
---

1. Run `./scripts/build-android.sh && (cd apps/android && ./gradlew installDebug)`.
2. Trigger Poppy on the running emulator with:
   `adb shell am start -a android.intent.action.PROCESS_TEXT -t text/plain --es android.intent.extra.PROCESS_TEXT "$ARGUMENTS"`
3. Wait 2 seconds and capture `/tmp/poppy-android-check.png` via `adb exec-out screencap -p > /tmp/poppy-android-check.png`.
4. Read `/tmp/poppy-android-check.png` and inspect for clipped Nastaliq ascenders/descenders, reversed RTL morpheme chip order, or overlapping Semitic Root/Pattern badges. Fix any defect and re-capture until clean.

Then run /android-bidi-check وزیرِاعظم or /android-bidi-check وبكتابهم inside opencode.
