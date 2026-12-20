#!/usr/bin/env bash
# [IR-LEAN-LIST-FUSION] [OPT-FOLD-FILTER-FUSION] [OPT-FOLD-MAP-FUSION]
# [OPT-FILTER-LENGTH-FUSION] [OPT-LOOP-RECORD-SPLIT] (#565)
# Prove Osprey's emitted `--memory=arc` LLVM IR for all three list fusions
# (plus chained map+filter and record-split map+fold) in `list_fusion.osp`:
#   osprey --llvm --memory=arc -> mlir-translate | mlir-opt -> ir_lean -> Lean
# Every theorem is replayed in Osprey's proof kernel across gc, arc and wasm32,
# and 7 compiler-bug LLVM IR mutants must each lose their theorems in Lean's kernel.
#   list-fusion-ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/list-fusion-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
program="$root/src/osprey/examples/proof/safety/list_fusion.osp"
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
  "$out/ir_lean" "$dir/emitted.mlir" EmittedListFusionMod sumFiltered sumMapped sumChain countFiltered tallyMapped main > "$dir/EmittedListFusionMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedListFusionMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedListFusionMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedListFusionMod.olean" "$dir/EmittedListFusionMod.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedListFusion.olean" EmittedListFusion.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 8 of 8' "$out/emitted/EmittedListFusionMod.lean"
prove_module "$out/emitted"

spawn_replay_chunks "$out/emitted" EmittedListFusion list_fusion 2 \
  EmittedListFusion.scalar_fusions_zero_alloc_and_builder=none \
  EmittedListFusion.tally_fusion_zero_builder_and_loop_alloc=none \
  EmittedListFusion.sumFiltered_empty=none \
  EmittedListFusion.sumFiltered_cases=none \
  EmittedListFusion.sumMapped_empty=none \
  EmittedListFusion.sumMapped_two=none \
  EmittedListFusion.sumChain_empty=none \
  EmittedListFusion.sumChain_cases=none \
  EmittedListFusion.countFiltered_empty=none \
  EmittedListFusion.countFiltered_cases=none \
  EmittedListFusion.tallyMappedSplit_empty_concrete=none \
  EmittedListFusion.tallyMappedSplit_one_concrete=none \
  EmittedListFusion.tallyMappedSplit_two_concrete=none \
  EmittedListFusion.tallyMapped_two=none \
  EmittedListFusion.main_runs_clean=none \
  "EmittedListFusion.sumFiltered_ledger=propext, Quot.sound" \
  "EmittedListFusion.sumMapped_ledger=propext, Quot.sound" \
  "EmittedListFusion.sumChain_ledger=propext, Quot.sound" \
  "EmittedListFusion.countFiltered_ledger=propext, Quot.sound" \
  "EmittedListFusion.tallyMapped_ledger=propext, Quot.sound" \
  "EmittedListFusion.tallyMappedFold_ledger=propext, Quot.sound" \
  "EmittedListFusion.tallyMappedSplit_ledger=propext, Quot.sound" \
  "EmittedListFusion.main_ledger=propext, Quot.sound"
await_all

mutate() {
  awk -v fault="$1" '
    /^define / {
      fn = ""
      if (/@sumFiltered\(/) fn = "sumFiltered"
      else if (/@sumMapped\(/) fn = "sumMapped"
      else if (/@sumChain\(/) fn = "sumChain"
      else if (/@countFiltered\(/) fn = "countFiltered"
      else if (/@tallyMapped\$fold0\$split\(/) fn = "tallySplit"
      done_mut = 0
    }
    fn == "sumFiltered" && fault == "filter-alloc-in-loop" && /^L1:/ {
      print; print "  %rm1 = call i8* @osp_alloc(i64 16)"; changed++; next
    }
    fn == "sumFiltered" && fault == "filter-flip-pred" && !done_mut && /icmp sgt i64 %r30, %\$p1/ {
      sub(/icmp sgt/, "icmp sle"); changed++; done_mut = 1
    }
    fn == "sumMapped" && fault == "map-alloc-in-loop" && /^L1:/ {
      print; print "  %rm1 = call i8* @osp_alloc(i64 16)"; changed++; next
    }
    fn == "sumMapped" && fault == "map-drop-mul" && !done_mut && /mul i64 %r30, 3/ {
      sub(/mul i64 %r30, 3/, "mul i64 %r30, 1"); changed++; done_mut = 1
    }
    fn == "sumChain" && fault == "chain-drop-scale" && !done_mut && /mul i64 %r30, 2/ {
      sub(/mul i64 %r30, 2/, "mul i64 %r30, 1"); changed++; done_mut = 1
    }
    fn == "countFiltered" && fault == "count-drop-inc" && !done_mut && /add i64 %r33, %r32/ {
      sub(/add i64 %r33, %r32/, "add i64 %r33, 0"); changed++; done_mut = 1
    }
    fn == "tallySplit" && fault == "tally-alloc-in-loop" && /^L7:/ {
      print; print "  %rm1 = call i8* @osp_alloc(i64 24)"; changed++; next
    }
    { print }
    END { exit changed != 1 }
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
    kernel_rejected_at EmittedListFusion.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

spawn reject filter-alloc-in-loop scalar_fusions_zero_alloc_and_builder sumFiltered_cases
spawn reject filter-flip-pred sumFiltered_cases main_runs_clean
spawn reject map-alloc-in-loop scalar_fusions_zero_alloc_and_builder sumMapped_two
spawn reject map-drop-mul sumMapped_two main_runs_clean
spawn reject chain-drop-scale sumChain_cases main_runs_clean
spawn reject count-drop-inc countFiltered_cases main_runs_clean
spawn reject tally-alloc-in-loop tally_fusion_zero_builder_and_loop_alloc tallyMappedSplit_two main_runs_clean
await_all
