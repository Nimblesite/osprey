#!/usr/bin/env bash
# [IR-LEAN-BOUNDS-PHI] [GC-ARC-PERCEUS] [FAILURE-EXPLICIT]
# Prove Osprey's emitted `--memory=arc` LLVM IR for bounds-checked `listGet`
# (`safeGet`) and conditional ARC phi-join (`safeIf`) via `ir_lean`, replay
# every theorem in Osprey's proof kernel across gc, arc and wasm32, and verify
# three LLVM IR mutants (inverted bounds check, leaked ARC release, UAF on else
# branch) are rejected by Lean's kernel.
#   bounds-phi-ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/bounds-phi-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
program="$root/src/osprey/examples/proof/safety/bounds_and_phi.osp"
source "$root/scripts/proof/replay.sh"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$1" "$program" --llvm --memory=arc > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  "$mlir_bin/mlir-translate" --import-llvm "$ir" 2> /dev/null | "$mlir_bin/mlir-opt" --mlir-print-op-generic > "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedBoundsPhiMod safeGet safeIf main > "$dir/EmittedBoundsPhiMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedBoundsPhiMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedBoundsPhiMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedBoundsPhiMod.olean" "$dir/EmittedBoundsPhiMod.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedBoundsAndPhi.olean" EmittedBoundsAndPhi.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 3 of ' "$out/emitted/EmittedBoundsPhiMod.lean"
prove_module "$out/emitted"

export_and_replay() {
  local name=$1 axioms=${2:-propext}
  LEAN_PATH="$out/emitted:$lean_path" "$exporter" EmittedBoundsAndPhi -- "EmittedBoundsAndPhi.$name" > "$out/emitted/$name.ndjson"
  replay "$name.ndjson" "EmittedBoundsAndPhi.$name" "$axioms" "$out/emitted"
}

for name in safeGet_in_bounds_first safeGet_in_bounds_last \
            safeGet_oob_negative safeGet_oob_at_len safeGet_oob_empty \
            safeIf_both_branches main_runs_clean; do
  spawn export_and_replay "$name" "none"
done
for name in safeGet_ledger safeIf_ledger main_ledger; do
  spawn export_and_replay "$name" "propext, Quot.sound"
done
await_all

mutate() {
  awk -v fault="$1" '
    /^define / {in_get = /@safeGet\(/; in_if = /@safeIf\(/}
    in_get && fault == "invert-bounds" && /icmp ne i32 %r1, 0/ {changed += sub(/icmp ne i32 %r1, 0/, "icmp eq i32 %r1, 0")}
    fault == "leak-arc-branch" && /^declare i8\* @osprey_list_append_take\(/ {sub(/_take\(/, "_of(")}
    in_if && fault == "leak-arc-branch" && /@osprey_list_append_take\(/ {changed += sub(/_take\(/, "_of(")}
    in_if && fault == "uaf-else-branch" && /^L8:/ {in_l8 = 1}
    in_if && fault == "uaf-else-branch" && in_l8 && /store i8\* null, i8\*\* %arc\.s0/ {changed++; in_l8 = 0; next}
    {print}
    END {exit changed != 1}
  ' "$2" > "$3"
}

reject() {
  local fault=$1 dir="$out/mutations/$1"
  shift
  mutate "$fault" "$out/emitted.ll" "$dir.ll"
  translate "$dir.ll" "$dir"
  if prove_module "$dir" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  local theorem
  for theorem in "$@"; do
    kernel_rejected_at EmittedBoundsAndPhi.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

reject invert-bounds safeGet_in_bounds_first safeGet_oob_negative
reject leak-arc-branch safeIf_both_branches
reject uaf-else-branch safeIf_both_branches
