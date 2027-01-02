#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RSVG="/opt/homebrew/bin/rsvg-convert"
ICONUTIL="/usr/bin/iconutil"

MARK_SVG="$REPO_ROOT/assets/brand/poppy-mark.svg"
MONO_SVG="$REPO_ROOT/assets/brand/poppy-mark-monochrome.svg"
MACOS_RES="$REPO_ROOT/apps/macos/Resources"
FASTLANE_IMG="$REPO_ROOT/apps/android/fastlane/metadata/android/en-US/images"

if [[ ! -x "$RSVG" ]]; then
  echo "error: rsvg-convert not found at $RSVG" >&2
  exit 1
fi
if [[ ! -x "$ICONUTIL" ]]; then
  echo "error: iconutil not found at $ICONUTIL" >&2
  exit 1
fi

echo "==> Drawing the vector files"
python3 "$REPO_ROOT/scripts/brand.py"

mkdir -p "$MACOS_RES" "$FASTLANE_IMG"

ICONSET_DIR="$(mktemp -d)/AppIcon.iconset"
mkdir -p "$ICONSET_DIR"
trap 'rm -rf "$(dirname "$ICONSET_DIR")"' EXIT

echo "==> Rendering macOS AppIcon.iconset (all 10 sizes)"
for size in 16 32 128 256 512; do
  "$RSVG" -w "$size" -h "$size" "$MARK_SVG" -o "$ICONSET_DIR/icon_${size}x${size}.png"
  double=$((size * 2))
  "$RSVG" -w "$double" -h "$double" "$MARK_SVG" -o "$ICONSET_DIR/icon_${size}x${size}@2x.png"
done

echo "==> Packaging $MACOS_RES/AppIcon.icns"
"$ICONUTIL" -c icns "$ICONSET_DIR" -o "$MACOS_RES/AppIcon.icns"

echo "==> Rendering macOS template status bar icons"
"$RSVG" -w 18 -h 18 "$MONO_SVG" -o "$MACOS_RES/StatusBarIcon.png"
"$RSVG" -w 36 -h 36 "$MONO_SVG" -o "$MACOS_RES/StatusBarIcon@2x.png"

echo "==> Rendering Android Fastlane 512x512 icon"
"$RSVG" -w 512 -h 512 "$MARK_SVG" -o "$FASTLANE_IMG/icon.png"

echo "==> Done building brand assets:"
ls -lh "$MACOS_RES/AppIcon.icns" "$MACOS_RES/StatusBarIcon.png" "$MACOS_RES/StatusBarIcon@2x.png" "$FASTLANE_IMG/icon.png"
