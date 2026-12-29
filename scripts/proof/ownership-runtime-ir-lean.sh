#!/usr/bin/env bash
# Prove two parts of the compiled C runtime via `ir_lean`: each on the IR that the release build's own command makes of its file, its
# functions cut out by name, nothing rewritten by hand. Every theorem is replayed in Osprey's proof kernel under each backend, and each
# broken version of the compiled code must lose its theorems in Lean's kernel.
#   ownership-runtime-ir-lean.sh <osprey> [cc]
#     [IR-LEAN-OWNERSHIP-RT] [MEM-OWNERSHIP-STATIC] [FAILURE-EXPLICIT] `memory_ownership.c`: `tracked_drop`, `osp_retain`, `own_take`,
#     `own_share_handle` and `arc_request`, in EmittedOwnershipRuntime.lean.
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
  # Inlining is off, so this is NOT the IR of the archive: there `own_share_handle` and `own_take` have no IR of
  # their own, and `arc_request`, `osp_retain` and `tracked_drop` carry copies of their callees.
  runtime_ir "$cc" "$out/runtime.ll" bin/memory_ownership.o "$RUNTIME_IR_INLINING_OFF"
  "$mlir_bin/llvm-extract" -S --func=tracked_drop --func=osp_retain --func=own_take --func=own_share_handle --func=arc_request "$out/runtime.ll" \
    | sed -E 's/, !tbaa ![0-9]+//' > "$out/emitted.ll"
fi
cd "$tools"
lake build LlvmSubset lean4export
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

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/$proofs.olean" "$proofs.lean"; }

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

grep -m1 'Translated 5 of 5' "$out/emitted/EmittedOwnRt.lean"
prove_module "$out/emitted"

export_and_replay() {
  local name=$1 axioms=${2:-propext}
  LEAN_PATH="$out/emitted:$lean_path" "$exporter" EmittedOwnershipRuntime -- "EmittedOwnershipRuntime.$name" > "$out/emitted/$name.ndjson"
  replay "$name.ndjson" "EmittedOwnershipRuntime.$name" "$axioms" "$out/emitted"
}

for name in drop_owned drop_moving_handover drop_shared_quarantined \
            drop_held_to_owned drop_held_decrement drop_parked drop_immortal_any \
            retain_owned_moves retain_moving_quarantines share_handle_rejects_raw \
            request_string_zero_rejected request_string_neg_rejected request_string_one_accepted \
            request_oversize_rejected request_neg_raw_clamps_to_zero request_valid_raw_allocates; do
  spawn export_and_replay "$name" "none"
done
await_all

# 1. Oversize truncation bug (`size > UINT32_MAX` flipped to `slt`).
reject oversize-allowed 's/icmp sgt i64 %0, 4294967295/icmp slt i64 %0, 4294967295/' request_oversize_rejected request_valid_raw_allocates
# 2. Zero-length string bug (`size < 1` flipped to `sgt`).
reject string-zero-allowed 's/icmp slt i64 %0, 1/icmp sgt i64 %0, 1/' request_string_zero_rejected request_string_neg_rejected
# 3. Moving handover broken (leaves `rc = 2` instead of `1` on drop).
reject broken-handover 's/store i32 1, ptr %8/store i32 2, ptr %8/' drop_moving_handover
# 4. Handle saturation broken (`phi [ -1, ... ]` replaced by `[ 0, ... ]` parks handle on overflow).
reject broken-handle-sat 's/\[ -1,/[ 0,/' share_handle_saturates
