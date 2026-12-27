#!/usr/bin/env bash
# [PROOF-COVERAGE-RELEASE] The IR of every C file that a runtime proof gate compiles, made with the release build's own
# commands: the ones `make _runtime` would run, read from make itself, with only the compiler and `-S -emit-llvm` changed.
# One module for each object of the archives, so a file that is built once for every memory backend is here once for each.
# The score tool counts a proof only when the gate proved this very IR.
#   release-ir.sh [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/release"
cc=${1:-${OSPREY_PROOF_CLANG:-cc}}
rm -rf "$out"
mkdir -p "$out"
stamp=$(sed -n 's/^NATIVE_RUNTIME_STAMP *[:?]*= *//p' "$root"/scripts/make/*.mk)
make -C "$root" -n -B --no-print-directory CC="$cc" "$stamp" > "$out/commands"
# shellcheck disable=SC2016 # The gates write "$runtime/<file>.c" themselves.
files=$(grep -hoE '"\$runtime/[a-z_]+\.c"' "$root"/scripts/proof/*-ir-lean.sh | sed -E 's/.*\/|"//g' | LC_ALL=C sort -u)
cd "$root/src/toolchain/compiler"
for file in $files; do
  built=0
  while IFS= read -r command; do
    # `run_bg cc FLAGS runtime/<file> -o "$stage/bin/<object>.o"; \`
    object=${command##*/bin/}
    ir="$out/${object%%.o\"*}.ll"
    mkdir -p "$(dirname "$ir")"
    command=${command%% -o *}
    eval "${command#*run_bg } -S -emit-llvm -o \"\$ir\"" 
    built=$((built + 1))
  done < <(grep -F "run_bg " "$out/commands" | grep -F " runtime/$file " | sed -E 's/ -c / /')
  [ "$built" -gt 0 ] || { echo "release-ir: make _runtime compiles no $file" >&2; exit 1; }
done
rm "$out/commands"
