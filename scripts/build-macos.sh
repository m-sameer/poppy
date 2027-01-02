#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

export MACOSX_DEPLOYMENT_TARGET="13.0"

# Pin the rustup toolchain's cargo/rustc on PATH ahead of any host-managed
# (e.g. Homebrew) standalone Rust. The x86_64-apple-darwin std ships only
# inside the rustup toolchain; a host-installed cargo otherwise falls back
# to a rustc without it and fails with "can't find crate for std".
# Mirrors scripts/build-ios.sh.
RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.local/share/rustup}"
DEFAULT_TC="$(rustup toolchain list 2>/dev/null | awk '/\(active/{print $1; exit}')"
[[ -z "$DEFAULT_TC" ]] && DEFAULT_TC="stable-aarch64-apple-darwin"
RUSTUP_TC_BIN="$RUSTUP_HOME/toolchains/$DEFAULT_TC/bin"
if [[ -x "$RUSTUP_TC_BIN/cargo" ]]; then
  export PATH="$RUSTUP_TC_BIN:$PATH"
fi

TARGETS=("aarch64-apple-darwin" "x86_64-apple-darwin")
OUT_SWIFT_DIR="$REPO_ROOT/apps/macos/Sources/Bridge/Generated"
XCFRAMEWORK_DIR="$REPO_ROOT/apps/macos/Frameworks/MorphCore.xcframework"
STAGE_DIR="$REPO_ROOT/target/macos-xcframework-stage"

echo "==> Checking Rust macOS targets"
for target in "${TARGETS[@]}"; do
  if ! grep -qx "$target" <<<"$(rustup target list --installed)"; then
    echo "Installing missing rustup target: $target"
    rustup target add "$target"
  fi
done

echo "==> Building morph-uniffi (release) for ${TARGETS[*]}"
for target in "${TARGETS[@]}"; do
  cargo build -p morph-uniffi --release --target "$target"
done

rm -rf "$STAGE_DIR" "$XCFRAMEWORK_DIR"
mkdir -p "$STAGE_DIR/headers" "$OUT_SWIFT_DIR" "$(dirname "$XCFRAMEWORK_DIR")"

echo "==> Creating universal static library via lipo"
lipo -create \
  "$REPO_ROOT/target/aarch64-apple-darwin/release/libmorph_uniffi.a" \
  "$REPO_ROOT/target/x86_64-apple-darwin/release/libmorph_uniffi.a" \
  -output "$STAGE_DIR/libmorph_uniffi.a"

echo "==> Generating Swift UniFFI bindings"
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

echo "==> Packaging $XCFRAMEWORK_DIR"
if xcodebuild -version >/dev/null 2>&1; then
  xcodebuild -create-xcframework \
    -library "$STAGE_DIR/libmorph_uniffi.a" \
    -headers "$STAGE_DIR/headers" \
    -output "$XCFRAMEWORK_DIR"
else
  echo "Note: full Xcode not active; assembling standard XCFramework bundle layout directly"
  SLICE_DIR="$XCFRAMEWORK_DIR/macos-arm64_x86_64"
  mkdir -p "$SLICE_DIR/Headers"
  cp "$STAGE_DIR/libmorph_uniffi.a" "$SLICE_DIR/libmorph_uniffi.a"
  cp "$STAGE_DIR/headers/MorphCoreFFI.h" "$SLICE_DIR/Headers/MorphCoreFFI.h"
  cp "$STAGE_DIR/headers/module.modulemap" "$SLICE_DIR/Headers/module.modulemap"
  cat >"$XCFRAMEWORK_DIR/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>AvailableLibraries</key>
	<array>
		<dict>
			<key>BinaryPath</key>
			<string>libmorph_uniffi.a</string>
			<key>HeadersPath</key>
			<string>Headers</string>
			<key>LibraryIdentifier</key>
			<string>macos-arm64_x86_64</string>
			<key>LibraryPath</key>
			<string>libmorph_uniffi.a</string>
			<key>SupportedArchitectures</key>
			<array>
				<string>arm64</string>
				<string>x86_64</string>
			</array>
			<key>SupportedPlatform</key>
			<string>macos</string>
		</dict>
	</array>
	<key>CFBundlePackageType</key>
	<string>XFWK</string>
	<key>XCFrameworkFormatVersion</key>
	<string>1.0</string>
</dict>
</plist>
PLIST
fi

echo "==> Done: $XCFRAMEWORK_DIR"
lipo -info "$XCFRAMEWORK_DIR/macos-arm64_x86_64/libmorph_uniffi.a"
