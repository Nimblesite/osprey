#!/usr/bin/env bash
# [PROOF-COVERAGE-RELEASE] The IR of every object of the runtime archives whose C file a proof gate is about, made with the
# release build's own command for that object (runtime-ir.sh). A file that is built once for every memory backend is here
# once for each. The score tool counts a proof only when the gate proved this very IR.
#   release-ir.sh [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
source "$root/scripts/proof/runtime-ir.sh"
out="$root/target/proof/release"
cc=${1:-${OSPREY_PROOF_CLANG:-cc}}
rm -rf "$out"
mkdir -p "$out"
objects=$(runtime_commands | sed -n 's|.*-o "$stage/\(bin/[^"]*\.o\)".*|\1|p')
gates=$(sed -nE 's|^ *runtime_ir .* bin/([a-z_/]+)\.o.*|\1|p' "$root"/scripts/proof/*-ir-lean.sh | sed 's|.*/||' | LC_ALL=C sort -u)
for name in $gates; do
  built=0
  for object in $objects; do
    [ "$(basename "$object" .o)" = "$name" ] || continue
    ir="$out/${object#bin/}"
    mkdir -p "$(dirname "$ir")"
    runtime_ir "$cc" "${ir%.o}.ll" "$object"
    built=$((built + 1))
  done
  [ "$built" -gt 0 ] || { echo "release-ir: the archives hold no $name.o" >&2; exit 1; }
done
find "$out" -name '*.ll' -exec bash "$root/scripts/proof/run-id.sh" --sign release {} +
