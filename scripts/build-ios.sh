#!/usr/bin/env bash
#
# Builds the dual-platform MorphCoreFFI xcframework used by apps/ios and verifies the package:
#   1. Rust `morph-uniffi` static libs for macOS (universal), iOS simulator and iOS device.
#   2. UniFFI Swift/C bindings for the shared `MorphCoreFFI` module.
#   3. A single xcframework with three slices under one module name.
#   4. The host tooling (smoke runner + unit tests) and the `Poppy` iOS app on the simulator.
#
# The xcframework ships every platform under the single module `MorphCoreFFI` so the SwiftPM
# package can be built both for host tooling and for the iOS simulator from one reference:
#
#   * macos-arm64_x86_64   -> linked by the host smoke runner & unit tests.
#   * ios-arm64-simulator  -> linked by the `Poppy` app on the iOS simulator.
#   * ios-arm64            -> linked by the `Poppy` app on a physical device.
#
# Unlike the macOS script this also builds the `aarch64-apple-ios(-sim)` targets and assembles the
# simulator + device slices, and it finishes by building the app through `swift build --swift-sdk`.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

export MACOSX_DEPLOYMENT_TARGET="13.0"

# Pin the rustup toolchain's cargo/rustc on PATH ahead of any host-managed (e.g. Homebrew)
# standalone Rust. The cross-compile targets (x86_64-apple-darwin, aarch64-apple-ios[-sim]) ship
# their std only inside the rustup toolchain; a host-installed cargo otherwise falls back to a
# rustc without it and fails with "can't find crate for std". Mirrors the documented host recipe:
#   $HOME/.local/share/rustup/toolchains/<default>/bin/{rustc,cargo}
RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.local/share/rustup}"
DEFAULT_TC="$(rustup toolchain list 2>/dev/null | awk '/\(active/{print $1; exit}')"
[[ -z "$DEFAULT_TC" ]] && DEFAULT_TC="stable-aarch64-apple-darwin"
RUSTUP_TC_BIN="$RUSTUP_HOME/toolchains/$DEFAULT_TC/bin"
if [[ -x "$RUSTUP_TC_BIN/cargo" ]]; then
  export PATH="$RUSTUP_TC_BIN:$PATH"
fi

# Rust target  ->  xcframework slice identifier (the identifier is what SPM matches on).
DARWIN_TARGETS=("aarch64-apple-darwin" "x86_64-apple-darwin")   # host darwin (universal)
IOS_SIM_TARGET="aarch64-apple-ios-sim"                          # iOS simulator (arm64)
IOS_DEVICE_TARGET="aarch64-apple-ios"                           # iOS device (arm64)

OUT_SWIFT_DIR="$REPO_ROOT/apps/ios/Sources/Bridge/Generated"
XCFRAMEWORK_DIR="$REPO_ROOT/apps/ios/Frameworks/MorphCore.xcframework"
STAGE_DIR="$REPO_ROOT/target/ios-xcframework-stage"
# Input slices are staged OUTSIDE the xcframework output dir so that xcodebuild -create-xcframework
# can create the final slices under $XCFRAMEWORK_DIR without a path collision (a stale input .a in
# <xcframework>/<slice>/ would otherwise block xcodebuild from copying the library into that slice).
SLICE_STAGE="$STAGE_DIR/slices"
MACOS_SLICE="$SLICE_STAGE/macos-arm64_x86_64"
SIM_SLICE="$SLICE_STAGE/ios-arm64-simulator"
DEVICE_SLICE="$SLICE_STAGE/ios-arm64"

echo "==> Ensuring rustup targets are installed (re-adding to repair any corrupt std)"
for t in "${DARWIN_TARGETS[@]}" "$IOS_SIM_TARGET" "$IOS_DEVICE_TARGET"; do
  rustup target add "$t" >/dev/null 2>&1 || rustup target add "$t"
  echo "    $t"
done

echo "==> Building morph-uniffi (release) for ${DARWIN_TARGETS[*]} + iOS"
for t in "${DARWIN_TARGETS[@]}" "$IOS_SIM_TARGET" "$IOS_DEVICE_TARGET"; do
  echo "    $t"
  cargo build -p morph-uniffi --release --target "$t"
done

rm -rf "$STAGE_DIR" "$XCFRAMEWORK_DIR"
mkdir -p "$OUT_SWIFT_DIR" "$(dirname "$XCFRAMEWORK_DIR")" "$STAGE_DIR/headers" \
  "$MACOS_SLICE/Headers" "$SIM_SLICE/Headers" "$DEVICE_SLICE/Headers"

echo "==> Universal macOS static lib (lipo)"
lipo -create \
  "$REPO_ROOT/target/aarch64-apple-darwin/release/libmorph_uniffi.a" \
  "$REPO_ROOT/target/x86_64-apple-darwin/release/libmorph_uniffi.a" \
  -output "$STAGE_DIR/libmorph_uniffi.macos.a"

echo "==> Generating UniFFI bindings (host dylib)"
HOST_ARCH="$(uname -m)"
if [[ "$HOST_ARCH" == "arm64" ]]; then
  BINDGEN_LIB="$REPO_ROOT/target/aarch64-apple-darwin/release/libmorph_uniffi.dylib"
else
  BINDGEN_LIB="$REPO_ROOT/target/x86_64-apple-darwin/release/libmorph_uniffi.dylib"
fi

cargo run -p morph-uniffi --bin uniffi-bindgen -- generate \
  --library "$BINDGEN_LIB" \
  --language swift \
  --config "$REPO_ROOT/crates/morph-uniffi/uniffi.toml" \
  --out-dir "$STAGE_DIR/bindgen"

cp "$STAGE_DIR/bindgen/MorphCore.swift" "$OUT_SWIFT_DIR/MorphCore.swift"
cp "$STAGE_DIR/bindgen/MorphCoreFFI.h" "$STAGE_DIR/headers/MorphCoreFFI.h"
cp "$STAGE_DIR/bindgen/MorphCoreFFI.modulemap" "$STAGE_DIR/headers/module.modulemap"

echo "==> Assembling xcframework slices (shared module MorphCoreFFI)"
for h in "$STAGE_DIR/headers/"*; do
  cp "$h" "$MACOS_SLICE/Headers/" 2>/dev/null || true
done
cp "$STAGE_DIR/libmorph_uniffi.macos.a" "$MACOS_SLICE/libmorph_uniffi.a"
cp "$REPO_ROOT/target/$IOS_SIM_TARGET/release/libmorph_uniffi.a" "$SIM_SLICE/libmorph_uniffi.a"
cp "$REPO_ROOT/target/$IOS_DEVICE_TARGET/release/libmorph_uniffi.a" "$DEVICE_SLICE/libmorph_uniffi.a"
for dst in "$MACOS_SLICE" "$SIM_SLICE" "$DEVICE_SLICE"; do
  cp "$STAGE_DIR/headers/MorphCoreFFI.h" "$dst/Headers/MorphCoreFFI.h"
  cp "$STAGE_DIR/headers/module.modulemap" "$dst/Headers/module.modulemap"
done

echo "==> Creating xcframework"
if xcodebuild -version >/dev/null 2>&1; then
  xcodebuild -create-xcframework \
    -library "$MACOS_SLICE/libmorph_uniffi.a" -headers "$MACOS_SLICE/Headers" \
    -library "$SIM_SLICE/libmorph_uniffi.a" -headers "$SIM_SLICE/Headers" \
    -library "$DEVICE_SLICE/libmorph_uniffi.a" -headers "$DEVICE_SLICE/Headers" \
    -output "$XCFRAMEWORK_DIR"
else
  echo "Note: full Xcode not active; assembling standard XCFramework bundle layout directly"
  _emit_plist_entry() {
    # $1 LibraryIdentifier  $2 platform  $3 variant(optional)  $4 archs(comma)
    local ident="$1" platform="$2" variant="$3" archs="$4"
    {
      echo "		<dict>"
      echo "			<key>BinaryPath</key><string>libmorph_uniffi.a</string>"
      echo "			<key>HeadersPath</key><string>Headers</string>"
      echo "			<key>LibraryIdentifier</key><string>$ident</string>"
      echo "			<key>LibraryPath</key><string>libmorph_uniffi.a</string>"
      echo "			<key>SupportedArchitectures</key><array>"
      IFS=',' read -ra _archs <<< "$archs"
      for a in "${_archs[@]}"; do echo "				<string>$a</string>"; done
      echo "			</array>"
      echo "			<key>SupportedPlatform</key><string>$platform</string>"
      [[ -n "$variant" ]] && echo "			<key>SupportedPlatformVariant</key><string>$variant</string>"
      echo "		</dict>"
    } >> "$XCFRAMEWORK_DIR/Info.plist"
  }
  # Copy each input slice (static lib + headers) into the output xcframework, then emit its entry.
  _copy_and_emit() {
    local ident="$1" platform="$2" variant="$3" archs="$4" src="$5"
    mkdir -p "$XCFRAMEWORK_DIR/$ident/Headers"
    cp "$src/libmorph_uniffi.a" "$XCFRAMEWORK_DIR/$ident/libmorph_uniffi.a"
    cp "$src/Headers/MorphCoreFFI.h" "$XCFRAMEWORK_DIR/$ident/Headers/MorphCoreFFI.h"
    cp "$src/Headers/module.modulemap" "$XCFRAMEWORK_DIR/$ident/Headers/module.modulemap"
    _emit_plist_entry "$ident" "$platform" "$variant" "$archs"
  }
  : > "$XCFRAMEWORK_DIR/Info.plist"
  cat >> "$XCFRAMEWORK_DIR/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>AvailableLibraries</key>
	<array>
PLIST
  _copy_and_emit "macos-arm64_x86_64" "macos" "" "arm64,x86_64" "$MACOS_SLICE"
  _copy_and_emit "ios-arm64-simulator" "ios" "simulator" "arm64" "$SIM_SLICE"
  _copy_and_emit "ios-arm64" "ios" "" "arm64" "$DEVICE_SLICE"
  cat >> "$XCFRAMEWORK_DIR/Info.plist" <<'PLIST'
	</array>
	<key>CFBundlePackageType</key>
	<string>XFWK</string>
	<key>XCFrameworkFormatVersion</key>
	<string>1.0</string>
</dict>
</plist>
PLIST
fi

echo "==> Verifying xcframework slices"
for slice in macos-arm64_x86_64 ios-arm64-simulator ios-arm64; do
  echo "    $slice: $(lipo -info "$XCFRAMEWORK_DIR/$slice/libmorph_uniffi.a" 2>/dev/null)"
done

echo "==> Building host tooling (smoke runner + unit tests)"
swift build --package-path apps/ios

echo "==> Building Poppy iOS app on the simulator (swift-sdk arm64-apple-ios17.0-simulator)"
swift build --package-path apps/ios \
  --swift-sdk arm64-apple-ios17.0-simulator \
  --product Poppy

echo "==> Building Share/Action/Widget extension appexes on the simulator"
for ext in PoppyShareExtension PoppyActionExtension PoppyWidgetExtension; do
  swift build --package-path apps/ios \
    --swift-sdk arm64-apple-ios17.0-simulator \
    --product "$ext"
done

echo "==> Assembling Poppy.app bundle for the simulator"
# SPM produces a bare executable; an installable .app needs Info.plist,
# PkgInfo, and (critically) a compiled launch screen: without
# UILaunchStoryboardName, iOS 27 runs the app in a letterboxed
# compatibility window instead of edge-to-edge fullscreen (verified on
# the iPhone 17e simulator, 2026-12-21).
APP_DIR="$REPO_ROOT/apps/ios/build/Poppy.app"
SIM_BIN="$(find "$REPO_ROOT/apps/ios/.build" -type f -name Poppy -path '*iphonesimulator*' | head -n 1)"
if [[ -z "$SIM_BIN" ]]; then
  echo "ERROR: simulator Poppy executable not found under apps/ios/.build" >&2
  exit 1
fi
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR"
cp "$SIM_BIN" "$APP_DIR/Poppy"
cp "$REPO_ROOT/apps/ios/Resources/Info.plist" "$APP_DIR/Info.plist"
printf 'APPL????' > "$APP_DIR/PkgInfo"
cp -R "$REPO_ROOT/assets/fonts" "$APP_DIR/fonts"
cp "$REPO_ROOT/LICENSE" "$REPO_ROOT/THIRD_PARTY_NOTICES.md" "$APP_DIR/"
ibtool --compile "$APP_DIR/LaunchScreen.storyboardc" \
  "$REPO_ROOT/apps/ios/Resources/LaunchScreen.storyboard"

# Embed the Share/Action appexes (signed first; the app signature below
# then seals PlugIns without re-signing the nested bundles).
mkdir -p "$APP_DIR/PlugIns"
for ext in PoppyShareExtension PoppyActionExtension PoppyWidgetExtension; do
  EXT_DIR="$APP_DIR/PlugIns/$ext.appex"
  EXT_BIN="$(find "$REPO_ROOT/apps/ios/.build" -type f -name "$ext" -path '*iphonesimulator*' | head -n 1)"
  if [[ -z "$EXT_BIN" ]]; then
    echo "ERROR: $ext executable not found under apps/ios/.build" >&2
    exit 1
  fi
  mkdir -p "$EXT_DIR"
  cp "$EXT_BIN" "$EXT_DIR/$ext"
  cp "$REPO_ROOT/apps/ios/Resources/$ext-Info.plist" "$EXT_DIR/Info.plist"
  printf 'APPL????' > "$EXT_DIR/PkgInfo"
  # An extension cannot use the app's fonts; the widget shows none of them.
  if [[ "$ext" != PoppyWidgetExtension ]]; then
    cp -R "$REPO_ROOT/assets/fonts" "$EXT_DIR/fonts"
  fi
  codesign --force --sign - \
    --entitlements "$REPO_ROOT/apps/ios/Resources/Poppy.entitlements" \
    "$EXT_DIR"
done

codesign --force --sign - \
  --entitlements "$REPO_ROOT/apps/ios/Resources/Poppy.entitlements" \
  "$APP_DIR"

echo "==> Done: $XCFRAMEWORK_DIR"
echo "    Simulator app bundle: $APP_DIR"
ls -la "$APP_DIR"
