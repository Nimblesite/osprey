#!/usr/bin/env bash
# [VERIFY-KERNEL-ONLY] [IR-LEAN]
# Prove what the emitted `--memory=arc` LLVM IR of the shipped `@osprey/bounded`
# interval arithmetic (`bounds.ospml`, and `interval_math.lean` that it hands the
# numbers to) answers for the inputs written in `EmittedBoundedIntervals.lean`:
# `ir_lean` translates it, and every theorem replays in Osprey's proof kernel
# across gc, arc and wasm32. Five planted faults of the package must be rejected.
# These theorems follow chosen inputs through the compiler. The rules themselves
# are proved for every `int`, in the Lean they are generated from:
# `make _test_interval_proofs`.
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
bounded_src="$root/src/osprey/packages/bounded/src"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$osprey_bin" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$osprey_bin" "$program" --llvm --memory=arc > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  import_ir "$ir" "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedBoundedIntervalsMod osp.CheckedMath. __osp_7x626f756e646564_6x426f756e6473_ __osp_7x626f756e646564_12x496e74657276616c4d617468_ __osp_13x626f756e6465645f70726f6f66_ > "$dir/EmittedBoundedIntervalsMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedBoundedIntervalsMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedBoundedIntervalsMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedBoundedIntervalsMod.olean" "$dir/EmittedBoundedIntervalsMod.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedBoundedIntervals.olean" EmittedBoundedIntervals.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 35 of ' "$out/emitted/EmittedBoundedIntervalsMod.lean"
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
  "EmittedBoundedIntervals.lean_int_64div_emitted=none" \
  "EmittedBoundedIntervals.sum_fits_emitted=none" \
  "EmittedBoundedIntervals.difference_fits_emitted=none" \
  "EmittedBoundedIntervals.product_fits_emitted=none" \
  "EmittedBoundedIntervals.capped_sum_emitted=none" \
  "EmittedBoundedIntervals.capped_difference_emitted=none" \
  "EmittedBoundedIntervals.capped_product_emitted=none" \
  "EmittedBoundedIntervals.least_emitted=none" \
  "EmittedBoundedIntervals.greatest_emitted=none" \
  "EmittedBoundedIntervals.covers_emitted=none" \
  "EmittedBoundedIntervals.sum_known_emitted=none" \
  "EmittedBoundedIntervals.difference_known_emitted=none" \
  "EmittedBoundedIntervals.product_known_emitted=none" \
  "EmittedBoundedIntervals.product_low_emitted=none" \
  "EmittedBoundedIntervals.product_high_emitted=none" \
  "EmittedBoundedIntervals.quotient_known_emitted=none" \
  "EmittedBoundedIntervals.quotient_low_emitted=none" \
  "EmittedBoundedIntervals.quotient_high_emitted=none" \
  "EmittedBoundedIntervals.remainder_known_emitted=none" \
  "EmittedBoundedIntervals.remainder_reach_emitted=none" \
  "EmittedBoundedIntervals.remainder_low_emitted=none" \
  "EmittedBoundedIntervals.remainder_high_emitted=none" \
  "EmittedBoundedIntervals.mask_known_emitted=none" \
  "EmittedBoundedIntervals.mask_high_emitted=none" \
  "EmittedBoundedIntervals.negated_emitted=none" \
  "EmittedBoundedIntervals.flipped_emitted=none" \
  "EmittedBoundedIntervals.narrowed_low_emitted=none" \
  "EmittedBoundedIntervals.narrowed_high_emitted=none"
await_all

# Planted faults in a copy of the shipped `bounds.ospml` or `interval_math.lean`.
reject_source_mutant() {
  local fault=$1 file=$2 sed_expr=$3 expect_pat=$4 theorem=$5
  local dir="$out/mutations/src_$fault"
  rm -rf "$dir"
  mkdir -p "$dir/proj"
  cp "$program/main.ospml" "$dir/proj/main.ospml"
  cp "$bounded_src/words.ospml" "$bounded_src/bounds.ospml" "$bounded_src/interval_math.lean" "$dir/proj/"
  sed "$sed_expr" "$bounded_src/$file" > "$dir/proj/$file"
  grep -qF "$expect_pat" "$dir/proj/$file"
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

spawn reject_source_mutant sub-wrong-endpoints bounds.ospml 's/cappedDifference (a.lo, b.hi)/cappedDifference (a.lo, b.lo)/' 'cappedDifference (a.lo, b.lo)' sub_emitted_known
spawn reject_source_mutant add-wrong-endpoints bounds.ospml 's/cappedSum (a.hi, b.hi)/cappedSum (a.hi, b.lo)/' 'cappedSum (a.hi, b.lo)' add_emitted_known
spawn reject_source_mutant mul-drop-lo-hi interval_math.lean '/^def productLow/,/^$/ s/(cappedProduct aLo bHi)/(cappedProduct aLo bLo)/' 'least (cappedProduct aLo bLo) (cappedProduct aLo bLo)' mul_emitted_neg_lo_hi
spawn reject_source_mutant mul-drop-hi-lo interval_math.lean '/^def productLow/,/^$/ s/(cappedProduct aHi bLo)/(cappedProduct aHi bHi)/' '(cappedProduct aHi bHi) (cappedProduct aHi bHi)' mul_emitted_four_corners
spawn reject_source_mutant covers-weak interval_math.lean 's/bHi <= aHi/bLo <= aHi/' 'bLo <= aHi' covers_emitted_above_hi
await_all
