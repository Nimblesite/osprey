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
  "$out/ir_lean" "$dir/emitted.mlir" EmittedTcoInlineMod checkPos tailSumList tailGrowList tailCarried earlier predictRow aliasFold codedGuard atHelper scanViaHelper main > "$dir/EmittedTcoInlineMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedTcoInlineMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedTcoInlineMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedTcoInlineMod.olean" "$dir/EmittedTcoInlineMod.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedTcoAndInline.olean" EmittedTcoAndInline.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 11 of ' "$out/emitted/EmittedTcoInlineMod.lean"
prove_module "$out/emitted"

# Lean's kernel checks heavy loop reductions (tailGrowList_two, aliasFold_two,
# codedGuard_two, predictRow_zero, predictRow_one, predictRow_two_shared,
# scanViaHelper_two, main_runs_clean) on every row (prove_module above);
# predictRow's combined read+write cursor allocas + range alloc/release pushed
# unmemoized check-batch.gc past 5m on predictRow_zero. Osprey's kernel replays
# all 34 structural, single-step, and universal ledger theorems across gc, arc,
# and wasm32.
# Start the two costly list-growth cases first, one certificate per batch, so
# their GC, ARC and Wasm replays run independently of the shorter cases.
spawn_replay_chunks "$out/emitted" EmittedTcoAndInline growth 1 \
  EmittedTcoAndInline.tailGrowList_one=none \
  EmittedTcoAndInline.tailGrowList_zero=none
spawn_replay_chunks "$out/emitted" EmittedTcoAndInline structural 3 \
  EmittedTcoAndInline.tailSumList_no_self_call=none \
  EmittedTcoAndInline.tailGrowList_no_self_call=none \
  EmittedTcoAndInline.tailCarried_no_self_call=none \
  EmittedTcoAndInline.tailCarried_no_indirect_call=none \
  EmittedTcoAndInline.predictRow_uses_owned_insert=none \
  EmittedTcoAndInline.predictRow_no_append_copy=none \
  EmittedTcoAndInline.predictRow_no_indirect_call=none \
  EmittedTcoAndInline.predictRow_uses_cursor=none \
  EmittedTcoAndInline.predictRow_no_try_get=none \
  EmittedTcoAndInline.predictRow_invalidates_cursor=none \
  EmittedTcoAndInline.aliasFold_no_owned_insert=none \
  EmittedTcoAndInline.codedGuard_no_self_call=none \
  EmittedTcoAndInline.codedGuard_uses_owned_insert=none \
  EmittedTcoAndInline.codedGuard_no_append_copy=none \
  EmittedTcoAndInline.scanViaHelper_uses_cursor=none \
  EmittedTcoAndInline.scanViaHelper_no_try_get=none \
  EmittedTcoAndInline.main_no_indirect_call=none \
  EmittedTcoAndInline.checkPos_positive=none \
  EmittedTcoAndInline.checkPos_negative=none \
  EmittedTcoAndInline.tailSumList_empty=none \
  EmittedTcoAndInline.tailSumList_three=none
spawn_replay_chunks "$out/emitted" EmittedTcoAndInline ledger 3 \
  "EmittedTcoAndInline.checkPos_ledger=propext, Quot.sound" \
  "EmittedTcoAndInline.tailSumList_ledger=propext, Quot.sound" \
  "EmittedTcoAndInline.tailGrowList_ledger=propext, Quot.sound" \
  "EmittedTcoAndInline.tailCarried_ledger=propext, Quot.sound" \
  "EmittedTcoAndInline.earlier_ledger=propext, Quot.sound" \
  "EmittedTcoAndInline.predictRow_ledger=propext, Quot.sound" \
  "EmittedTcoAndInline.aliasFold_ledger=propext, Quot.sound" \
  "EmittedTcoAndInline.codedGuard_ledger=propext, Quot.sound" \
  "EmittedTcoAndInline.atHelper_ledger=propext, Quot.sound" \
  "EmittedTcoAndInline.scanViaHelper_ledger=propext, Quot.sound" \
  "EmittedTcoAndInline.main_ledger=propext, Quot.sound"
await_all

mutate() {
  awk -v fault="$1" '
    /^define / {
      in_sum = /@tailSumList\(/
      in_grow = /@tailGrowList\(/
      in_car = /@tailCarried\(/
      in_pred = /@predictRow\(/
      in_alias = /@aliasFold\(/
      in_coded = /@codedGuard\(/
      in_scan = /@scanViaHelper\(/
      in_main = /@main\(/
      in_l5 = 0
      done_mut = 0
      flat_slot = ""
    }
    in_grow && /^L5:/ { in_l5 = 1 }
    in_main && !done_mut && fault == "leak-main-ys" && /call void @osp_release\(i8\* %r46\)/ {
      changed++; done_mut = 1; next
    }
    in_car && !done_mut && fault == "leak-tail-carried" && /call void @osp_release\(/ {
      changed++; done_mut = 1; next
    }
    in_grow && in_l5 && !done_mut && fault == "double-free-grow" && /store i8\* null, i8\*\* %arc\.s1/ {
      changed++; done_mut = 1; next
    }
    in_grow && /= getelementptr i64, i64\* %r[0-9]+, i64 %r[0-9]+$/ { flat_slot = $1 }
    in_grow && !done_mut && fault == "drop-inline-flat-store" && flat_slot != "" && $0 ~ ("^  store i64 %r[0-9]+, i64\\* " flat_slot "$") {
      changed++; done_mut = 1; next
    }
    fault == "leak-grow-append" && /^declare i8\* @osprey_list_append_take_owned_cursor\(/ {
      print; print "declare i8* @osprey_list_append_of(i8*, i64, i32)"; next
    }
    in_grow && !done_mut && fault == "leak-grow-append" && /@osprey_list_append_take_owned_cursor\(/ {
      changed += sub(/_take_owned_cursor\(/, "_of(") && sub(/, i8\*\* %r[0-9]+, i8\* %r[0-9]+\)/, ", i32 0)"); done_mut = 1
    }
    in_pred && !done_mut && fault == "predict-drop-range-release" && /call void @osp_release\(/ {
      changed++; done_mut = 1; next
    }
    in_pred && !done_mut && fault == "predict-drop-cursor-invalidation" && /select i1 %r[0-9]+, i64 (%r[0-9]+), i64 0/ {
      changed += sub(/, i64 0$/, ", i64 1"); done_mut = 1
    }
    fault == "predict-leak-append" && /^declare i8\* @osprey_list_append_take_owned_cursor\(/ {
      print; print "declare i8* @osprey_list_append_of(i8*, i64, i32)"; next
    }
    in_pred && !done_mut && fault == "predict-leak-append" && /@osprey_list_append_take_owned_cursor\(/ {
      changed += sub(/_take_owned_cursor\(/, "_of(") && sub(/, i8\*\* %r[0-9]+, i8\* %r[0-9]+\)/, ", i32 0)"); done_mut = 1
    }
    in_alias && !done_mut && fault == "alias-fold-drop-snap-retain" && /call void @osp_retain\(/ {
      changed++; done_mut = 1; next
    }
    fault == "coded-guard-leak-append" && /^declare i8\* @osprey_list_append_take_owned_cursor\(/ {
      print; print "declare i8* @osprey_list_append_of(i8*, i64, i32)"; next
    }
    in_coded && !done_mut && fault == "coded-guard-leak-append" && /@osprey_list_append_take_owned_cursor\(/ {
      changed += sub(/_take_owned_cursor\(/, "_of(") && sub(/, i8\*\* %r[0-9]+, i8\* %r[0-9]+\)/, ", i32 0)"); done_mut = 1
    }
    in_scan && !done_mut && fault == "scan-helper-drops-cursor" && /@osprey_list_read_chunk\(/ {
      changed += sub(/_read_chunk\(/, "_try_get(") && sub(/, i8\* %r[0-9]+\)/, ")"); done_mut = 1
    }
    in_sum && !done_mut && fault == "drop-loop-store" && /store i64 %r[0-9]+, i64\* %r0$/ {
      changed++; done_mut = 1; next
    }
    {print}
    END {exit changed != 1}
  ' "$2" > "$3"
}

check_rejected() {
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

reject() { spawn check_rejected "$@"; }

reject leak-tail-carried tailCarried_two
reject double-free-grow tailGrowList_two
reject drop-inline-flat-store tailGrowList_two
reject leak-grow-append tailGrowList_two
reject drop-loop-store tailSumList_three
reject predict-drop-range-release predictRow_zero predictRow_one
reject predict-drop-cursor-invalidation predictRow_invalidates_cursor
reject predict-leak-append predictRow_uses_owned_insert predictRow_no_append_copy predictRow_two_shared
reject alias-fold-drop-snap-retain aliasFold_two
reject coded-guard-leak-append codedGuard_uses_owned_insert codedGuard_no_append_copy codedGuard_two
reject scan-helper-drops-cursor scanViaHelper_uses_cursor scanViaHelper_no_try_get
reject leak-main-ys main_runs_clean
await_all
