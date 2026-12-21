#!/usr/bin/env bash
# [VERIFY-KERNEL-ONLY] [VERIFY-EFFECTS-CALLER] [VERIFY-EFFECTS-HANDLER] [IR-LEAN]
# Prove Osprey's emitted `--memory=arc` LLVM IR for the shipped `@osprey/bounded`
# interval arithmetic (`src/osprey/examples/disciplines/bounded/src/bounds.ospml`)
# via `ir_lean`, prove universal algebraic + effect-boundary soundness in
# `BoundedIntervals.lean`, replay every theorem in Osprey's proof kernel across
# gc, arc, and wasm32, and verify both live `bounds.ospml` source mutations and
# Lean model mutations are rejected.
#   bounded-intervals-ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
case "$1" in
  /*) osprey_bin=$1 ;;
  *) osprey_bin="$PWD/$1" ;;
esac
out="$root/target/proof/bounded-intervals-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
program="$root/src/osprey/examples/proof/safety/bounded_intervals"
bounded_src="$root/src/osprey/examples/disciplines/bounded/src"
source "$root/scripts/proof/replay.sh"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$osprey_bin" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$osprey_bin" "$program" --llvm --memory=arc > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset BoundedIntervals lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  "$mlir_bin/mlir-translate" --import-llvm "$ir" 2> /dev/null | "$mlir_bin/mlir-opt" --mlir-print-op-generic > "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedBoundedIntervalsMod __osp_7x626f756e646564_6x426f756e6473_ __osp_13x626f756e6465645f70726f6f66_ > "$dir/EmittedBoundedIntervalsMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedBoundedIntervalsMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedBoundedIntervalsMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedBoundedIntervalsMod.olean" "$dir/EmittedBoundedIntervalsMod.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedBoundedIntervals.olean" EmittedBoundedIntervals.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 8 of ' "$out/emitted/EmittedBoundedIntervalsMod.lean"
prove_module "$out/emitted"

spawn_replay_chunks "$out/emitted" EmittedBoundedIntervals emitted_none 6 \
  "EmittedBoundedIntervals.covers_emitted_inside=none" \
  "EmittedBoundedIntervals.covers_emitted_below_lo=none" \
  "EmittedBoundedIntervals.covers_emitted_above_hi=none" \
  "EmittedBoundedIntervals.add_emitted_known=none" \
  "EmittedBoundedIntervals.add_emitted_overflow_unknown=none" \
  "EmittedBoundedIntervals.sub_emitted_known=none" \
  "EmittedBoundedIntervals.sub_emitted_overflow_unknown=none" \
  "EmittedBoundedIntervals.mul_emitted_four_corners=none" \
  "EmittedBoundedIntervals.mul_emitted_neg_lo_hi=none" \
  "EmittedBoundedIntervals.literal_emitted_singleton=none" \
  "EmittedBoundedIntervals.list_helpers_emitted=none"
spawn_replay_chunks "$out/emitted" EmittedBoundedIntervals emitted_ledger 3 \
  "EmittedBoundedIntervals.probeCovers_ledger=propext, Quot.sound" \
  "EmittedBoundedIntervals.probeAdd_ledger=propext, Quot.sound" \
  "EmittedBoundedIntervals.probeSub_ledger=propext, Quot.sound" \
  "EmittedBoundedIntervals.probeMul_ledger=propext, Quot.sound" \
  "EmittedBoundedIntervals.literal_ledger=propext, Quot.sound" \
  "EmittedBoundedIntervals.list_helpers_ledger=propext, Quot.sound"
spawn_replay_chunks "$out/emitted" BoundedIntervals algebraic 5 \
  "BoundedIntervals.literal_sound=propext" \
  "BoundedIntervals.covers_refl=propext" \
  "BoundedIntervals.covers_trans=propext" \
  "BoundedIntervals.covers_sound=propext" \
  "BoundedIntervals.add_sound=propext" \
  "BoundedIntervals.subtract_sound=propext" \
  "BoundedIntervals.multiply_sound=propext" \
  "BoundedIntervals.multiply_listFold_eq_multiply=propext" \
  "BoundedIntervals.multiplyListFold_sound=propext" \
  "BoundedIntervals.multiply_overflow_rejects=propext" \
  "BoundedIntervals.effect_handle_sound=propext" \
  "BoundedIntervals.satAdd_sound=propext" \
  "BoundedIntervals.satSub_sound=propext" \
  "BoundedIntervals.satMul_sound=propext" \
  "BoundedIntervals.min_sound=propext" \
  "BoundedIntervals.max_sound=propext" \
  "BoundedIntervals.min_unknown_sound=propext" \
  "BoundedIntervals.max_unknown_sound=propext" \
  "BoundedIntervals.clamp_unknown_sound=propext" \
  "BoundedIntervals.intDiv_sound=propext" \
  "BoundedIntervals.bitAnd_one_sound=propext" \
  "BoundedIntervals.bitAnd_both_sound=propext" \
  "BoundedIntervals.shiftRight_tight_sound=propext" \
  "BoundedIntervals.shiftRight_nonneg_sound=propext" \
  "BoundedIntervals.rem_nonneg_sound=propext" \
  "BoundedIntervals.join_sound=propext" \
  "BoundedIntervals.intersect_sound=propext" \
  "BoundedIntervals.length_sound=none"
await_all

# Live source-mutation checks against the shipped `bounds.ospml`!
reject_source_mutant() {
  local fault=$1 sed_expr=$2 expect_pat=$3 theorem=$4
  local dir="$out/mutations/src_$fault"
  rm -rf "$dir"
  mkdir -p "$dir/proj"
  cp "$program/main.ospml" "$dir/proj/main.ospml"
  cp "$bounded_src/words.ospml" "$dir/proj/words.ospml"
  sed "$sed_expr" "$bounded_src/bounds.ospml" > "$dir/proj/bounds.ospml"
  grep -qF "$expect_pat" "$dir/proj/bounds.ospml"
  cat > "$dir/proj/osprey.toml" <<'TOML'
[project]
name = "bounded-intervals-proof"
source_roots = ["."]
default_namespace = "bounded_proof"
entry = "main.ospml"

[modules]
allow_wildcard_imports = false
TOML
  "$osprey_bin" "$dir/proj" --llvm --memory=arc > "$dir/emitted.ll"
  translate "$dir/emitted.ll" "$dir"
  if prove_module "$dir" > "$dir/proof.log" 2>&1; then
    echo "accepted source mutant $fault" >&2
    return 1
  fi
  kernel_rejected_at EmittedBoundedIntervals.lean "$theorem" "$dir/proof.log" || return 1
  echo "REJECT source mutant $fault at $theorem"
}

spawn reject_source_mutant sub-wrong-endpoints 's/checkedSub (a.lo, b.hi)/checkedSub (a.lo, b.lo)/' 'checkedSub (a.lo, b.lo)' sub_emitted_known
spawn reject_source_mutant add-wrong-endpoints 's/checkedAdd (a.hi, b.hi)/checkedAdd (a.hi, b.lo)/' 'checkedAdd (a.hi, b.lo)' add_emitted_known
spawn reject_source_mutant mul-drop-lo-hi 's/checkedMul (a.lo, b.hi)/checkedMul (a.lo, b.lo)/' 'checkedMul (a.lo, b.lo)' mul_emitted_neg_lo_hi
spawn reject_source_mutant mul-drop-hi-lo 's/checkedMul (a.hi, b.lo)/checkedMul (a.hi, b.hi)/' 'checkedMul (a.hi, b.hi)' mul_emitted_four_corners
spawn reject_source_mutant covers-weak 's/inner.hi <= outer.hi/inner.lo <= outer.hi/' 'inner.lo <= outer.hi' covers_emitted_above_hi

# Lean algebraic & effect-boundary model mutants
reject_lean_mutant() {
  local tag=$1 sed_expr=$2 expect_pat=$3
  local tmp="$out/mutations/BoundedIntervals_$tag.lean"
  sed "$sed_expr" "$tools/BoundedIntervals.lean" > "$tmp"
  grep -qF "$expect_pat" "$tmp"
  if lake env lean "$tmp" > /dev/null 2>&1; then
    echo "accepted lean mutant $tag" >&2
    return 1
  fi
  echo "REJECT lean mutant $tag"
}

spawn reject_lean_mutant sub_swapped 's/checkedSub a.lo b.hi/checkedSub a.lo b.lo/' 'checkedSub a.lo b.lo'
spawn reject_lean_mutant mul_drop_corner 's/min4 c1 c2 c3 c4/min4 c1 c1 c3 c4/' 'min4 c1 c1 c3 c4'
spawn reject_lean_mutant effect_skip_req 's/covers c.req argB = true/covers argB c.req = true/' 'covers argB c.req = true'
spawn reject_lean_mutant satSub_swapped 's/satSub a.lo b.hi/satSub a.lo b.lo/' 'satSub a.lo b.lo'
spawn reject_lean_mutant intDiv_allow_zero 's/decide (1 ≤ b.lo)/decide (0 ≤ b.lo)/' 'decide (0 ≤ b.lo)'
spawn reject_lean_mutant bitAnd_allow_neg 's/decide (0 ≤ k.lo)/decide (-1 ≤ k.lo)/' 'decide (-1 ≤ k.lo)'
spawn reject_lean_mutant shiftRight_wrong_order 's/Int.fdiv a.lo (Int.ofNat (2 \^ b.hi.toNat))/Int.fdiv a.lo (Int.ofNat (2 ^ b.lo.toNat))/' 'Int.fdiv a.lo (Int.ofNat (2 ^ b.lo.toNat))'
spawn reject_lean_mutant join_drop_left 's/min a.lo b.lo/b.lo/' 'b.lo'
spawn reject_lean_mutant intersect_swap 's/max a.lo b.lo/min a.lo b.lo/' 'min a.lo b.lo'
await_all
