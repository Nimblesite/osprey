#!/usr/bin/env bash
# [IR-LEAN-SAFETY] [FAILURE-EXPLICIT] Prove Osprey's emitted checked-arithmetic
# LLVM IR (`safeAdd`, `safeSub`, `safeMul`, `safeSquare`, `tryAdd`, `trySub`, `tryMul`, `tryIntDiv`, `tryIntRem`, `tryMulAdd`, `price`, `quoteCode`) via ir_lean and Osprey's proof kernel:
#   osprey --llvm --memory=arc -> mlir-translate | mlir-opt -> ir_lean -> Lean
# No optimiser runs on the IR. The functions generated from checked_math.lean ([ARITH-CHECKED-MATH]) are translated too.
# Every theorem is replayed across gc, arc and wasm32, and each broken copy of the IR below must
# be rejected by Lean's kernel, at the theorems it names.
#   safety-ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/safety-ir-lean"
out="${OSPREY_SAFETY_PROOF_OUT:-$out}"
tools="$root/src/toolchain/benchmarks/proof/tools"
program="$root/src/osprey/examples/proof/safety/checked_arith.osp"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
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
  import_ir "$ir" "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedSafetyMod safeAdd safeSub safeMul safeSquare tryAdd trySub tryMul tryIntDiv tryIntRem tryFloatRem tryMulAdd price quoteCode osp.any.str.union.ArithKind main osp.CheckedMath. > "$dir/EmittedSafetyMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedSafetyMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedSafetyMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedSafetyMod.olean" "$dir/EmittedSafetyMod.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/$2.olean" "$2.lean"; }
# Both files are checked even when the first fails: a broken copy is refused in each.
prove_all() {
  local status=0
  prove_module "$1" EmittedSafetySeen || return 1
  prove_module "$1" EmittedSafetyChecks || status=1
  prove_module "$1" EmittedArithmeticExact || status=1
  return "$status"
}

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 20 of ' "$out/emitted/EmittedSafetyMod.lean"
prove_all "$out/emitted"

export_and_replay() {
  local name=$1 axioms=$2 module=${3:-EmittedSafetyChecks}
  LEAN_PATH="$out/emitted:$lean_path" "$exporter" "$module" -- "$module.$name" > "$out/emitted/$name.ndjson"
  replay "$name.ndjson" "$module.$name" "$axioms" "$out/emitted"
}

for name in safeAdd_in_range safeAdd_overflow_pos safeAdd_overflow_neg \
            safeSub_in_range safeSub_overflow \
            safeMul_in_range safeMul_overflow \
            safeSquare_in_range safeSquare_overflow \
            tryIntDiv_in_range tryIntDiv_div_zero tryIntDiv_min_neg1_overflow \
            tryIntRem_in_range tryIntRem_rem_zero tryIntRem_min_neg1_zero \
            tryFloatRem_in_range tryFloatRem_pos_zero tryFloatRem_neg_zero \
            tryMulAdd_in_range tryMulAdd_first_fault_wins tryMulAdd_add_overflow tryMulAdd_add_underflow \
            price_priced price_overflowed_keeps_operands price_out_of_stock \
            quoteCode_priced quoteCode_overflowed quoteCode_out_of_stock main_quotes_three \
            arithKind_name_overflow arithKind_name_div_zero arithKind_name_rem_zero; do
  spawn export_and_replay "$name" "none"
done
# Every pair of `int` values, not chosen ones.
for name in addSigned_every subSigned_every mulSigned_every divSigned_every remSigned_every \
            tryAdd_every trySub_every tryMul_every tryIntDiv_every tryIntRem_every; do
  spawn export_and_replay "$name" "propext, Quot.sound" EmittedArithmeticExact
done
await_all

reject() {
  local fault=$1 edit=$2 dir="$out/mutations/$1"
  shift 2
  sed -E "$edit" "$out/emitted.ll" > "$dir.ll"
  if cmp -s "$out/emitted.ll" "$dir.ll"; then
    echo "the $fault mutation changed nothing" >&2
    return 1
  fi
  translate "$dir.ll" "$dir"
  if prove_all "$dir" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  local theorem source
  for theorem in "$@"; do
    source=$(grep -l "^theorem $theorem " EmittedSafetyChecks.lean EmittedArithmeticExact.lean)
    kernel_rejected_at "$source" "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

# 1. Invert overflow branch (treats overflow as Success and valid sums as Error).
reject invert-overflow 's/br i1 %r1, label %L0, label %L1/br i1 %r1, label %L1, label %L0/' safeAdd_in_range safeAdd_overflow_pos
# 2. Wrong sub intrinsic (uses sadd instead of ssub).
reject wrong-sub 's/call \{ i64, i1 \} @llvm\.ssub\.with\.overflow\.i64/call { i64, i1 } @llvm.sadd.with.overflow.i64/' safeSub_in_range subSigned_every
# 3. Wrong mul intrinsic (uses sadd instead of smul).
reject wrong-mul 's/call \{ i64, i1 \} @llvm\.smul\.with\.overflow\.i64/call { i64, i1 } @llvm.sadd.with.overflow.i64/' safeMul_in_range safeMul_overflow safeSquare_in_range safeSquare_overflow mulSigned_every tryMulAdd_in_range tryMulAdd_first_fault_wins price_priced quoteCode_priced main_quotes_three
# 4. Collapsed error case (the out-of-stock case is stored with the overflow tag).
reject collapsed-error 's/store i64 2, (i64\* %r[0-9]+)$/store i64 1, \1/' price_out_of_stock quoteCode_out_of_stock
# 5. Wrong Result discriminant (tags overflow as string Error=1 instead of typed ArithFault=2).
reject wrong-fault-disc 's/select i1 (%r[0-9]+), i8 2, i8 0/select i1 \1, i8 1, i8 0/' safeAdd_overflow_pos safeSub_overflow safeMul_overflow
# 6. Wrong ArithFault record tag (stores tag 9 instead of 0 on ArithFault).
reject wrong-fault-tag 's/store i64 0, (i64\* %r6)$/store i64 9, \1/' safeAdd_overflow_pos safeSub_overflow safeMul_overflow
# A broken copy keeps every global the checks name: without one they would not compile, and that shows nothing.
# 7. Wrong ArithKind singleton global (replaces @Overflow.sgl with @osp.any.desc.union.ArithKind).
reject wrong-fault-kind '/^define .* @(safeAdd|safeSub|safeMul|tryIntDiv)\(/,/^\}/ s/bitcast \(i64\* getelementptr inbounds \(\{ i64, i32, i32, i64 \}, \{ i64, i32, i32, i64 \}\* @Overflow\.sgl, i64 0, i32 3\) to i8\*\)/bitcast ({ i64, i8* }* @osp.any.desc.union.ArithKind to i8*)/' safeAdd_overflow_pos safeSub_overflow safeMul_overflow tryIntDiv_min_neg1_overflow
# 8. The kinds of a zero divisor are swapped: `intDiv` says RemainderByZero (the historical kind bug), `%` DivideByZero.
reject swapped-zero-kinds 's/@DivideByZero\.sgl, i64 0, i32 3/@SWAP.sgl, i64 0, i32 3/g; s/@RemainderByZero\.sgl, i64 0, i32 3/@DivideByZero.sgl, i64 0, i32 3/g; s/@SWAP\.sgl/@RemainderByZero.sgl/g' tryIntDiv_div_zero tryIntRem_rem_zero tryFloatRem_pos_zero tryFloatRem_neg_zero tryIntRem_every

# The rest are faults that a chosen pair can miss and the theorems about every pair cannot.
# 9. `+`, `-` and `*` never look whether the number fits.
reject unchecked 's/br i1 %r1, label %L0, label %L1, !prof !0/br i1 false, label %L0, label %L1, !prof !0/' tryAdd_every trySub_every tryMul_every
# 10. The one quotient that does not fit is looked for one number too high.
reject other-minimum 's/(icmp eq i64 %a, )-9223372036854775808$/\1-9223372036854775807/' tryIntDiv_min_neg1_overflow divSigned_every
# 11. `intDiv` answers the remainder, and `%` the quotient.
reject swapped-division 's/= sdiv i64 /= SWAP i64 /; s/= srem i64 /= sdiv i64 /; s/= SWAP i64 /= srem i64 /' divSigned_every remSigned_every
# 12. `intDiv` calls it an overflow when either half of its special case holds, where only both together are one.
reject either-is-enough 's/= and i1 (%r\.1, %r\.2)$/= or i1 \1/' divSigned_every
# 13. `%` divides by -1 as by any other number, which stops the program for the lowest `int`.
reject divides-by-minus-one '/^define .* @osp\.CheckedMath\.remSigned\.i64\(/,/^\}/ s/(icmp eq i64 %b, )-1$/\1-2/' tryIntRem_min_neg1_zero remSigned_every
