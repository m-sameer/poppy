# Installing & Using Poppy on macOS

Poppy runs as a lightweight menu-bar app (`LSUIElement = true`) on Apple Silicon (`arm64`) and Intel (`x86_64`) Macs running **macOS 13 (Ventura)** or later.

---

## 1. Install `Poppy.app`

### Option A: Homebrew (Recommended)

```bash
# Install the macOS menu-bar app
brew install --cask m-sameer/poppy/poppy

# Optional: install the headless CLI (morph-cli)
brew install m-sameer/poppy/poppy-cli
```

### Option B: Download from GitHub Releases

1. Download `Poppy-macos-universal.zip` and the language packs you want (`de`, `en`, `ar`, `fa`, `ur` `.poppypack.zip`) from the [GitHub Releases](https://github.com/m-sameer/poppy/releases) page.
2. Unzip `Poppy-macos-universal.zip` and move `Poppy.app` into `/Applications/`.
3. If macOS Gatekeeper warns that the app is unsigned on first launch, run:
   ```bash
   xattr -cr /Applications/Poppy.app
   ```
   Then launch `Poppy.app`.

### Option C: Build from Source

```bash
# 1. Build offline packs
for lang in de en ar fa ur; do
  python3 -m data_pipeline.build_pack --lang "$lang"
done

# 2. Build universal MorphCore.xcframework & Poppy.app
./scripts/build-macos.sh
./scripts/bundle-macos-app.sh
open apps/macos/build/Poppy.app
```

---

## 2. Install Offline Language Packs

Unzip any `<lang>.poppypack.zip` archives into Poppy's packs directory (or point Poppy's menu-bar **Packs Folder** setting at your local `packs/` directory):

```text
~/Library/Application Support/Poppy/packs/
├── de.pack/
├── en.pack/
├── ar.pack/
├── fa.pack/
└── ur.pack/
```

Every pack is loaded dynamically from disk via `mmap` with zero network access.

---

## 3. Grant Accessibility Permission

Poppy uses the macOS Accessibility API (`AXUIElement`) to read the selected word and surrounding sentence when you press the global hotkey (`⌘⇧D`):

1. Open **System Settings → Privacy & Security → Accessibility**.
2. Click **+** and enable **Poppy**.
3. If an app (such as a PDF viewer or Electron app) does not expose `AXSelectedText`, Poppy falls back to a safe `⌘C` clipboard snapshot that immediately restores your previous clipboard contents and **always skips secure password fields**.

> **Troubleshooting ("Accessibility Permission Needed" even after granting it):**
> Unsigned/ad-hoc-signed macOS apps change their code-directory hash when updated or rebuilt, which can leave a stale entry in macOS Accessibility settings. Remove Poppy from **System Settings → Privacy & Security → Accessibility** (click **−**), run:
>
> ```bash
> tccutil reset Accessibility org.poppy.macos
> ```
>
> quit and relaunch `/Applications/Poppy.app`, then re-enable **Poppy** in Accessibility settings.

---

## 4. Usage

- Highlight any word in Safari, Notes, Preview, VS Code, or any other app.
- Press **`⌘ + ⇧ + D`** (default global hotkey).
- A non-activating floating popup appears beside your selection without stealing window focus.
- Press **`Esc`** or click outside to dismiss.
