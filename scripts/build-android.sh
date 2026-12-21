#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

# Pin the rustup toolchain's cargo/rustc on PATH ahead of any host-managed
# (e.g. Homebrew) standalone Rust. The *-linux-android std libs ship only
# inside the rustup toolchain; a host-installed cargo otherwise falls back
# to a rustc without them and fails with "can't find crate for core"
# (cargo-ndk inherits whichever cargo is first on PATH).
# Mirrors scripts/build-macos.sh and scripts/build-ios.sh.
RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.local/share/rustup}"
DEFAULT_TC="$(rustup toolchain list 2>/dev/null | awk '/\(active/{print $1; exit}')"
[[ -z "$DEFAULT_TC" ]] && DEFAULT_TC="stable-aarch64-apple-darwin"
RUSTUP_TC_BIN="$RUSTUP_HOME/toolchains/$DEFAULT_TC/bin"
if [[ -x "$RUSTUP_TC_BIN/cargo" ]]; then
  export PATH="$RUSTUP_TC_BIN:$PATH"
fi

JNI_LIBS_DIR="$REPO_ROOT/apps/android/app/src/main/jniLibs"
OUT_KOTLIN_DIR="$REPO_ROOT/apps/android/app/src/main/kotlin"
HOST_NATIVE_TEST_DIR="$REPO_ROOT/apps/android/app/src/test/resources/native"
ANDROID_TARGETS=("aarch64-linux-android" "x86_64-linux-android")

echo "==> Building host morph-uniffi cdylib (for UniFFI Kotlin bindgen & JVM unit tests)"
cargo build -p morph-uniffi --release

HOST_OS="$(uname -s)"
if [[ "$HOST_OS" == "Darwin" ]]; then
  HOST_LIB="$REPO_ROOT/target/release/libmorph_uniffi.dylib"
else
  HOST_LIB="$REPO_ROOT/target/release/libmorph_uniffi.so"
fi

mkdir -p "$OUT_KOTLIN_DIR" "$HOST_NATIVE_TEST_DIR"
cp "$HOST_LIB" "$HOST_NATIVE_TEST_DIR/"

echo "==> Generating Kotlin UniFFI bindings"
cargo run -p morph-uniffi --bin uniffi-bindgen -- generate \
  --library "$HOST_LIB" \
  --language kotlin \
  --config "$REPO_ROOT/crates/morph-uniffi/uniffi.toml" \
  --out-dir "$OUT_KOTLIN_DIR"

echo "==> Checking Android NDK & cargo-ndk prerequisites"
if ! command -v cargo-ndk >/dev/null 2>&1; then
  echo "ERROR: cargo-ndk is not installed." >&2
  echo "Install it with: cargo install cargo-ndk" >&2
  exit 1
fi

if [[ -z "${ANDROID_NDK_HOME:-}" ]]; then
  SDK_CANDIDATE="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
  if [[ -d "$SDK_CANDIDATE/ndk" ]]; then
    LATEST_NDK="$(ls -1 "$SDK_CANDIDATE/ndk" | sort -V | tail -n 1 || true)"
    if [[ -n "$LATEST_NDK" ]]; then
      export ANDROID_NDK_HOME="$SDK_CANDIDATE/ndk/$LATEST_NDK"
    fi
  fi
fi

if [[ -z "${ANDROID_NDK_HOME:-}" || ! -d "$ANDROID_NDK_HOME" ]]; then
  echo "ERROR: ANDROID_NDK_HOME is not set and no NDK was found under ~/Library/Android/sdk/ndk." >&2
  echo "Install Android NDK (e.g. via Android Studio SDK Manager or sdkmanager 'ndk;27.2.12479018') and export ANDROID_NDK_HOME." >&2
  exit 1
fi

echo "==> Checking Rust Android targets"
for target in "${ANDROID_TARGETS[@]}"; do
  if ! rustup target list --installed | grep -qx "$target"; then
    echo "Installing missing rustup target: $target"
    rustup target add "$target"
  fi
done

mkdir -p "$JNI_LIBS_DIR"
echo "==> Building Android .so libraries (arm64-v8a, x86_64) via cargo-ndk (16 KB page-aligned)"
RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384" \
  cargo ndk \
    -t arm64-v8a \
    -t x86_64 \
    -o "$JNI_LIBS_DIR" \
    build -p morph-uniffi --release

echo "==> Done: Android .so libraries built in $JNI_LIBS_DIR"
ls -lh "$JNI_LIBS_DIR/arm64-v8a/libmorph_uniffi.so" "$JNI_LIBS_DIR/x86_64/libmorph_uniffi.so"
