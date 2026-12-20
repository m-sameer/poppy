# Installing & Using Poppy on Android

Poppy on Android requires **zero runtime permissions** and works system-wide via Android's standard `ACTION_PROCESS_TEXT` text-selection menu (**Android 8.0 / API 26+**).

---

## 1. Install the App

### Option A: Download APK from GitHub Releases
1. Download the latest APK from [GitHub Releases](https://github.com/m-sameer/poppy/releases) (or track updates automatically with [Obtainium](https://obtainium.imranr.dev/)).
2. Install the APK on your Android device (ARM64 `arm64-v8a` or `x86_64` emulator).

### Option B: Build from Source
```bash
# 1. Build offline packs
for lang in de en ar fa ur; do
  python3 -m data_pipeline.build_pack --lang "$lang"
done

# 2. Build Rust .so libraries + Kotlin UniFFI bindings
./scripts/build-android.sh

# 3. Assemble APK
cd apps/android
ANDROID_HOME="$HOME/Library/Android/sdk" ./gradlew assembleDebug
```

---

## 2. Offline Language Packs

Poppy stores extracted language packs in `filesDir/packs/<lang>.pack/` (never compressed inside the APK's `androidResources` so SQLite and BurntSushi `.fst` files can be `mmap`'d directly).

- Open the **Poppy** app once to verify loaded packs or import `<lang>.pack/` directories.
- Each pack is strictly `< 40 MB` and includes its own `LICENSE-<lang>.txt` and `manifest.json`.

---

## 3. Usage

1. Long-press to select any word in Chrome, Firefox, PDF readers, e-book readers, messaging apps, or notes.
2. In the floating Android text-selection toolbar, tap **Poppy** (you may need to tap the `⋮` overflow button on some OEM skins).
3. A translucent Jetpack Compose bottom sheet slides up over the current app showing ranked morphological parses, BiDi-isolated RTL/LTR morpheme chips, stacked Arabic `Root` + `Pattern` badges, glosses, and UniMorph 4.0 tags.
4. Swipe down or tap outside to return immediately to your app.
