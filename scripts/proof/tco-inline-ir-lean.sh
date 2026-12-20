#!/usr/bin/env bash
# [IR-LEAN-TCO-INLINE] [GC-ARC-PERCEUS] Prove Osprey's emitted `--memory=arc`
# LLVM IR for general self-tail recursion (#507) and inline lambda beta-reduction
# composed with TCO (#512) in `tco_and_inline.osp`:
#   osprey --llvm --memory=arc -> mlir-translate | mlir-opt -> ir_lean -> Lean
# Each theorem is replayed in Osprey's proof kernel across gc, arc and wasm32,
# except where the replay lists below say otherwise, and four compiler-bug LLVM
# IR mutants (leaked per-iteration Result, double-free on varying managed slot,
# leaked list append, dropped loop counter store) must each lose their theorem
# in Lean's kernel.
#   tco-inline-ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/tco-inline-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
program="$root/src/osprey/examples/proof/safety/tco_and_inline.osp"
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
  "$out/ir_lean" "$dir/emitted.mlir" EmittedTcoInlineMod checkPos tailSumList tailGrowList tailCarried earlier predictRow main > "$dir/EmittedTcoInlineMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedTcoInlineMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedTcoInlineMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedTcoInlineMod.olean" "$dir/EmittedTcoInlineMod.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedTcoAndInline.olean" EmittedTcoAndInline.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 7 of ' "$out/emitted/EmittedTcoInlineMod.lean"
prove_module "$out/emitted"

export_and_replay() {
  local name=$1 axioms=${2:-none}
  LEAN_PATH="$out/emitted:$lean_path" "$exporter" EmittedTcoAndInline -- "EmittedTcoAndInline.$name" > "$out/emitted/$name.ndjson"
  replay "$name.ndjson" "EmittedTcoAndInline.$name" "$axioms" "$out/emitted"
}

# Lean's kernel checks tailGrowList_two on every row (prove_module above); Osprey's
# kernel replays tailGrowList_one. Its _two replay took 757 s locally on gc, over
# 48 min on a CI gc runner and 45-50+ min on arc and wasm, against the job's 50-min
# cap, so no row replays it. [IR-LEAN-KERNEL-RFL]
for name in tailSumList_no_self_call tailGrowList_no_self_call \
            tailCarried_no_self_call tailCarried_no_indirect_call \
            predictRow_uses_owned_insert predictRow_no_append_copy predictRow_no_indirect_call \
            main_no_indirect_call \
            checkPos_positive checkPos_negative \
            tailSumList_empty tailSumList_three \
            tailGrowList_zero tailGrowList_one \
            predictRow_zero; do
  spawn export_and_replay "$name" "none"
done
# tailCarried_two, tailCarried_early_error, predictRow_one, predictRow_two and
# main_runs_clean are checked by Lean's kernel in prove_module above. Osprey's
# kernel, which shares no evaluation, ran the heavy loop reductions past 40 min
# on gc after [IR-LEAN-KERNEL-RFL]; their replay waits on the cached loose-variable
# bound and memoising reducer.
for name in checkPos_ledger tailSumList_ledger tailGrowList_ledger tailCarried_ledger \
            earlier_ledger predictRow_ledger main_ledger; do
  spawn export_and_replay "$name" "propext, Quot.sound"
done
await_all

mutate() {
  awk -v fault="$1" '
    /^define / {
      in_sum = /@tailSumList\(/
      in_grow = /@tailGrowList\(/
      in_car = /@tailCarried\(/
      in_pred = /@predictRow\(/
      in_main = /@main\(/
      in_l5 = 0
      done_mut = 0
    }
    in_grow && /^L5:/ { in_l5 = 1 }
    in_main && !done_mut && fault == "leak-main-ys" && /call void @osp_release\(i8\* %r29\)/ {
      changed++; done_mut = 1; next
    }
    in_car && !done_mut && fault == "leak-tail-carried" && /call void @osp_release\(/ {
      changed++; done_mut = 1; next
    }
    in_grow && in_l5 && !done_mut && fault == "double-free-grow" && /store i8\* null, i8\*\* %arc\.s1/ {
      changed++; done_mut = 1; next
    }
    fault == "leak-grow-append" && /^declare i8\* @osprey_list_append_take_owned\(/ {
      print; sub(/_take_owned\(/, "_of("); sub(/, i8\*\*\)/, ")")
    }
    in_grow && !done_mut && fault == "leak-grow-append" && /@osprey_list_append_take_owned\(/ {
      changed += sub(/_take_owned\(/, "_of(") && sub(/, i8\*\* %r[0-9]+\)/, ")"); done_mut = 1
    }
    in_pred && !done_mut && fault == "predict-drop-seed-retain" && /call void @osp_retain\(i8\* %\$p0\)/ {
      changed++; done_mut = 1; next
    }
    fault == "predict-leak-append" && /^declare i8\* @osprey_list_append_take_owned\(/ {
      print; sub(/_take_owned\(/, "_of("); sub(/, i8\*\*\)/, ")")
    }
    in_pred && !done_mut && fault == "predict-leak-append" && /@osprey_list_append_take_owned\(/ {
      changed += sub(/_take_owned\(/, "_of(") && sub(/, i8\*\* %r[0-9]+\)/, ")"); done_mut = 1
    }
    in_sum && !done_mut && fault == "drop-loop-store" && /store i64 %r[0-9]+, i64\* %r0$/ {
      changed++; done_mut = 1; next
    }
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
    kernel_rejected_at EmittedTcoAndInline.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

reject leak-tail-carried tailCarried_two
reject double-free-grow tailGrowList_two
reject leak-grow-append tailGrowList_two
reject drop-loop-store tailSumList_three
reject predict-drop-seed-retain predictRow_zero predictRow_one
reject predict-leak-append predictRow_uses_owned_insert predictRow_no_append_copy predictRow_two
reject leak-main-ys main_runs_clean
