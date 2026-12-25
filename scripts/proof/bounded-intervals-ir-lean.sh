#!/usr/bin/env bash
# [VERIFY-KERNEL-ONLY] [IR-LEAN]
# Prove what the emitted `--memory=arc` LLVM IR of the shipped `@osprey/bounded`
# interval arithmetic (`src/osprey/packages/bounded/src/bounds.ospml`) answers
# for the inputs written in `EmittedBoundedIntervals.lean`: `ir_lean` translates
# it, and every theorem replays in Osprey's proof kernel across gc, arc and
# wasm32. Five planted faults of the package must be rejected. No theorem covers
# every input, or the narrowing rules (scripts/proof/proof-guard/missing.txt).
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
await_all

# Planted faults in a copy of the shipped `bounds.ospml`.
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
await_all
