#!/usr/bin/env bash
# [FLAVOR-DART-FLUTTER-IMPELLER] Compile the Osprey frame, draw it on Android and read its pixels.
set -euo pipefail
cd "$(dirname "$0")/../.."
source scripts/mobile/android-env.sh
fixture=src/toolchain/targets/tests/impeller
engine=06a2e2a110089dff50fe635cffd2a61e1b24fbcd
digest=a6357057301bd53f181f1fb914a61c96bdf5bf627b303cd16e38ed3b6bcf0405
cache=target/impeller-sdk
mkdir -p "$cache"
out=$(mktemp -d "$cache/run.XXXXXX")
adb=("$android_sdk/platform-tools/adb")
serial=${OSPREY_ANDROID_SERIAL:-${ANDROID_SERIAL:-}}
if [[ -n "$serial" ]]; then adb+=(-s "$serial"); fi
remote=
cleanup() {
    if [[ -n "$remote" ]]; then "${adb[@]}" shell rm -rf "$remote" >/dev/null || true; fi
    rm -rf "$out"
}
trap cleanup EXIT
abi=$("${adb[@]}" shell getprop ro.product.cpu.abi | tr -d '\r')
[[ "$abi" == arm64-v8a ]] || { echo "This target needs an arm64 Android device (found $abi)" >&2; exit 1; }
archive="$cache/$engine-android-arm64.zip"
verify() { echo "$digest  $1" | shasum -a 256 -c - >/dev/null; }
if [[ ! -f "$archive" ]] || ! verify "$archive"; then
    curl --fail --location --retry 2 --output "$out/sdk.zip" \
        "https://storage.googleapis.com/flutter_infra_release/flutter/$engine/android-arm64/impeller_sdk.zip"
    verify "$out/sdk.zip"
    mv "$out/sdk.zip" "$archive"
fi
unzip -q "$archive" include/impeller.h lib/libimpeller.so -d "$out"
"$android_tools/llvm-strip" --strip-unneeded -o "$out/libimpeller.so" "$out/lib/libimpeller.so"
"${OSPREY_BIN:-target/release/osprey}" build "$fixture" --target=android-arm64 --memory=arc -o "$out/frame.a"
"$android_tools/clang" --target=aarch64-linux-android26 -Wall -Wextra -Werror -I"$out/include" -I"$out" \
    src/toolchain/targets/android/tests/impeller/readback.c "$out/frame.a" -L"$out" -limpeller -lEGL -lGLESv2 -ldl -llog -lm -o "$out/readback"
remote=$("${adb[@]}" shell mktemp -d /data/local/tmp/osprey-impeller.XXXXXX | tr -d '\r')
"${adb[@]}" push "$out/readback" "$out/libimpeller.so" "$remote/" >/dev/null
"${adb[@]}" shell "cd '$remote' && LD_LIBRARY_PATH=. ./readback"
