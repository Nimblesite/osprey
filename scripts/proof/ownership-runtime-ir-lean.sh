#!/usr/bin/env bash
# Prove two parts of the compiled C runtime via `ir_lean`: each on the IR that the release build's own command makes of its file, its
# functions cut out by name, nothing rewritten by hand. Every theorem is replayed in Osprey's proof kernel under each backend.
#   ownership-runtime-ir-lean.sh <osprey> [cc]
#     [IR-LEAN-OWNERSHIP-RT] [MEM-OWNERSHIP-STATIC] [FAILURE-EXPLICIT] `memory_ownership.c` as it ships, inlining on: what each of its functions
#     that changes a block does (EmittedOwnershipRuntime.lean), and what any calls on one block do (EmittedOwnershipLives.lean).
#   ownership-runtime-ir-lean.sh --fiber <osprey> [cc]
#     [IR-LEAN-ATOMIC] [CONCURRENCY-FIBER-LIFETIME] `fiber_runtime.c`: when a fiber or a channel is freed. EmittedFiberLifetime.lean proves
#     what a new object holds, and what any calls of `held_hold` and `held_release` do in any order, whatever function stands at the address.
# Each has a list of broken versions of its C (ownership-breaks, fiber-breaks), and the broken code must contradict the theorems that the list names.
set -euo pipefail
if [ "$1" = --fiber ]; then
  shift
  gate=fiber-ir-lean emitted=EmittedRuntime breaks=fiber-breaks object=bin/fiber_runtime.o
  shipped=(held_init held_hold held_release) lemmas=(EmittedFiberObject) proofs=(EmittedFiberLifetime) allow=()
else
  gate=ownership-runtime-ir-lean emitted=EmittedOwnRt breaks=ownership-breaks object=bin/memory_ownership.o
  shipped=(tracked_drop osp_retain osp_retain_body osp_ownership_share osp_mem_snapshot_hold arc_request)
  lemmas=(EmittedOwnershipHeap EmittedOwnershipSteps) proofs=(EmittedOwnershipRuntime EmittedOwnershipLives) allow=(--allow-declared)
fi
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/$gate"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
take_part "${OWNERSHIP_RUNTIME_PART:-all}"
source "$root/scripts/proof/ir-import.sh"
source "$root/scripts/proof/runtime-ir.sh"
cc=${2:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
ensure_ir_lean "$1" "$out/ir_lean"
runtime_ir "$cc" "$out/runtime.ll" "$object"
functions "$out/runtime.ll" "${shipped[@]}" > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset LlvmSubset.Given TrackedHeap TrackedHeap.Steps TrackedHeap.Samples lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

# One variant of the compiled code, from LLVM IR to a checked Lean module.
translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  import_ir "$ir" "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" "$emitted" ${allow[@]+"${allow[@]}"} > "$dir/$emitted.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/$emitted.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/$emitted.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/$emitted.olean" "$dir/$emitted.lean"
}

# prove_shipped <folder>: the theorems about the code in the folder, and the files under them.
prove_shipped() {
  local module
  for module in "${lemmas[@]}" "${proofs[@]}"; do
    LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/$module.olean" "$module.lean" || return 1
  done
}

translate "$out/emitted.ll" "$out/emitted"
grep -m1 "Translated ${#shipped[@]} of ${#shipped[@]}" "$out/emitted/$emitted.lean"
# The broken versions are held against the shipped answers; only the proofs part proves and replays the shipped theorems.
if [[ $part == mutants ]]; then
  LEAN_PATH="$out/emitted:$lean_path" lean -DwarningAsError=true -o "$out/emitted/${lemmas[0]}.olean" "${lemmas[0]}.lean"
else
  prove_shipped "$out/emitted"
fi
claims_hold "$breaks"
[[ $part == mutants ]] || replay_claims
[[ $part != proofs ]] || exit 0
refuse_breaks "$breaks" "$object" "${shipped[@]}"
