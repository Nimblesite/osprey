#!/usr/bin/env bash
# [IR-LEAN-PROCESS-RULES] [BUILTIN-PROCESS-KILL] [BUILTIN-PROCESS-RECYCLE] [BUILTIN-PROCESS-RELEASE] [BUILTIN-PROCESS-ORPHANS] [BUILTIN-PROCESS-STATUS]
# Prove the compiled C of the process table's pure decisions in `system_runtime.c`
# (`osp_process_kill_outcome`, `osp_process_handle_live`, `osp_process_record_freed`,
# `osp_process_exit_status`, `osp_capture_status_outcome`, `osp_capture_signal_outcome`) and of
# the child watchdog's (`osp_guard_replace`, `osp_guard_has_room`) via `ir_lean`, replay its
# theorems in Osprey's proof kernel across gc, arc and wasm32, then verify fourteen LLVM IR
# mutants lose their theorems in Lean's kernel.
#   process-rules-ir-lean.sh <osprey> [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/process-rules-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
runtime="$root/src/toolchain/compiler/runtime"
source "$root/scripts/proof/replay.sh"
cc=${2:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$cc" -S -emit-llvm -O2 -fno-inline -std=c11 -D_GNU_SOURCE -I "$runtime" "$runtime/system_runtime.c" -o "$out/runtime.ll"
"$mlir_bin/llvm-extract" -S --func=osp_process_handle_live --func=osp_process_kill_outcome --func=osp_process_record_freed \
  --func=osp_guard_replace --func=osp_guard_has_room \
  --func=osp_process_exit_status --func=osp_capture_status_outcome --func=osp_capture_signal_outcome "$out/runtime.ll" \
  | sed -E 's/, !tbaa ![0-9]+//' > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  "$mlir_bin/mlir-translate" --import-llvm "$ir" 2> /dev/null | "$mlir_bin/mlir-opt" --mlir-print-op-generic > "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedProcessRt --allow-declared > "$dir/EmittedProcessRt.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedProcessRt.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedProcessRt.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedProcessRt.olean" "$dir/EmittedProcessRt.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedProcessRules.olean" EmittedProcessRules.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 8 of 8' "$out/emitted/EmittedProcessRt.lean"
prove_module "$out/emitted"

export_and_replay() {
  local name=$1 axioms=${2:-none}
  LEAN_PATH="$out/emitted:$lean_path" "$exporter" EmittedProcessRules -- "EmittedProcessRules.$name" > "$out/emitted/$name.ndjson"
  replay "$name.ndjson" "EmittedProcessRules.$name" "$axioms" "$out/emitted"
}

for name in kill_outcome_exact kill_dead_handle kill_after_exit kill_running_ended \
            kill_running_refused live_own_handle live_first_handle dead_after_slot_reuse \
            dead_before_issue dead_zero_handle dead_negative_handle freed_by_last_use \
            kept_while_used kept_in_table replace_exact live_watchdog_kept room_below_capacity \
            full_table_refused exit_status_exact exit_status_exited_forall exit_status_normal \
            exit_status_signals exit_status_fallback capture_status_exact \
            capture_status_dead_forall capture_dead_handle_refused \
            capture_exit_vs_signal_disjoint capture_negative_signal_refused; do
  spawn export_and_replay "$name" "none"
done
for name in capture_signal_exact capture_signal_dead_forall \
            capture_signal_negative_refused_forall; do
  spawn export_and_replay "$name" "propext, Quot.sound"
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
    kernel_rejected_at EmittedProcessRules.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

# 1. A refused kill reported as Success.
reject refusal-ignored 's/i64 -2, i64 0/i64 0, i64 0/' kill_outcome_exact kill_running_refused
# 2. A dead handle's kill reported as Success.
reject dead-handle-ended 's/, i64 -1$/, i64 0/' kill_outcome_exact kill_dead_handle
# 3. A released handle live again once a later handle reuses its slot.
reject reused-slot-live 's/icmp eq i64 %0, %1/icmp sge i64 %0, %1/' dead_after_slot_reuse
# 4. Handle 0 live.
reject zero-handle-live 's/icmp sgt i64 %1, 0/icmp sgt i64 %1, -1/' dead_zero_handle
# 5. A record freed while it is still in the table.
reject freed-in-table 's/and i1 (%1, %3|%3, %1)/or i1 \1/' kept_in_table
# 6. A record freed while an await still holds it.
reject freed-while-used 's/icmp eq i64 %0, 0$/icmp sge i64 %0, 0/' kept_while_used
# 7. A watchdog replaced on any failed send, not only once its peer is gone.
reject replace-on-any-error 's/or i1 (%1, %3|%3, %1)/and i1 \1/' replace_exact
# 8. A live watchdog replaced, which ends every child.
reject replace-live 's/xor i1 %0, true/xor i1 %0, false/' live_watchdog_kept
# 9. A group registered past the end of a full table.
reject full-table-accepted 's/icmp slt i64 %0, %1/icmp sle i64 %0, %1/' full_table_refused
# 10. A signal death reported as positive +N instead of -N (collides with exit codes).
reject signal-not-negated 's/sub nsw i64 0, %3/add nsw i64 0, %3/' exit_status_exact exit_status_signals
# 11. Normal exit code dropped in favor of the signal/fallback path.
reject exit-status-drops-exited '/@osp_process_exit_status/,/^}/ s/select i1 %0, i64 %1, i64 %9/select i1 %0, i64 %9, i64 %9/' exit_status_exact exit_status_normal
# 12. runStatus reports exit code even when a signal ended the process.
reject capture-signal-ignored 's/i64 -2, i64 %1/i64 %1, i64 %1/' capture_status_exact capture_exit_vs_signal_disjoint
# 13. Dead capture handle leaks exit code instead of -1 in runStatus.
reject capture-dead-status-leaks '/@osp_capture_status_outcome/,/^}/ s/select i1 %0, i64 %5, i64 -1/select i1 %0, i64 %5, i64 %1/' capture_status_exact capture_dead_handle_refused
# 14. runSignal accepts a negative signal on a live handle.
reject capture-neg-signal-accepted '/@osp_capture_signal_outcome/,/^}/ s/select i1 %0, i64 %3, i64 -1/select i1 %0, i64 %1, i64 -1/' capture_signal_exact capture_negative_signal_refused
