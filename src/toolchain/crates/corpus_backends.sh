#!/usr/bin/env zsh
# How one program is executed on each backend, and the one-time setup each
# needs. Sourced by run_test_corpus.sh, which owns the corpus, the goldens and
# the ratchets; this file owns only "run this program and give me its stdout,
# stderr and exit status".
#
# Split out when the harness passed 500 lines. The seam is real rather than
# arbitrary: adding a target means adding a `run_*` function and its setup
# here, and touching nothing that decides what a result MEANS.

# Status sentinel for a program the wasm32 target deliberately rejects.
SKIP_STATUS=skip

# Exit code run_wasm uses to say "not a failure, an unported feature". Distinct
# from any status the compiler or Node can return on its own.
SKIP_CODE=200

# Native suites receive the same private working directory as cross targets.
# Keep writes out of the checkout and retain stdout/status even on failure.
run_native() {
  local file=$1 out=$2 err=$3 work=$4 memory=$5
  mkdir -p "$work" || return 1
  (cd -- "$work" && $BIN "$file" --run --quiet --memory="$memory") >"$out" 2>"$err" </dev/null
}

# Extract the compiler's explicit rejection of a program on this target, in
# either shape it takes: an unsupported capability, or a boundary the mobile C
# ABI cannot express. Unexpected LLVM/linker errors match NEITHER and so remain
# failures: target legality must be decided by the compiler before it emits
# code, never by a linker afterwards.
# [WASM-TARGET-CAPABILITIES] [IOS-TARGET-CAPABILITIES] [IOS-HOST-ABI]
target_rejection() {
  local reason
  reason=$(sed -n "s/^.*target \`$TARGET\` does not support \(.*\); use a supported target.*\$/\1/p" "$1" | head -1)
  [[ -z $reason ]] && reason=$(sed -n "s/^.*target \`$TARGET\` C ABI: \(.*\)\$/C ABI: \1/p" "$1" | head -1)
  print -r -- "${reason% near line <->:<->}"
}

# Ask the compiler alone whether it takes the program, for `lists`.
run_check() {
  local file=$1 err=$2 memory=$3
  local -a target=(--target="$TARGET")
  case $TARGET in
    native) target=() ;;
    ios-sim|macos|android*) target+=(--entry-only) ;;
  esac
  $BIN "$file" --check --quiet $target --memory="$memory" >"$err" 2>&1 && return
  [[ -n $(target_rejection "$err") ]] && return $SKIP_CODE
  return 1
}

# Compile and execute under Node's WASI host. Only explicit capability errors
# may skip execution; the exact program and reason remain pinned below.
run_wasm() {
  local file=$1 out=$2 err=$3 module=$4 memory=$5
  if ! $BIN "$file" --target="$TARGET" --memory="$memory" --compile -o "$module" >"$err" 2>&1; then
    [[ -n $(target_rejection "$err") ]] && return $SKIP_CODE
    return 1
  fi
  "$NODE" "$SMOKE" "$module" >"$out" 2>"$err"
}

# The C host every mobile archive is linked into. It calls only `osprey_main`,
# so corpus builds request `--entry-only`; app builds retain strict export checks.
# It supplies the executable
# entry the library deliberately does not have, and chdir's into the program's
# own scratch directory so file-writing programs cannot collide when the corpus
# runs in parallel. [IOS-TARGET-ENTRY]
MOBILE_HOST_C='#include "golden.h"
#include <stdio.h>
#include <unistd.h>
int main(int argc, char **argv) {
    if (argc != 2 || chdir(argv[1]) != 0) { perror("golden working directory"); return 1; }
    return osprey_main();
}'

# Build the Apple C ABI archive, link it against that host and run the result:
# in the simulator for `ios-sim`, directly on this Mac for `macos`. Both slices
# share one boundary, so they are held to one manifest. A capability or boundary
# rejection skips; anything else -- a failed clang, a failed link, a non-zero
# exit -- is a failure. [IOS-TARGET-MACOS]
run_apple() {
  local file=$1 out=$2 err=$3 work=$4 memory=$5
  mkdir -p "$work" || return 1
  if ! $BIN "$file" --target=$TARGET --memory="$memory" --entry-only --compile -o "$work/golden.a" >"$err" 2>&1; then
    [[ -n $(target_rejection "$err") ]] && return $SKIP_CODE
    return 1
  fi
  print -r -- "$MOBILE_HOST_C" >"$work/host.c"
  # The Mac slice carries the Metal device adapter, so its host links Metal and Foundation.
  # [IOS-TARGET-MACOS] [GPU-DEVICE]
  local -a frameworks=()
  if [[ $TARGET == macos ]]; then frameworks=(-framework Foundation -framework Metal); fi
  "$APPLE_CLANG" -target "$APPLE_TRIPLE" \
    -isysroot "$APPLE_SDK" -O0 -std=c11 -I"$work" \
    "$work/host.c" "$work/golden.a" "${frameworks[@]}" -o "$work/host" >>"$err" 2>&1 || return 1
  if [[ $TARGET == macos ]]; then
    "$work/host" "$work" >"$out" 2>>"$err" </dev/null
  else
    env "SIMCTL_CHILD_OSPREY_${(U)memory}_DEBUG=1" xcrun simctl spawn "$IOS_DEVICE" "$work/host" "$work" >"$out" 2>>"$err" </dev/null
  fi
}

# The same archive/link/run cycle against a real Android device or emulator.
# `adb shell` is used rather than `exec-out` because only `shell` reports the
# program's exit status back to the harness; `exec-out` returns 0 whatever the
# program did, which would turn every failing assertion into a silent pass.
run_android() {
  local file=$1 out=$2 err=$3 work=$4 index=$5 memory=$6
  local -a adb=("$ANDROID_ADB_BIN" -s "$ANDROID_SERIAL")
  mkdir -p "$work" || return 1
  if ! $BIN "$file" --target=$TARGET --memory="$memory" --entry-only --compile -o "$work/golden.a" >"$err" 2>&1; then
    [[ -n $(target_rejection "$err") ]] && return $SKIP_CODE
    return 1
  fi
  print -r -- "$MOBILE_HOST_C" >"$work/host.c"
  "$ANDROID_TOOLS/clang" --target=$ANDROID_TRIPLE -O2 -std=c11 -I"$work" \
    "$work/host.c" "$work/golden.a" -lm -ldl -o "$work/host" >>"$err" 2>&1 || return 1
  local remote=$ANDROID_REMOTE/$index
  $adb shell "mkdir -p $remote" >>"$err" 2>&1 || return 1
  $adb push "$work/host" "$remote/host" >>"$err" 2>&1 || return 1
  $adb shell "cd $remote && OSPREY_${(U)memory}_DEBUG=1 ./host $remote" >"$out" 2>>"$err"
}

# Resolve the device and toolchain a cross target needs, exactly once. Called
# by the harness AFTER its `--worker` branch has exited, because a worker
# re-executes the script: doing this at source time would boot a simulator and
# interrogate adb once per program instead of once per run.
backend_setup() {
  [[ $CORPUS_PART == lists ]] && return
  local sdk_root adb_bin serial abi device_target
  # One simulator and one SDK path resolved ONCE, then inherited by every worker.
  # Booting per program would serialize the run behind simctl and make a device
  # that failed to boot look like every program failing. `ios-simulator.sh` boots
  # and waits; a failure here is fatal rather than a corpus of red programs.
  if [[ $TARGET == ios-sim ]]; then
    IOS_DEVICE=${OSPREY_IOS_DEVICE:-$(bash "$ROOT/scripts/mobile/ios-simulator.sh")} || exit 1
    APPLE_SDK_NAME=iphonesimulator APPLE_TRIPLE=arm64-apple-ios15.0-simulator
    APPLE_SDK=${OSPREY_IOS_SDK:-$(xcrun --sdk iphonesimulator --show-sdk-path)} || exit 1
    APPLE_CLANG=$(xcrun --sdk iphonesimulator --find clang) || exit 1
    [[ -n $IOS_DEVICE && -d $APPLE_SDK && -x $APPLE_CLANG ]] || { echo "no iPhone simulator or simulator SDK available" >&2; exit 1 }
    export IOS_DEVICE APPLE_SDK_NAME APPLE_TRIPLE APPLE_SDK APPLE_CLANG
  fi
  if [[ $TARGET == macos ]]; then
    APPLE_SDK_NAME=macosx APPLE_TRIPLE=arm64-apple-macos12.0
    APPLE_SDK=$(xcrun --sdk macosx --show-sdk-path) || exit 1
    APPLE_CLANG=$(xcrun --sdk macosx --find clang) || exit 1
    [[ -d $APPLE_SDK && -x $APPLE_CLANG && $(uname -m) == arm64 ]] || { echo "the macos slice needs an Apple silicon Mac with the macOS SDK" >&2; exit 1 }
    export APPLE_SDK_NAME APPLE_TRIPLE APPLE_SDK APPLE_CLANG
  fi

  # One device, toolchain and remote directory resolved ONCE, then inherited by
  # every worker. The device's own ABI is checked against the requested target:
  # pushing an arm64 binary to an x86-64 emulator fails per program and would
  # read as the whole corpus being broken rather than as one wrong flag.
  if [[ $TARGET == android* ]]; then
    sdk_root=$(bash -c 'source "$1"/scripts/mobile/android-env.sh >/dev/null 2>&1; printf %s "$ANDROID_HOME"' _ "$ROOT")
    ANDROID_TOOLS=$(bash -c 'source "$1"/scripts/mobile/android-env.sh >/dev/null 2>&1; printf %s "$android_tools"' _ "$ROOT")
    adb_bin=${OSPREY_ADB:-$sdk_root/platform-tools/adb}
    [[ -x $adb_bin && -x $ANDROID_TOOLS/clang ]] || { echo "Android SDK/NDK not found; see scripts/mobile/android-env.sh" >&2; exit 1 }
    serial=${OSPREY_ANDROID_SERIAL:-${ANDROID_SERIAL:-$($adb_bin devices | awk 'NR>1 && $2=="device" {print $1}')}}
    [[ -n $serial && $serial != *$'\n'* ]] || { echo "Select one Android device with OSPREY_ANDROID_SERIAL" >&2; exit 1 }
    ANDROID_ADB=("$adb_bin" -s "$serial")
    abi=$($ANDROID_ADB shell getprop ro.product.cpu.abi | tr -d '\r')
    # `OSPREY_TARGET=android` means "whichever slice this device runs", so one
    # command works on an arm64 phone and an x86-64 emulator alike. Naming a
    # slice explicitly still has to match the hardware: pushing the wrong
    # architecture fails per program and would read as a broken corpus.
    case $abi in
      arm64-v8a) device_target=android-arm64; ANDROID_TRIPLE=aarch64-linux-android26 ;;
      x86_64)    device_target=android-x64;   ANDROID_TRIPLE=x86_64-linux-android26 ;;
      *) echo "unsupported Android ABI: $abi" >&2; exit 1 ;;
    esac
    if [[ $TARGET != android && $TARGET != $device_target ]]; then
      echo "device ABI $abi runs $device_target, not $TARGET" >&2; exit 1
    fi
    TARGET=$device_target
    export OSPREY_TARGET=$TARGET
    ANDROID_REMOTE=/data/local/tmp/osprey-corpus-$$
    $ANDROID_ADB shell "mkdir -p $ANDROID_REMOTE" >/dev/null || exit 1
    # Workers re-exec this script, so the array is passed as a plain string and
    # re-split there; `ANDROID_SERIAL` is what adb itself reads.
    export ANDROID_SERIAL=$serial ANDROID_ADB_BIN=$adb_bin
    export ANDROID_TOOLS ANDROID_TRIPLE ANDROID_REMOTE
  fi
}

# Holds the programs that a cross target refused to its list, and sets skips_ok.
#
# The skip set is PINNED, not merely counted. A skip is a hole in coverage;
# the only thing that makes one acceptable is that a human agreed to it in
# review. src/osprey/tests/WASM_UNPORTABLE.txt records every program rejected for a WASM
# capability AND the diagnostic reason, and compares the actual set to it
# EXACTLY — in both directions:
#
#   * a NEW skip fails the build, so nobody can quietly make a program
#     unportable, or add one that never runs on this target;
#   * a REMOVED skip also fails, forcing the manifest to ratchet DOWN when a
#     feature is ported instead of leaving a stale entry as cover;
#   * a CHANGED reason fails, so a program cannot start skipping for a
#     different — possibly accidental — reason under the same line.
#
# There is no regeneration flag on purpose. Editing this file is a deliberate,
# reviewable act; a `--update` switch would turn every new hole into one
# keystroke. [WASM-TARGET-EFFECTS]
pin_skips() {
  local item actual expected=""
  skips_ok=1
  [[ -n $MANIFEST ]] || return 0
  echo "TEST_CORPUS_SKIPPED=$skipped TARGET=$TARGET (pinned by ${MANIFEST#$ROOT/})"
  for item in $SKIPPED; do echo "  $TARGET skip: $item"; done
  actual=${(F)SKIPPED}
  actual=$(print -r -- "$actual" | LC_ALL=C sort)
  if [[ -f "$MANIFEST" ]]; then
    expected=$(grep -vE '^[[:space:]]*(#|$)' "$MANIFEST" | LC_ALL=C sort)
  else
    echo "MISSING $MANIFEST — the skip set is unpinned." >&2
  fi
  if [[ "$actual" != "$expected" ]]; then
    skips_ok=0
    echo "$TARGET SKIP SET CHANGED. Skips are holes; this set is reviewed, not inferred." >&2
    echo "Port the feature, or justify the change and edit ${MANIFEST#$ROOT/}:" >&2
    diff -u <(print -r -- "$expected") <(print -r -- "$actual") | sed -n '3,$p' | sed 's/^/  /' >&2
  fi
}
