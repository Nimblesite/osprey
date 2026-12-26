#!/usr/bin/env bash
# [IR-LEAN-DEADLINE-RT] [ERR-DEADLINE] [ERR-MODEL-GAPS-CLOCK]
# Prove the compiled C runtime deadline helpers in `fiber_runtime.c`
# (`fiber_cutoff_ms`, `fiber_ms_left`, `fiber_deadline_from_budget`,
# `fiber_cutoff_reached`, `fiber_cutoff_remaining_ms`, `fiber_shielded`,
# `fiber_state_reached`, `fiber_state_remaining_ms`) via `ir_lean --allow-declared` and replay every
# theorem in Osprey's proof kernel across gc, arc and wasm32, then verify four
# LLVM IR mutants lose their theorems in Lean's kernel.
#   deadline-runtime-ir-lean.sh <osprey> [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/deadline-runtime-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
runtime="$root/src/toolchain/compiler/runtime"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
cc=${2:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$cc" -S -emit-llvm -O2 -fno-inline -std=c11 -D_GNU_SOURCE -DOSPREY_FIBER_TEST_CLOCK -I "$runtime" "$runtime/fiber_runtime.c" -o "$out/runtime.ll"
"$mlir_bin/llvm-extract" -S \
  --func=fiber_cutoff_ms \
  --func=fiber_ms_left \
  --func=fiber_deadline_from_budget \
  --func=fiber_cutoff_reached \
  --func=fiber_cutoff_remaining_ms \
  --func=fiber_shielded \
  --func=fiber_state_reached \
  --func=fiber_state_remaining_ms \
  "$out/runtime.ll" | sed -E 's/, !tbaa ![0-9]+//' > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  import_ir "$ir" "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedDeadlineRt --allow-declared > "$dir/EmittedDeadlineRt.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedDeadlineRt.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedDeadlineRt.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedDeadlineRt.olean" "$dir/EmittedDeadlineRt.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedDeadlineRuntime.olean" EmittedDeadlineRuntime.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 8 of 8' "$out/emitted/EmittedDeadlineRt.lean"
prove_module "$out/emitted"

export_and_replay() {
  local name=$1 axioms=$2
  LEAN_PATH="$out/emitted:$lean_path" "$exporter" EmittedDeadlineRuntime -- "EmittedDeadlineRuntime.$name" > "$out/emitted/$name.ndjson"
  replay "$name.ndjson" "EmittedDeadlineRuntime.$name" "$axioms" "$out/emitted"
}

for name in cutoff_normal_adds cutoff_zero_budget_immediate cutoff_negative_budget_immediate \
            cutoff_negative_clock_unchanged cutoff_saturates_at_max from_budget_normal from_budget_saturates \
            ms_left_before_cutoff ms_left_tie_is_zero ms_left_past_cutoff_is_zero ms_left_negative_clock_is_zero \
            cutoff_reached_before_is_false cutoff_reached_at_tie_is_true cutoff_remaining_before_is_one \
            untimed_never_expires committed_ignores_late_clock active_before_cutoff_runs \
            active_at_tie_sets_expired expired_flag_is_sticky \
            shielded_ignores_expired_flag no_shield_leaves_the_deadline_on open_finally_shields committed_return_shields \
            remaining_committed_is_neg_one remaining_at_tie_marks_expired remaining_before_cutoff_clamps; do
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
    kernel_rejected_at EmittedDeadlineRuntime.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

# 1. Drop saturating add in `fiber_cutoff_ms` (wraps on overflow instead of INT64_MAX).
reject no-saturate 's/select i1 %[0-9]+, i64 9223372036854775807, i64 (%[0-9]+)/select i1 false, i64 9223372036854775807, i64 \1/; s/(tail )?call i64 @llvm\.sadd\.sat\.i64\(i64 (%[0-9]+), i64 (%[0-9]+)\)/add i64 \2, \3/' \
  cutoff_saturates_at_max from_budget_saturates
# 2. Break tie-expiry (`ms_left == 0` flipped to `< 0`, so `now == cutoff` no longer expires).
reject tie-commits 's/icmp eq i64 (%[0-9]+), 0/icmp slt i64 \1, 0/' \
  cutoff_reached_at_tie_is_true active_at_tie_sets_expired remaining_at_tie_marks_expired
# 3. Drop `committed` shield (`!timed || committed` flipped to `and`), and the `finally` shield with it.
reject cleanup-expires-committed 's/or i1 (%[0-9]+), (%[0-9]+)/and i1 \1, \2/' \
  committed_ignores_late_clock shielded_ignores_expired_flag open_finally_shields committed_return_shields \
  remaining_committed_is_neg_one
# 4. Drop sticky `*expired = true` latch.
reject skip-expired-mark 's/store i8 1, ptr (%[0-9]+)/store i8 0, ptr \1/' \
  active_at_tie_sets_expired remaining_at_tie_marks_expired
