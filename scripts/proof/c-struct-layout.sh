#!/usr/bin/env bash
# [FFI-STRUCT-VALUE] The C layout of an FFI record. Osprey's proof kernel
# replays the theorems of `CStructLayout.lean` under gc, arc and wasm32 with no
# axioms, `CStructLayoutCases.txt` must be exactly what that file prints, and
# each broken version must lose its theorem. The compiler's side of the tie is
# `osprey-codegen/src/c_struct/lean_cases.rs`, which replays every printed case
# through the shipped `CStructLayout::of`.
#   c-struct-layout.sh            check
#   c-struct-layout.sh --record   write CStructLayoutCases.txt
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/c-struct-layout"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
mkdir -p "$out"
cd "$tools"
if [[ ${1:-} == --record ]]; then
  lake env lean --run CStructLayout.lean > CStructLayoutCases.txt
  exit
fi
lake build CStructLayout lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

lake env lean --run CStructLayout.lean > "$out/cases.txt"
diff "$out/cases.txt" CStructLayoutCases.txt
echo "PASS CStructLayoutCases.txt: $(wc -l < "$out/cases.txt") layouts are what CStructLayout.lean prints"

export_and_replay_batch "$out" CStructLayout CStructLayout \
  "CStructLayout.alignUp_ge=none" \
  "CStructLayout.alignUp_mod_zero=propext" \
  "CStructLayout.size_is_a_multiple_of_alignment=propext" \
  "CStructLayout.leavesOf_placed=none" \
  "CStructLayout.leaves_placed=none" \
  "CStructLayout.leaves_are_disjoint_and_inside=none"

reject_mutant() {
  local name=$1 edit=$2 theorem=$3 why=$4 mutant="$out/CStructLayout_$1.lean"
  mutate_lean CStructLayout.lean "$edit" "$mutant"
  if LEAN_PATH="$lean_path" lean "$mutant" > "$mutant.log" 2>&1; then
    echo "the $name mutant was accepted ($why)" >&2
    return 1
  fi
  rejected_at "$mutant" "$theorem" "$mutant.log" || { cat "$mutant.log" >&2; return 1; }
  echo "REJECTED $name mutant at $theorem ($why)"
}
spawn reject_mutant over-pad 's/offset + (align - rem)$/offset + (align - rem + 1)/' \
  alignUp_mod_zero 'padding overshoots the boundary'
spawn reject_mutant no-tail-pad '/^def totalSize/,/^$/s/alignUp (endOffset 0 ptrBytes fs) (maxAlign 1 ptrBytes fs)/endOffset 0 ptrBytes fs/' \
  size_is_a_multiple_of_alignment 'a record in an array would be misaligned'
spawn reject_mutant lost-base 's/^      leavesOf (base + alignUp rel/      leavesOf (alignUp rel/' \
  leaves_placed 'a nested record forgets where it was placed'
await_all
