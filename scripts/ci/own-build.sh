#!/usr/bin/env bash
# On each system's own linker: a compiler links the runtime of its own release
# and no other [FFI-LINK-OWN-RUNTIME], and two builds of one program are the same
# byte for byte [TESTING-NATIVE-REPEATABLE]. The Rust suites `own_runtime` and
# `repeatable` hold every other claim, on Linux.
#
# Usage: own-build.sh COMPILER [RUNTIME_FOLDER]
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
compiler="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
runtime="$(cd "${2:-$root/src/toolchain/compiler/bin}" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
case "$compiler" in *.exe) exe=.exe ;; *) exe= ;; esac

fail() {
  echo "own-build: $*" >&2
  exit 1
}

# build COMPILER MEMORY SOURCE OUT: from the current folder.
build() {
  "$1" "$3" --compile --quiet --no-warnings "--memory=$2" -o "$4"
}

printed() {
  [[ "$("$1" | tr -d '\r')" == "[1, 2, 3] own" ]] || fail "$1 printed something else"
}

mkdir -p "$work/first" "$work/over there" "$work/temporary" "$work/installed" "$work/checkout/bin"
for folder in first "over there"; do
  # shellcheck disable=SC2016 # Osprey interpolates, not the shell.
  printf 'let xs = [1, 2, 3]\nprint("${xs} own")\n' > "$work/$folder/main.osp"
done
cp "$compiler" "$work/installed/osprey$exe"

for memory in gc arc ownership; do
  archive="libfiber_runtime_$memory.a"
  mkdir -p "$work/first/$memory" "$work/over there/$memory"

  # One output name, two folders, at two different seconds.
  (cd "$work/first" && build "$compiler" "$memory" main.osp "$memory/main$exe")
  printed "$work/first/$memory/main$exe"
  began="$(date +%s)"
  while [[ "$(date +%s)" == "$began" ]]; do :; done
  (cd "$work/over there" && TMPDIR="$work/temporary" TZ=Asia/Shanghai \
    build "$compiler" "$memory" "$work/over there/main.osp" "$memory/main$exe")
  printed "$work/over there/$memory/main$exe"
  cmp "$work/first/$memory/main$exe" "$work/over there/$memory/main$exe" ||
    fail "two --memory=$memory builds differ"

  # Another release's archive in the working directory is not looked at, and
  # beside the compiler it is refused by name.
  printf 'osprey-runtime-version=0.51.2\n' > "$work/checkout/bin/$archive"
  cp "$runtime/$archive" "$work/installed/$archive"
  own="$work/first/$memory/own$exe"
  (cd "$work/checkout" && build "$work/installed/osprey$exe" "$memory" "$work/first/main.osp" "$own")
  printed "$own"
  cp "$work/checkout/bin/$archive" "$work/installed/$archive"
  refused="$work/first/$memory/refused$exe"
  if said="$(build "$work/installed/osprey$exe" "$memory" "$work/first/main.osp" "$refused" 2>&1)"; then
    fail "a runtime of 0.51.2 was linked under --memory=$memory"
  fi
  [[ "$said" == *"$archive is from Osprey 0.51.2, but this compiler is Osprey "* ]] || fail "$said"
  [[ ! -e "$refused" ]] || fail "a refused runtime left a program"
done
echo "own-build: 3 memory modes, each built twice the same and linked only its own runtime"
