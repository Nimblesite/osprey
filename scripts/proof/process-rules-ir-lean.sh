#!/usr/bin/env bash
# [IR-LEAN-PROCESS-RULES] [BUILTIN-PROCESS-KILL] [BUILTIN-PROCESS-RECYCLE] [BUILTIN-PROCESS-RELEASE] [BUILTIN-PROCESS-ORPHANS] [BUILTIN-PROCESS-STATUS] [BUILTIN-PROCESS-SPAWN-ARGV] [BUILTIN-PROCESS-TREE]
# Prove all 13 compiled C pure decisions in `system_runtime.c` (`process_rules.h`):
# handle liveness, kill/reap/exit/capture outcomes, watchdog replacement/room,
# `spawnArgv` stdio dispatch + `runArgv` tail drain (#786), and tree-freeze rules (#787)
# via `ir_lean`, replay all 35 theorems in Osprey's proof kernel across gc, arc and wasm32,
# then verify all 29 LLVM IR mutants lose their theorems in Lean's kernel.
#   process-rules-ir-lean.sh <osprey> [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/process-rules-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
runtime="$root/src/toolchain/compiler/runtime"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
source "$root/scripts/proof/runtime-ir.sh"
cc=${2:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
runtime_ir "$cc" "$out/runtime.ll" bin/system_runtime.o
"$mlir_bin/llvm-extract" -S --func=osp_process_handle_live --func=osp_process_kill_outcome --func=osp_process_record_freed \
  --func=osp_guard_replace --func=osp_guard_has_room \
  --func=osp_process_exit_status --func=osp_capture_status_outcome --func=osp_capture_signal_outcome \
  --func=osp_stdio_mode_kind --func=osp_capture_tail_more \
  --func=osp_tree_should_add --func=osp_tree_freeze_more --func=osp_process_reap_action "$out/runtime.ll" \
  | sed -E 's/, !tbaa ![0-9]+//' > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset LlvmSubset.Words lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  import_ir "$ir" "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedProcessRt --allow-declared > "$dir/EmittedProcessRt.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedProcessRt.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedProcessRt.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedProcessRt.olean" "$dir/EmittedProcessRt.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/$2.olean" "$2.lean"; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 13 of 13' "$out/emitted/EmittedProcessRt.lean"
prove_module "$out/emitted" EmittedProcessStatus
prove_module "$out/emitted" EmittedProcessRules

spawn_replay_chunks "$out/emitted" EmittedProcessStatus process_status 5 \
  "EmittedProcessStatus.exit_status_exited_forall=propext, Quot.sound" \
  "EmittedProcessStatus.exit_status_signal_forall=propext, Quot.sound" \
  "EmittedProcessStatus.exit_status_fallback_forall=propext, Quot.sound" \
  "EmittedProcessStatus.capture_status_signal_forall=propext" \
  "EmittedProcessStatus.capture_status_normal_forall=propext" \
  EmittedProcessStatus.capture_status_dead_forall=none \
  "EmittedProcessStatus.capture_signal_dead_forall=propext, Quot.sound" \
  "EmittedProcessStatus.capture_signal_negative_forall=propext, Quot.sound" \
  "EmittedProcessStatus.capture_signal_kept_forall=propext, Quot.sound"
spawn_replay_chunks "$out/emitted" EmittedProcessRules process_rules 10 \
  EmittedProcessRules.kill_dead_handle=none \
  EmittedProcessRules.kill_live_handle=none \
  "EmittedProcessRules.live_own_handle=propext" \
  "EmittedProcessRules.dead_after_slot_reuse=propext" \
  "EmittedProcessRules.dead_never_issued=propext" \
  "EmittedProcessRules.freed_by_last_use=propext" \
  EmittedProcessRules.only_a_lost_watchdog_is_replaced=none \
  "EmittedProcessRules.room_every=propext" \
  "EmittedProcessRules.stdio_no_other_stream=propext, Quot.sound" \
  "EmittedProcessRules.stdio_null=propext, Quot.sound" \
  "EmittedProcessRules.stdio_input_only_reads=propext, Quot.sound" \
  "EmittedProcessRules.stdio_output_pipe=propext, Quot.sound" \
  "EmittedProcessRules.stdio_output_only_writes=propext, Quot.sound" \
  "EmittedProcessRules.capture_tail_takes_the_rest=propext" \
  "EmittedProcessRules.capture_tail_stops_at_cap=propext" \
  EmittedProcessRules.capture_tail_stops_when_unready=none \
  EmittedProcessRules.tree_never_adds_self=none \
  EmittedProcessRules.tree_never_adds_duplicate=none \
  EmittedProcessRules.tree_never_adds_unrelated=none \
  EmittedProcessRules.tree_catches_every_relative=none \
  "EmittedProcessRules.tree_freeze_looks_again=propext" \
  "EmittedProcessRules.tree_freeze_ends=propext" \
  EmittedProcessRules.tree_freeze_settles=none \
  "EmittedProcessRules.reap_kills_only_the_ended=propext, Quot.sound" \
  "EmittedProcessRules.reap_waits_for_the_taken=propext, Quot.sound" \
  "EmittedProcessRules.reap_leaves_the_running=propext, Quot.sound"
await_all

reject_in() {
  local module=$1 fault=$2 edit=$3 dir="$out/mutations/$2"
  shift 3
  sed -E "$edit" "$out/emitted.ll" > "$dir.ll"
  if cmp -s "$out/emitted.ll" "$dir.ll"; then
    echo "the $fault mutation changed nothing" >&2
    return 1
  fi
  translate "$dir.ll" "$dir"
  if prove_module "$dir" "$module" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  local theorem
  for theorem in "$@"; do
    kernel_rejected_at "$module.lean" "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

reject() { reject_in EmittedProcessRules "$@"; }
reject_status() { reject_in EmittedProcessStatus "$@"; }

# 1. A refused kill reported as Success.
spawn reject refusal-ignored 's/i64 -2, i64 0/i64 0, i64 0/' kill_live_handle
# 2. A dead handle's kill reported as Success.
spawn reject dead-handle-ended 's/, i64 -1$/, i64 0/' kill_dead_handle
# 3. A released handle live again once a later handle reuses its slot.
spawn reject reused-slot-live 's/icmp eq i64 %0, %1/icmp sge i64 %0, %1/' dead_after_slot_reuse
# 4. Handle 0 live.
spawn reject zero-handle-live 's/icmp sgt i64 %1, 0/icmp sgt i64 %1, -1/' dead_never_issued
# 5. A record freed while it is still in the table.
spawn reject freed-in-table 's/and i1 (%1, %3|%3, %1)/or i1 \1/' freed_by_last_use
# 6. A record freed while an await still holds it.
spawn reject freed-while-used 's/icmp eq i64 %0, 0$/icmp sge i64 %0, 0/' freed_by_last_use
# 7. A watchdog replaced on any failed send, not only once its peer is gone.
spawn reject replace-on-any-error 's/or i1 (%1, %3|%3, %1)/and i1 \1/' only_a_lost_watchdog_is_replaced
# 8. A live watchdog replaced, which ends every child.
spawn reject replace-live 's/xor i1 %0, true/xor i1 %0, false/' only_a_lost_watchdog_is_replaced
# 9. A group registered past the end of a full table.
spawn reject full-table-accepted 's/icmp slt i64 %0, %1/icmp sle i64 %0, %1/' room_every
# 10. A signal death reported as positive +N instead of -N (collides with exit codes).
spawn reject_status signal-not-negated 's/sub nsw i64 0, %3/add nsw i64 0, %3/' exit_status_answer
# 10b. The right negation with a promise it cannot keep: every positive signal is poison ([IR-LEAN-POISON]).
spawn reject_status signal-false-promise 's/sub nsw i64 0, %3/sub nuw i64 0, %3/' exit_status_answer
# 11. Normal exit code dropped in favor of the signal/fallback path.
spawn reject_status exit-status-drops-exited '/@osp_process_exit_status/,/^}/ s/select i1 %0, i64 %1, i64 %9/select i1 %0, i64 %9, i64 %9/' exit_status_answer
# 12. Fallback code dropped in favor of exit_code when neither exited nor signaled.
spawn reject_status exit-status-drops-fallback '/@osp_process_exit_status/,/^}/ s/select i1 %7, i64 %8, i64 %4/select i1 %7, i64 %8, i64 %1/' exit_status_answer
# 13. runStatus reports exit code even when a signal ended the process.
spawn reject_status capture-signal-ignored 's/i64 -2, i64 %1/i64 %1, i64 %1/' capture_status_answer
# 14. Dead capture handle leaks exit code instead of -1 in runStatus.
spawn reject_status capture-dead-status-leaks '/@osp_capture_status_outcome/,/^}/ s/select i1 %0, i64 %5, i64 -1/select i1 %0, i64 %5, i64 %1/' capture_status_answer
# 15. runSignal accepts a negative signal on a live handle.
spawn reject_status capture-neg-signal-accepted '/@osp_capture_signal_outcome/,/^}/ s/select i1 %0, i64 %3, i64 -1/select i1 %0, i64 %1, i64 -1/' capture_signal_answer
# 16. Dead capture handle leaks raw signal instead of -1 in runSignal.
spawn reject_status capture-dead-signal-leaks '/@osp_capture_signal_outcome/,/^}/ s/select i1 %0, i64 %3, i64 -1/select i1 %0, i64 %3, i64 %1/' capture_signal_answer
# 17. Out-of-range stdio stream 3 accepted instead of BAD (#786).
spawn reject stdio-stream-oob-accepted '/@osp_stdio_mode_kind/,/^}/ s/icmp sgt i64 %0, 2/icmp sgt i64 %0, 3/' stdio_answer
# 17b. A negative stream accepted: the sign bit drops out of the range check.
spawn reject stdio-negative-stream-accepted '/@osp_stdio_mode_kind/,/^}/ s/or i32 (%[0-9]+), (%[0-9]+)/or i32 \2, \2/' stdio_answer
# 18. Bare `>` with empty path opens a write file (#786).
spawn reject stdio-empty-write-path '/@osp_stdio_mode_kind/,/^}/ s/and i1 %4, %5/or i1 %4, %5/' stdio_answer
# 19. Stdin (stream 0) falls through to stdout/stderr modes and allows `pipe` (#786).
spawn reject stdio-stdin-allows-pipe '/@osp_stdio_mode_kind/,/^}/ s/icmp eq i64 %0, 0/icmp eq i64 %0, -1/' stdio_answer
# 20. Tail drain continues past cap (#786).
spawn reject capture-tail-past-cap '/@osp_capture_tail_more/,/^}/ s/icmp slt i64 %0, %1/icmp sle i64 %0, %1/' capture_tail_stops_at_cap
# 21. Tail drain continues when pipe is unready (#786).
spawn reject capture-tail-ignores-ready '/@osp_capture_tail_more/,/^}/ s/and i1 %2, %4/or i1 %2, %4/' capture_tail_stops_when_unready
# 22. Tree freeze adds own process (#787).
spawn reject tree-adds-self '/@osp_tree_should_add/,/^}/ s/or i1 %2, %3/and i1 %2, %3/' tree_never_adds_self
# 23. Tree freeze requires both group AND parent, missing setsid/setpgid children (#787).
spawn reject tree-misses-escaped-child '/@osp_tree_should_add/,/^}/ s/or i1 %0, %1/and i1 %0, %1/' tree_catches_every_relative
# 24. Tree freeze continues past round bound (#787).
spawn reject tree-freeze-past-bound '/@osp_tree_freeze_more/,/^}/ s/icmp slt i64 %1, %2/icmp sle i64 %1, %2/' tree_freeze_ends
# 25. Tree freeze ignores fixpoint and keeps spinning (#787).
spawn reject tree-freeze-ignores-fixpoint '/@osp_tree_freeze_more/,/^}/ s/and i1 %0, %4/or i1 %0, %4/' tree_freeze_settles
# 26. Reap action kills group even when leader has not exited or was host-reaped (#787).
spawn reject reap-kills-reused-pid '/@osp_process_reap_action/,/^}/ s/select i1 %2, i64 2, i64 %3/select i1 %2, i64 2, i64 2/' reap_answer
# 27. Reap action skips group kill on exited leader (#787).
spawn reject reap-skips-group-kill '/@osp_process_reap_action/,/^}/ s/select i1 %2, i64 2, i64 %3/select i1 %2, i64 1, i64 %3/' reap_answer
await_all
