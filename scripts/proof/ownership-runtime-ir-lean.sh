#!/usr/bin/env bash
# Prove two parts of the compiled C runtime via `ir_lean`: each on the IR that the release build's own command makes of its file, its
# functions cut out by name, nothing rewritten by hand. Every theorem is replayed in Osprey's proof kernel under each backend, and each
# broken version of the compiled code must lose its theorems in Lean's kernel.
#   ownership-runtime-ir-lean.sh <osprey> [cc]
#     [IR-LEAN-OWNERSHIP-RT] [MEM-OWNERSHIP-STATIC] [FAILURE-EXPLICIT] `memory_ownership.c` as it ships, inlining on: what each of its functions
#     that changes a block does (EmittedOwnershipRuntime.lean), and what any calls on one block do (EmittedOwnershipLives.lean).
#   ownership-runtime-ir-lean.sh --fiber <osprey> [cc]
#     [IR-LEAN-ATOMIC] [CONCURRENCY-FIBER-LIFETIME] `fiber_runtime.c`: when a fiber or a channel is freed. EmittedFiberLifetime.lean proves
#     what any calls of `held_hold` and `held_release` do in any order, from any holders word.
set -euo pipefail
if [ "$1" = --fiber ]; then
  shift
  gate=fiber-ir-lean emitted=EmittedRuntime proofs=EmittedFiberLifetime allow=()
else
  gate=ownership-runtime-ir-lean emitted=EmittedOwnRt proofs=EmittedOwnershipRuntime allow=(--allow-declared)
fi
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/$gate"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
source "$root/scripts/proof/runtime-ir.sh"
cc=${2:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
if [ "$gate" = fiber-ir-lean ]; then
  runtime_ir "$cc" "$out/runtime.ll" bin/fiber_runtime.o
  "$mlir_bin/llvm-extract" -S --func=held_hold --func=held_release "$out/runtime.ll" -o "$out/emitted.ll"
else
  shipped=(tracked_drop osp_retain osp_retain_body osp_ownership_share osp_mem_snapshot_hold arc_request)
  runtime_ir "$cc" "$out/runtime.ll" bin/memory_ownership.o
  functions "$out/runtime.ll" "${shipped[@]}" > "$out/emitted.ll"
fi
cd "$tools"
lake build LlvmSubset TrackedHeap TrackedHeap.Steps TrackedHeap.Samples lean4export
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

# prove_module <folder> [module]: the theorems of that file, about the code in the folder.
prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/${2:-$proofs}.olean" "${2:-$proofs}.lean"; }

# prove_shipped <folder>: both files of theorems about `memory_ownership.c`, and the two under them.
prove_shipped() {
  prove_module "$1" EmittedOwnershipHeap && prove_module "$1" EmittedOwnershipSteps && prove_module "$1" && prove_module "$1" EmittedOwnershipLives
}

translate "$out/emitted.ll" "$out/emitted"
# Each mutant is valid LLVM IR in the supported subset. It must reach its theorem and be refused there by Lean's kernel.
reject() {
  local fault=$1 edit=$2 dir="$out/mutations/$1"
  shift 2
  sed -E "$edit" "$out/emitted.ll" > "$dir.ll"
  if cmp -s "$out/emitted.ll" "$dir.ll"; then
    echo "the $fault mutation changed nothing" >&2
    return 1
  fi
  translate "$dir.ll" "$dir"
  if prove_module "$dir" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  local theorem
  for theorem in "$@"; do
    kernel_rejected_at "$proofs.lean" "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

if [ "$gate" = fiber-ir-lean ]; then
  grep -m1 'Translated 2 of 2' "$out/emitted/EmittedRuntime.lean"
  grep -c 'atomicrmw' "$out/emitted/EmittedRuntime.lean" | grep -qx 2
  prove_module "$out/emitted"
  # Osprey's kernel replays each theorem; the axioms are pinned.
  spawn_replay_chunks "$out/emitted" EmittedFiberLifetime EmittedFiberLifetime 3 \
    "EmittedFiberLifetime.stays_while_held=propext, Quot.sound" \
    "EmittedFiberLifetime.last_release_frees=propext, Quot.sound" \
    "EmittedFiberLifetime.no_call_after_the_free=propext, Quot.sound"
  await_all
  # `release` and `after_hold` are the steps every theorem of the file stands on: what one call of each compiled
  # function does, for every word. A broken function loses its step, and with it the theorems.
  # A release that counts up never frees; one that frees unless it is the last frees under the other holders.
  reject leak 's/atomicrmw sub /atomicrmw add /' release
  reject early-free 's/icmp eq i64 (%[0-9]+), 1$/icmp ne i64 \1, 1/' release
  # Changed numbers: the last holder is taken for the one before or after it, and a release that takes two holds.
  reject frees-at-two 's/icmp eq i64 (%[0-9]+), 1$/icmp eq i64 \1, 2/' release
  reject frees-at-zero 's/icmp eq i64 (%[0-9]+), 1$/icmp eq i64 \1, 0/' release
  reject release-takes-two 's/atomicrmw sub ptr %0, i64 1 /atomicrmw sub ptr %0, i64 2 /' release
  # The last release frees nothing, or hands `free` no object.
  reject never-frees '/tail call void %[0-9]+\(ptr noundef nonnull %0\)/d' release
  reject frees-nothing-handed 's/(tail call void %[0-9]+)\(ptr noundef nonnull %0\)/\1(ptr noundef null)/' release
  # A hold that overwrites the count loses the other holders; one that adds two or takes one away miscounts;
  # one that never looks at the object misses that it is gone.
  reject lost-hold 's/atomicrmw add /atomicrmw xchg /' after_hold
  reject hold-adds-two 's/atomicrmw add ptr %0, i64 1 /atomicrmw add ptr %0, i64 2 /' after_hold
  reject hold-subtracts 's/atomicrmw add /atomicrmw sub /' after_hold
  reject blind-hold '/atomicrmw add /d' after_hold
  exit
fi

grep -m1 'Translated 6 of 6' "$out/emitted/EmittedOwnRt.lean"
prove_shipped "$out/emitted"
claims_hold ownership-breaks
replay_claims
refuse_breaks ownership-breaks bin/memory_ownership.o "${shipped[@]}"
