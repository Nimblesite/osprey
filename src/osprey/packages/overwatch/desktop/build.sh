#!/usr/bin/env bash
# Builds the Overwatch desktop app with a host of the osprey-native repository:
# Swift on macOS, FerroUI or GPUI on Linux. Windows has build.ps1.
# OSPREY_NATIVE_HOSTS names that repository's folder src/toolchain/hosts.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../../../.." && pwd)"
UI_DIR="$REPO_ROOT/src/osprey/packages/overwatch/ui"
CLI_DIR="$REPO_ROOT/src/osprey/packages/overwatch"
OSPREY_BIN="${OSPREY_BIN:-$REPO_ROOT/target/release/osprey}"
HOSTS_ROOT="${OSPREY_NATIVE_HOSTS:?set it to src/toolchain/hosts of an osprey-native checkout}"
OUT_DIR="$REPO_ROOT/target/overwatch-desktop"
mkdir -p "$OUT_DIR" "$REPO_ROOT/target/overwatch-ui"

echo "==> Building the overwatch program..."
"$OSPREY_BIN" "$CLI_DIR" --compile --memory=arc -o "$REPO_ROOT/target/overwatch"

OS="$(uname -s)"
case "$OS" in
  Darwin)
    echo "==> Building the desktop app for macOS..."
    SWIFT_RUN="$HOSTS_ROOT/swift/run.sh"
    if [[ ! -x "$SWIFT_RUN" ]]; then
      echo "There is no $SWIFT_RUN. Check OSPREY_NATIVE_HOSTS." >&2
      exit 1
    fi
    OSPREY_BIN="$OSPREY_BIN" \
    OSPREY_SWIFT_APP="$UI_DIR" \
    OSPREY_SWIFT_NAME="Overwatch" \
    OSPREY_SWIFT_BUNDLE_ID="dev.ospreylang.overwatch" \
    bash "$SWIFT_RUN" --build
    ;;
  Linux)
    echo "==> Building the desktop app for Linux..."
    "$OSPREY_BIN" "$UI_DIR" --compile --target=linux-x64 --memory=arc -o "$REPO_ROOT/target/overwatch-ui/libOspreyApp.a"
    if [[ -n "${FERROUI_CAPI_PREFIX:-}" && -d "$HOSTS_ROOT/ferroui" ]]; then
      (
        cd "$HOSTS_ROOT/ferroui"
        rm -f target/release/ferroui-osprey-native
        touch build.rs
        OSPREY_NATIVE_APP_DIR="$REPO_ROOT/target/overwatch-ui" \
        OSPREY_RUNTIME_DIR="$REPO_ROOT/src/toolchain/compiler/lib" \
        OSPREY_NATIVE_ABI="$REPO_ROOT/src/toolchain/compiler/runtime/native_abi.h" \
        cargo build --release --features desktop
      )
      cp "$HOSTS_ROOT/ferroui/target/release/ferroui-osprey-native" "$OUT_DIR/overwatch-desktop"
      cp "$FERROUI_CAPI_PREFIX/lib/libferroui_capi.so" "$OUT_DIR/libferroui_capi.so"
      chmod +x "$OUT_DIR/overwatch-desktop"
      echo "==> Built $OUT_DIR/overwatch-desktop"
    elif [[ -d "$HOSTS_ROOT/gpui" ]]; then
      (
        cd "$HOSTS_ROOT/gpui"
        OSPREY_NATIVE_APP_DIR="$REPO_ROOT/target/overwatch-ui" \
        OSPREY_RUNTIME_DIR="$REPO_ROOT/src/toolchain/compiler/lib" \
        OSPREY_NATIVE_ABI="$REPO_ROOT/src/toolchain/compiler/runtime/native_abi.h" \
        cargo build --release
      )
      cp "$HOSTS_ROOT/gpui/target/release/osprey-native-gpui" "$OUT_DIR/overwatch-desktop"
      chmod +x "$OUT_DIR/overwatch-desktop"
      echo "==> Built $OUT_DIR/overwatch-desktop"
    else
      echo "There is no Linux host in $HOSTS_ROOT. Check OSPREY_NATIVE_HOSTS." >&2
      exit 1
    fi
    ;;
  *)
    echo "On Windows, run src/osprey/packages/overwatch/desktop/build.ps1 (WinUI 3 host)." >&2
    exit 1
    ;;
esac
