#!/usr/bin/env bash
# [IR-LEAN-LOOP-RECORDS] [OPT-LOOP-RECORD-SPLIT] [GC-ARC-PERCEUS] Prove Osprey's
# emitted `--memory=arc` LLVM IR for a loop that threads a record of ints
# (#565) in `loop_records.osp`:
#   osprey --llvm --memory=arc -> mlir-translate | mlir-opt -> ir_lean -> Lean
# The split's loops (`step$split`, `bump$split`, `run$fold0$split`) contain no
# direct self-call, wrapper call, or indirect call; `step$split` and
# `bump$split` hold one back-edge loop `[1, 2]` while `run$fold0$split` holds
# two (counted flat-span fast loop `[4, 5, 6]` and slow cursor fallback loop
# `[13..21]`), allocate in no block of any loop, and build the record on every
# path to any `ret`. Lean's kernel proves every universal theorem (including
# `runFoldSplit_{empty,past_end,one,two,slow_two}`, `runFold_one`, `run_one`);
# Osprey's proof kernel replays every `step*`/`bump*`/CFG/ledger theorem and
# concrete witnesses for `fn6` (#805) across gc, arc and wasm32. Eleven
# compiler-bug LLVM IR mutants (covering `*_is_loop`, `*_loop`, `*_alloc_exit`
# including backward unblocked exit bypass, `step$split`, `bump$split`, and
# both fast and slow loops of `run$fold0$split`) must each fail Lean's kernel.
#   loop-records-ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/loop-records-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
program="$root/src/osprey/examples/proof/safety/loop_records.osp"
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
  "$out/ir_lean" "$dir/emitted.mlir" EmittedLoopRecordsMod step bump run main > "$dir/EmittedLoopRecordsMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedLoopRecordsMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedLoopRecordsMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedLoopRecordsMod.olean" "$dir/EmittedLoopRecordsMod.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedLoopRecords.olean" EmittedLoopRecords.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 8 of ' "$out/emitted/EmittedLoopRecordsMod.lean"
prove_module "$out/emitted"

# Replay on gc, arc and wasm32: one lean4export per pair of theorems, checked
# across the three backends in parallel. Universal `step*`/`bump*`/CFG/ledger
# theorems replay directly; `fn6` behavioural theorems replay via their
# `_concrete` twins while #805 (symbolic `Int` walkOpen blowup on 34-block fn6)
# is open, while Lean's kernel proves all universal `∀` theorems above.
spawn_replay_chunks "$out/emitted" EmittedLoopRecords loop_records 2 \
  EmittedLoopRecords.stepSplit_is_loop=none \
  EmittedLoopRecords.stepSplit_loop=none \
  EmittedLoopRecords.stepSplit_alloc_exit=none \
  EmittedLoopRecords.stepSplit_zero=none \
  EmittedLoopRecords.stepSplit_one=none \
  EmittedLoopRecords.stepSplit_three=none \
  EmittedLoopRecords.step_three=none \
  EmittedLoopRecords.bumpSplit_is_loop=none \
  EmittedLoopRecords.bumpSplit_loop=none \
  EmittedLoopRecords.bumpSplit_alloc_exit=none \
  EmittedLoopRecords.bumpSplit_zero=none \
  EmittedLoopRecords.bumpSplit_one=none \
  EmittedLoopRecords.bumpSplit_three=none \
  EmittedLoopRecords.bump_three=none \
  EmittedLoopRecords.runFoldSplit_is_loop=none \
  EmittedLoopRecords.runFoldSplit_loop=none \
  EmittedLoopRecords.runFoldSplit_alloc_exit=none \
  EmittedLoopRecords.runFoldSplit_past_end_concrete=none \
  EmittedLoopRecords.runFoldSplit_empty_concrete=none \
  EmittedLoopRecords.runFold_one_concrete=none \
  EmittedLoopRecords.runFoldSplit_one_concrete=none \
  EmittedLoopRecords.runFoldSplit_two_concrete=none \
  EmittedLoopRecords.runFoldSplit_slow_two_concrete=none \
  EmittedLoopRecords.run_one_concrete=none \
  EmittedLoopRecords.main_runs_clean=none \
  "EmittedLoopRecords.step_ledger=propext, Quot.sound" \
  "EmittedLoopRecords.stepSplit_ledger=propext, Quot.sound" \
  "EmittedLoopRecords.bump_ledger=propext, Quot.sound" \
  "EmittedLoopRecords.bumpSplit_ledger=propext, Quot.sound" \
  "EmittedLoopRecords.run_ledger=propext, Quot.sound" \
  "EmittedLoopRecords.runFold_ledger=propext, Quot.sound" \
  "EmittedLoopRecords.runFoldSplit_ledger=propext, Quot.sound" \
  "EmittedLoopRecords.main_ledger=propext, Quot.sound"
await_all

# One compiler bug per fault, each on the loop it breaks: `fault` names the
# bug, and the regexes pin it to the block the emitted IR puts it in.
# Block-label → Lean-index map for `run$fold0$split` (fn6):
#   L4/L5/L7 = Lean blocks 4/5/6 (fast loop; L7 is fast-loop latch)
#   L8 = Lean block 7 (allocating exit), L10/L11/L9 = Lean blocks 8/9/10 (ret)
#   L12..L22 = Lean blocks 13..21 (slow loop; L22 is slow-loop latch)
mutate() {
  awk -v fault="$1" '
    /^define / {
      in_step = /@step\$split\(/
      in_bump = /@bump\$split\(/
      in_fold = /@run\$fold0\$split\(/
      block = -1
      done_mut = 0
    }
    /^L[0-9]+:/ { block = substr($1, 2) + 0 }
    in_step && fault == "alloc-in-loop" && /^L2:/ {
      print; print "  %rm1 = call i8* @osp_alloc(i64 32)"; changed++; next
    }
    in_step && fault == "step-self-call" && /^L5:/ {
      print; print "  %rm1 = call i8* @step$split(i64 0, i64 0, i64 0, i64 0, i64 0)"; changed++; next
    }
    in_step && block == 5 && !done_mut && fault == "step-self-loop" && /^  unreachable$/ {
      print "  br label %L5"; changed++; done_mut = 1; next
    }
    in_bump && block == 4 && changed < 2 && fault == "bump-swap-fields" && /store i64 %r[45], i64\* %r2[01]$/ {
      changed += sub(/store i64 %r4, i64\* %r20$/, "store i64 %r5, i64* %r20")
      changed += sub(/store i64 %r5, i64\* %r21$/, "store i64 %r4, i64* %r21")
    }
    in_fold && fault == "fold-alloc-in-loop" && /^L7:/ {
      print; print "  %rm1 = call i8* @osp_alloc(i64 32)"; changed++; next
    }
    in_fold && fault == "fold-slow-alloc-in-loop" && /^L22:/ {
      print; print "  %rm1 = call i8* @osp_alloc(i64 32)"; changed++; next
    }
    in_fold && block == 9 && fault == "fold-slow-bypass-alloc" && /phi i8\* \[ %r55, %L11 \]/ {
      changed += sub(/phi i8\* \[ %r55, %L11 \]/, "phi i8* [ null, %L11 ]")
    }
    in_fold && block == 22 && fault == "fold-slow-bypass-alloc" && /^  br label %L12$/ {
      print "  br label %L10"; changed++; next
    }
    in_step && block == 2 && !done_mut && fault == "drop-counter" && /store i64 %r12, i64\* %r0$/ {
      changed++; done_mut = 1; next
    }
    in_step && block == 4 && !done_mut && fault == "drop-exit-store" && /store i64 %r7, i64\* %r25$/ {
      changed++; done_mut = 1; next
    }
    in_step && block == 4 && changed < 2 && fault == "swap-exit-fields" && /store i64 %r[56], i64\* %r2[34]$/ {
      changed += sub(/store i64 %r5, i64\* %r23$/, "store i64 %r6, i64* %r23")
      changed += sub(/store i64 %r6, i64\* %r24$/, "store i64 %r5, i64* %r24")
    }
    in_fold && block == 7 && !done_mut && fault == "fold-drop-sum-store" && /store i64 %r45, i64\* %r1$/ {
      changed++; done_mut = 1; next
    }
    {print}
    END {
      want = (fault == "swap-exit-fields" || fault == "bump-swap-fields" || fault == "fold-slow-bypass-alloc") ? 2 : 1
      exit changed != want
    }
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
    kernel_rejected_at EmittedLoopRecords.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

reject alloc-in-loop stepSplit_alloc_exit stepSplit_one stepSplit_three step_three main_runs_clean
reject step-self-call stepSplit_is_loop
reject step-self-loop stepSplit_loop
reject drop-counter stepSplit_one stepSplit_three step_three main_runs_clean
reject drop-exit-store stepSplit_zero stepSplit_one stepSplit_three step_three main_runs_clean
reject swap-exit-fields stepSplit_zero stepSplit_one stepSplit_three step_three main_runs_clean
reject bump-swap-fields bumpSplit_zero bumpSplit_one bumpSplit_three bump_three main_runs_clean
reject fold-alloc-in-loop runFoldSplit_alloc_exit runFoldSplit_one runFoldSplit_two runFold_one run_one main_runs_clean
reject fold-slow-alloc-in-loop runFoldSplit_alloc_exit runFoldSplit_slow_two
reject fold-slow-bypass-alloc runFoldSplit_alloc_exit runFoldSplit_loop
reject fold-drop-sum-store runFoldSplit_one runFoldSplit_two runFold_one run_one main_runs_clean
