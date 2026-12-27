#!/usr/bin/env bash
# [IR-LEAN-OWNERSHIP-RT] [MEM-OWNERSHIP-STATIC] [FAILURE-EXPLICIT]
# Prove the compiled C runtime of `memory_ownership.c` (`tracked_drop`,
# `osp_retain`, `own_take`, `own_share_handle`, and `arc_request`) via `ir_lean` and replay
# every theorem in Osprey's proof kernel across gc, arc, and wasm32, then verify
# four LLVM IR mutants lose their theorems in Lean's kernel.
#   ownership-runtime-ir-lean.sh <osprey> [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/ownership-runtime-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
runtime="$root/src/toolchain/compiler/runtime"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
source "$root/scripts/proof/runtime-ir.sh"
cc=${2:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
# Inlining is off, so this is NOT the IR of the archive: there `own_share_handle` and `own_take` have no IR of
# their own, and `arc_request`, `osp_retain` and `tracked_drop` carry copies of their callees.
runtime_ir "$cc" "$out/runtime.ll" bin/memory_ownership.o "$RUNTIME_IR_INLINING_OFF"
"$mlir_bin/llvm-extract" -S --func=tracked_drop --func=osp_retain --func=own_take --func=own_share_handle --func=arc_request "$out/runtime.ll" \
  | sed -E 's/, !tbaa ![0-9]+//' > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  import_ir "$ir" "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedOwnRt --allow-declared > "$dir/EmittedOwnRt.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedOwnRt.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedOwnRt.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedOwnRt.olean" "$dir/EmittedOwnRt.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedOwnershipRuntime.olean" EmittedOwnershipRuntime.lean; }

translate "$out/emitted.ll" "$out/emitted"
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
    kernel_rejected_at EmittedOwnershipRuntime.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

# 1. Oversize truncation bug (`size > UINT32_MAX` flipped to `slt`).
reject oversize-allowed 's/icmp sgt i64 %0, 4294967295/icmp slt i64 %0, 4294967295/' request_oversize_rejected request_valid_raw_allocates
# 2. Zero-length string bug (`size < 1` flipped to `sgt`).
reject string-zero-allowed 's/icmp slt i64 %0, 1/icmp sgt i64 %0, 1/' request_string_zero_rejected request_string_neg_rejected
# 3. Moving handover broken (leaves `rc = 2` instead of `1` on drop).
reject broken-handover 's/store i32 1, ptr %8/store i32 2, ptr %8/' drop_moving_handover
# 4. Handle saturation broken (`phi [ -1, ... ]` replaced by `[ 0, ... ]` parks handle on overflow).
reject broken-handle-sat 's/\[ -1,/[ 0,/' share_handle_saturates
