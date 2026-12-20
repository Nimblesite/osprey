#!/usr/bin/env bash
# [IR-LEAN-LOOP-RECORDS] [OPT-LOOP-RECORD-SPLIT] [GC-ARC-PERCEUS] Prove Osprey's
# emitted `--memory=arc` LLVM IR for a loop that threads a record of ints
# (#565) in `loop_records.osp`:
#   osprey --llvm --memory=arc -> mlir-translate | mlir-opt -> ir_lean -> Lean
# The split's loops (`step$split`, `bump$split`, `run$fold0$split`) never call
# themselves, hold exactly one loop, allocate in no block of it, and build the
# record on every way out; for EVERY starting field value, zero, one and three
# steps return the exact fields after exactly one allocation. Each theorem is
# replayed in Osprey's proof kernel across gc, arc and wasm32, and six
# compiler-bug LLVM IR mutants (an allocation inside the loop body, a field
# store dropped on exit, two exit fields swapped, the loop counter update
# dropped, and an allocation inside, and a dropped sum store in, the fold's
# step) must each lose their theorems in Lean's kernel.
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

# Every theorem replays on gc, arc and wasm32: one lean4export per pair of
# theorems, each pair checked as a batch on the three backends in parallel.
# The fold's two universal runs (`runFoldSplit_empty`, `runFoldSplit_one`) are
# the longest reductions in Osprey's kernel, so each shares a chunk with a
# cheap theorem rather than with the other [IR-LEAN-KERNEL-RFL].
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
mutate() {
  awk -v fault="$1" '
    /^define / {
      in_step = /@step\$split\(/
      in_fold = /@run\$fold0\$split\(/
      block = -1
      done_mut = 0
    }
    /^L[0-9]+:/ { block = substr($1, 2) + 0 }
    in_step && fault == "alloc-in-loop" && /^L2:/ {
      print; print "  %rm1 = call i8* @osp_alloc(i64 32)"; changed++; next
    }
    in_fold && fault == "fold-alloc-in-loop" && /^L7:/ {
      print; print "  %rm1 = call i8* @osp_alloc(i64 32)"; changed++; next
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
    END {exit changed != (fault == "swap-exit-fields" ? 2 : 1)}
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
reject drop-counter stepSplit_one stepSplit_three step_three main_runs_clean
reject drop-exit-store stepSplit_zero stepSplit_one stepSplit_three step_three main_runs_clean
reject swap-exit-fields stepSplit_zero stepSplit_one stepSplit_three step_three main_runs_clean
reject fold-alloc-in-loop runFoldSplit_alloc_exit runFoldSplit_one runFold_one run_one main_runs_clean
reject fold-drop-sum-store runFoldSplit_one runFold_one run_one main_runs_clean
