#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MACOS_DIR="$REPO_ROOT/apps/macos"
APP_BUNDLE="$MACOS_DIR/build/Poppy.app"

echo "==> Building Poppy macOS executable (release)"
swift build --package-path "$MACOS_DIR" --build-system native -c release --product Poppy

BIN_PATH="$(swift build --package-path "$MACOS_DIR" --build-system native -c release --product Poppy --show-bin-path)/Poppy"

echo "==> Assembling $APP_BUNDLE"
rm -rf "$APP_BUNDLE"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources/packs"

cp "$BIN_PATH" "$APP_BUNDLE/Contents/MacOS/Poppy"
cp "$MACOS_DIR/Resources/Info.plist" "$APP_BUNDLE/Contents/Info.plist"

# Copy compiled offline language packs as external data resources (never embedded in binary).
for pack in "$REPO_ROOT"/packs/*.pack; do
  if [[ -d "$pack" ]]; then
    cp -R "$pack" "$APP_BUNDLE/Contents/Resources/packs/"
  fi
done

echo "==> Bundled: $APP_BUNDLE"
echo "    Launch with: open \"$APP_BUNDLE\""
