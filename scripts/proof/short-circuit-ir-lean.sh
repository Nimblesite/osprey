#!/usr/bin/env bash
# [IR-LEAN-SHORT-CIRCUIT] [OPT-TAIL-SHORT-CIRCUIT] (#565)
# Prove Osprey's emitted `--memory=arc` LLVM IR for tail self-calls behind
# `||`/`&&` and short-circuit record equality in `short_circuit.osp`:
#   osprey --llvm --memory=arc -> mlir-translate | mlir-opt -> ir_lean -> Lean
# Every theorem is replayed in Osprey's proof kernel across gc, arc and wasm32,
# and 6 compiler-bug LLVM IR mutants must each lose their theorems in Lean's kernel.
#   short-circuit-ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/short-circuit-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
program="$root/src/osprey/examples/proof/safety/short_circuit.osp"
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
  "$out/ir_lean" "$dir/emitted.mlir" EmittedShortCircuitMod allAbove anyAbove osp.seq.Triple sameTriple main > "$dir/EmittedShortCircuitMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedShortCircuitMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedShortCircuitMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedShortCircuitMod.olean" "$dir/EmittedShortCircuitMod.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedShortCircuit.olean" EmittedShortCircuit.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 5 of 5' "$out/emitted/EmittedShortCircuitMod.lean"
prove_module "$out/emitted"

spawn_replay_chunks "$out/emitted" EmittedShortCircuit short_circuit 2 \
  EmittedShortCircuit.tails_are_pure_loops=none \
  EmittedShortCircuit.eq_zero_alloc_and_short_circuits=none \
  EmittedShortCircuit.allAbove_empty=none \
  EmittedShortCircuit.allAbove_cases=none \
  EmittedShortCircuit.anyAbove_empty=none \
  EmittedShortCircuit.anyAbove_cases=none \
  EmittedShortCircuit.sameTriple_short_circuits_field0=none \
  EmittedShortCircuit.sameTriple_short_circuits_field1=none \
  EmittedShortCircuit.sameTriple_field2_cases=none \
  EmittedShortCircuit.sameTriple_diff_a_forall=none \
  EmittedShortCircuit.sameTriple_diff_b_forall=none \
  EmittedShortCircuit.main_runs_clean=none \
  "EmittedShortCircuit.allAbove_ledger=propext, Quot.sound" \
  "EmittedShortCircuit.anyAbove_ledger=propext, Quot.sound" \
  "EmittedShortCircuit.eqTriple_ledger=propext, Quot.sound" \
  "EmittedShortCircuit.sameTriple_ledger=propext, Quot.sound" \
  "EmittedShortCircuit.main_ledger=propext, Quot.sound"
await_all

mutate() {
  awk -v fault="$1" '
    /^define / {
      fn = ""
      if (/@allAbove\(/) fn = "allAbove"
      else if (/@anyAbove\(/) fn = "anyAbove"
      else if (/@osp\.seq\.Triple\(/) fn = "eqTriple"
      done_mut = 0
    }
    fn == "allAbove" && fault == "allAbove-alloc-in-loop" && /^L5:/ {
      print; print "  %rm1 = call i8* @osp_alloc(i64 16)"; changed++; next
    }
    fn == "allAbove" && fault == "allAbove-flip-pred" && !done_mut && /icmp sgt i64 %r[0-9]+, %\$p3/ {
      sub(/icmp sgt/, "icmp sle"); changed++; done_mut = 1
    }
    fn == "anyAbove" && fault == "anyAbove-flip-pred" && !done_mut && /icmp sgt i64 %r[0-9]+, %\$p3/ {
      sub(/icmp sgt/, "icmp sle"); changed++; done_mut = 1
    }
    fn == "eqTriple" && fault == "eq-no-short-circuit-f0" && !done_mut && /br i1 %r7, label %L0, label %L1/ {
      sub(/br i1 %r7, label %L0, label %L1/, "br label %L0"); changed++; done_mut = 1
    }
    fn == "eqTriple" && fault == "eq-no-short-circuit-f1" && !done_mut && /br i1 %r12, label %L2, label %L3/ {
      sub(/br i1 %r12, label %L2, label %L3/, "br label %L2"); changed++; done_mut = 1
    }
    fn == "eqTriple" && fault == "eq-skip-field2" && !done_mut && /br i1 %r17, label %L4, label %L5/ {
      sub(/br i1 %r17, label %L4, label %L5/, "br label %L4"); changed++; done_mut = 1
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
    kernel_rejected_at EmittedShortCircuit.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

spawn reject allAbove-alloc-in-loop tails_are_pure_loops allAbove_cases
spawn reject allAbove-flip-pred allAbove_cases main_runs_clean
spawn reject anyAbove-flip-pred anyAbove_cases main_runs_clean
spawn reject eq-no-short-circuit-f0 eq_zero_alloc_and_short_circuits sameTriple_short_circuits_field0
spawn reject eq-no-short-circuit-f1 eq_zero_alloc_and_short_circuits sameTriple_short_circuits_field1
spawn reject eq-skip-field2 eq_zero_alloc_and_short_circuits sameTriple_field2_cases
await_all
