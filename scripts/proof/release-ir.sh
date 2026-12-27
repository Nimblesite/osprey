#!/usr/bin/env bash
# [PROOF-COVERAGE-RELEASE] The IR of the runtime archives, made with the release build's own command for each object, read from
# `make -n`. Nothing can be added to that command here: IR made with another flag is not what ships.
#   release-ir.sh [cc]      every object whose C file a line of compiled-proofs.txt is about, in target/proof/release. A file
#                           that is built once for every memory backend is there once for each.
# Source it for `release_ir`; the caller sets `root`.

# Every compile command of the archives, one per line. `-B` prints them when the archives are already built, and the file that
# only a real build writes is given as one that exists, so a fresh checkout prints the same.
release_commands() {
  local stamp
  stamp=$(sed -n 's/^NATIVE_RUNTIME_STAMP *[:?]*= *//p' "$root"/scripts/make/*.mk)
  make -n -B --no-print-directory -C "$root" NATIVE_RUNTIME_CONFIG=Makefile "$stamp" | grep -F 'run_bg ' \
    || { echo "release-ir: make prints no command that builds the runtime archives" >&2; return 1; }
}

# release_ir CC OUT OBJECT [TREE]: the command's own words after `-c`, up to `-o`. Paths are from src/toolchain/compiler, in
# this repository or in the broken copy TREE.
release_ir() {
  local cc=$1 ir=$2 object=$3 tree=${4:-$root} line words
  line=$(release_commands | grep -F -- "-o \"\$stage/$object\"") || { echo "release-ir: the archives hold no $object" >&2; return 1; }
  words=${line%%-o \"*}
  [[ $words == *" -c "* ]] || { echo "release-ir: no \`-c\` in the command for $object" >&2; return 1; }
  # shellcheck disable=SC2086 # the command's own words
  (cd "$tree/src/toolchain/compiler" && "$cc" -S -emit-llvm ${words#* -c } -o "$ir")
}

release_objects() {
  local out="$root/target/proof/release" cc=${1:-${OSPREY_PROOF_CLANG:-cc}} object file ir wanted
  rm -rf "$out"
  mkdir -p "$out"
  wanted=" $(sed -nE 's/^[^#|]*\|[^|]*\| bin\/([a-z_]+)\.o .*/\1/p' "$root/scripts/proof/compiled-proofs.txt" | sort -u | paste -sd' ') "
  for object in $(release_commands | sed -n 's|.*-o "$stage/\(bin/[^"]*\.o\)".*|\1|p'); do
    file=$(basename "$object" .o)
    [[ $wanted == *" $file "* ]] || continue
    ir="$out/${object#bin/}"
    mkdir -p "$(dirname "$ir")"
    release_ir "$cc" "${ir%.o}.ll" "$object"
  done
  for file in $wanted; do
    [ -f "$(find "$out" -name "$file.ll" -print -quit)" ] || { echo "release-ir: the archives hold no $file.o" >&2; return 1; }
  done
  find "$out" -name '*.ll' -exec bash "$root/scripts/proof/run-id.sh" --sign release {} +
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  set -euo pipefail
  root=$(cd "$(dirname "$0")/../.." && pwd)
  release_objects "$@"
fi
