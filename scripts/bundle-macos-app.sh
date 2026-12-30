#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MACOS_DIR="$REPO_ROOT/apps/macos"
APP_BUNDLE="$MACOS_DIR/build/Poppy.app"

echo "==> Building Poppy macOS executable (release, arm64 + x86_64)"
BINARIES=()
for arch in arm64 x86_64; do
  BUILD=(swift build --package-path "$MACOS_DIR" --build-system native -c release --arch "$arch" --product Poppy)
  "${BUILD[@]}"
  BINARIES+=("$("${BUILD[@]}" --show-bin-path)/Poppy")
done

echo "==> Assembling $APP_BUNDLE"
rm -rf "$APP_BUNDLE"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources/packs"

lipo -create "${BINARIES[@]}" -output "$APP_BUNDLE/Contents/MacOS/Poppy"
cp "$MACOS_DIR/Resources/Info.plist" "$APP_BUNDLE/Contents/Info.plist"
cp "$MACOS_DIR/Resources/AppIcon.icns" "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
cp "$MACOS_DIR/Resources/StatusBarIcon.png" "$APP_BUNDLE/Contents/Resources/StatusBarIcon.png"
cp "$MACOS_DIR/Resources/StatusBarIcon@2x.png" "$APP_BUNDLE/Contents/Resources/StatusBarIcon@2x.png"

cp -R "$REPO_ROOT/assets/fonts" "$APP_BUNDLE/Contents/Resources/fonts"
cp "$REPO_ROOT/LICENSE" "$REPO_ROOT/THIRD_PARTY_NOTICES.md" "$APP_BUNDLE/Contents/Resources/"

# Bundle universal2 ONNX Runtime library for Bayan Arabic TTS, AraBERTv02 DP, and Persian Opus-MT.
if [[ -f "$MACOS_DIR/Frameworks/OnnxRuntime/libonnxruntime.dylib" ]]; then
  mkdir -p "$APP_BUNDLE/Contents/Frameworks"
  cp "$MACOS_DIR/Frameworks/OnnxRuntime/libonnxruntime.dylib" "$APP_BUNDLE/Contents/Frameworks/libonnxruntime.dylib"
fi

# Copy compiled offline language packs as external data resources (never embedded in binary).
for pack in "$REPO_ROOT"/packs/*.pack; do
  if [[ -d "$pack" ]]; then
    cp -R "$pack" "$APP_BUNDLE/Contents/Resources/packs/"
  fi
done

# Ad-hoc sign the bundle with its CFBundleIdentifier so Info.plist is bound
# and macOS TCC (Accessibility permission) can reliably match the running app.
# The designated requirement is identifier-based (not the default cdhash):
# ad-hoc builds otherwise get a new cdhash every rebuild, silently
# invalidating the user's Accessibility grant after each reinstall
# (Settings still shows Poppy enabled, but AXIsProcessTrusted fails).
echo "==> Code-signing $APP_BUNDLE (ad-hoc, identifier org.poppy.macos, stable DR)"
REQ_FILE="$(mktemp /tmp/poppy-designated-req.XXXXXX)"
trap 'rm -f "$REQ_FILE"' EXIT
printf 'designated => identifier "org.poppy.macos"\n' > "$REQ_FILE"
codesign --force --deep --sign - --identifier org.poppy.macos -r "$REQ_FILE" "$APP_BUNDLE"

echo "==> Bundled: $APP_BUNDLE"
echo "    Launch with: open \"$APP_BUNDLE\""
