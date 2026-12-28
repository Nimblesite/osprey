#!/usr/bin/env bash
# [IR-LEAN-OPERATORS] Prove the LLVM IR of each comparison of `int` and each operator of `bool` in `operators.osp`, for every
# pair of values, native and for wasm32:
#   osprey --llvm --memory=arc [--target=wasm32] -> mlir-translate | mlir-opt -> ir_lean -> Lean
# Every theorem is replayed in Osprey's proof kernel across gc, arc and wasm32, and each broken copy of the IR must lose the
# theorems it names in Lean's kernel.
# `flags` is `flag_constants.osp`: the operators of `bool` with an operand that the compiler can see. `pairs` is
# `flag_pairs.osp`: with two.
#   operators-ir-lean.sh <osprey> native|wasm32|flags|flags-wasm32|pairs|pairs-wasm32
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
case $2 in
  native) proofs=EmittedOperators count=11 program=operators target=native ;;
  wasm32) proofs=EmittedOperatorsWasm count=11 program=operators target=wasm32 ;;
  flags) proofs=EmittedFlagConstants count=18 program=flag_constants target=native ;;
  flags-wasm32) proofs=EmittedFlagConstantsWasm count=18 program=flag_constants target=wasm32 ;;
  pairs) proofs=EmittedFlagPairs count=16 program=flag_pairs target=native ;;
  pairs-wasm32) proofs=EmittedFlagPairsWasm count=16 program=flag_pairs target=wasm32 ;;
  *) echo "operators-ir-lean: say native, wasm32, flags, flags-wasm32, pairs or pairs-wasm32" >&2; exit 2 ;;
esac
module="${proofs}Mod"
out="$root/target/proof/operators-$2-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$1" "$root/src/osprey/examples/proof/safety/$program.osp" --llvm --memory=arc "--target=$target" > "$out/emitted.ll"
cd "$tools"
# Each theorem is `<operator>_every`, and names the functions that it is about.
read -ra theorems <<< "$(sed -nE 's/^theorem ([A-Za-z]+_every).*/\1/p' "$proofs.lean" | paste -sd' ' -)"
read -ra functions <<< "$(grep -o '«[A-Za-z]*(' "$proofs.lean" | tr -d '«(' | awk '!seen[$0]++' | paste -sd' ' -)"
[ "${#functions[@]}" -eq "$count" ]
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  import_ir "$ir" "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" "$module" "${functions[@]}" > "$dir/$module.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/$module.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/$module.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/$module.olean" "$dir/$module.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/$proofs.olean" "$proofs.lean"; }

translate "$out/emitted.ll" "$out/emitted"
prove_module "$out/emitted"
# The comparisons of numbers rest on what `<` and `=` of integers mean in Lean, the others on running the code.
specs=()
for theorem in "${theorems[@]}"; do
  case $program/$theorem in
    flag_* | */*Bool_every | */both_every | */either_every | */opposite_every) specs+=("$proofs.$theorem=none") ;;
    *) specs+=("$proofs.$theorem=propext") ;;
  esac
done
spawn_replay_chunks "$out/emitted" "$proofs" operators 6 "${specs[@]}"
await_all

# reject FAULT FUNCTION EDIT THEOREM: the edit goes to that function alone.
reject() {
  local fault=$1 function=$2 edit=$3 theorem=$4 dir="$out/mutations/$1"
  sed -E "/^define .*@$function\(/,/^\}/ $edit" "$out/emitted.ll" > "$dir.ll"
  if cmp -s "$out/emitted.ll" "$dir.ll"; then
    echo "the $fault mutation changed nothing" >&2
    return 1
  fi
  translate "$dir.ll" "$dir"
  if prove_module "$dir" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  rejected_at "$proofs.lean" "$theorem" "$dir/proof.log" || return 1
  echo "REJECT $fault at $theorem"
}

if [ "$program" = flag_constants ]; then
  spawn reject same-as-other sameAsTrue 's/icmp eq/icmp ne/' equal_every
  spawn reject other-constant falseSameAs 's/zext i1 0/zext i1 1/' equal_every
  spawn reject other-is-same trueOtherThan 's/icmp ne/icmp eq/' unequal_every
  spawn reject and-takes-another andTrue 's/, 1$/, 0/' and_every
  spawn reject and-false-is-true andFalse 's/phi i1 \[ 0,/phi i1 [ 1,/' and_every
  spawn reject and-skips-the-right trueAnd 's/br i1 1,/br i1 0,/' and_every
  spawn reject or-true-is-false orTrue 's/phi i1 \[ 1,/phi i1 [ 0,/' or_every
  spawn reject or-skips-the-right falseOr 's/br i1 0,/br i1 1,/' or_every
  spawn reject not-does-nothing notTrue 's/, true$/, false/' not_every
  await_all
  exit
fi
if [ "$program" = flag_pairs ]; then
  spawn reject same-as-other trueSameAsTrue 's/icmp eq/icmp ne/' equal_every
  spawn reject another-left trueSameAsFalse 's/zext i1 1/zext i1 0/' equal_every
  spawn reject another-right falseSameAsFalse 's/%r2 = zext i1 0/%r2 = zext i1 1/' equal_every
  spawn reject same-other-way falseSameAsTrue 's/icmp eq/icmp ne/' equal_every
  spawn reject true-is-other trueOtherThanTrue 's/icmp ne/icmp eq/' unequal_every
  spawn reject other-way-is-same falseOtherThanTrue 's/icmp ne/icmp eq/' unequal_every
  spawn reject other-is-same trueOtherThanFalse 's/icmp ne/icmp eq/' unequal_every
  spawn reject always-other falseOtherThanFalse 's/icmp ne/icmp eq/' unequal_every
  spawn reject and-is-or trueAndFalse 's/and i1/or i1/' and_every
  spawn reject and-false-is-true falseAndTrue 's/phi i1 \[ 0,/phi i1 [ 1,/' and_every
  spawn reject and-of-none falseAndFalse 's/phi i1 \[ 0,/phi i1 [ 1,/' and_every
  spawn reject or-of-both trueOrTrue 's/phi i1 \[ 1,/phi i1 [ 0,/' or_every
  spawn reject and-takes-another trueAndTrue 's/and i1 1, 1/and i1 1, 0/' and_every
  spawn reject or-true-is-false trueOrFalse 's/phi i1 \[ 1,/phi i1 [ 0,/' or_every
  spawn reject or-is-and falseOrTrue 's/ or i1/ and i1/' or_every
  spawn reject or-skips-the-right falseOrFalse 's/br i1 0,/br i1 1,/' or_every
  await_all
  exit
fi
spawn reject unsigned-less less 's/icmp slt/icmp ult/' less_every
spawn reject strict-at-most atMost 's/icmp sle/icmp slt/' atMost_every
spawn reject swapped-more more 's/icmp sgt/icmp slt/' more_every
spawn reject strict-at-least atLeast 's/icmp sge/icmp sgt/' atLeast_every
spawn reject same-is-other sameInt 's/icmp eq/icmp ne/' sameInt_every
spawn reject other-is-same otherInt 's/icmp ne/icmp eq/' otherInt_every
spawn reject same-bool sameBool 's/icmp eq/icmp ne/' sameBool_every
spawn reject other-bool otherBool 's/icmp ne/icmp eq/' otherBool_every
spawn reject and-is-or both 's/phi i1 \[ 0,/phi i1 [ 1,/' both_every
spawn reject or-is-and either 's/phi i1 \[ 1,/phi i1 [ 0,/' either_every
spawn reject not-does-nothing opposite 's/, true$/, false/' opposite_every
await_all
