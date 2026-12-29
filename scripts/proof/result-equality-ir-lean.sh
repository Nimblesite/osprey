#!/usr/bin/env bash
# [IR-LEAN-RESULT-EQUALITY] [BUILTIN-STRUCTURAL-EQUALS] (#982)
# Prove what `structuralEquals` answers for two `Result`s, on the LLVM IR the compiler emits for the two comparators of
# `result_equality.osp`, for every pair of values:
#   osprey --llvm --memory=arc -> mlir-translate | mlir-opt -> ir_lean -> Lean
# Every theorem is replayed in Osprey's proof kernel across gc, arc and wasm32, and each broken copy of the IR must lose
# its theorem.
#   result-equality-ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
proofs=EmittedResultEquality
module="${proofs}Mod"
out="$root/target/proof/result-equality-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
read_functions result-equality-ir-lean
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$1" "$root/src/osprey/examples/proof/safety/result_equality.osp" --llvm --memory=arc > "$out/emitted.ll"
cd "$tools"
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
spawn_replay_chunks "$out/emitted" "$proofs" result_equality 1 \
  "$proofs.sameText_every=propext" \
  "$proofs.sameNumber_every=propext"
await_all

# reject FAULT THEOREM EDIT: the edit goes to the comparator that the theorem is about, and changes it.
reject() {
  local fault=$1 theorem=$2 edit=$3 dir="$out/mutations/$1" comparator
  case $theorem in
    sameText_every) comparator='osp\.seq\.Result\.int\.\.string\.' ;;
    *) comparator='osp\.seq\.Result\.int\.\.int\.' ;;
  esac
  sed -E "/^define .*@$comparator\(/,/^\}/ $edit" "$out/emitted.ll" > "$dir.ll"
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

# Each fault is one change to the comparator that a compiler bug would make:
#   outcome-ignored      a `Success` and an `Error` are compared as if both were the first one's kind
#   outcomes-differ      only values of different kinds go on to be compared
#   other-kind-equal     a `Success` equals an `Error`
#   value-with-itself    the first value is compared with itself
#   value-below          a smaller value counts as equal
#   text-with-itself     the first message is compared with itself
#   text-before          a message that sorts first counts as equal
#   nothing-is-null      an error without a message hands NULL to the text comparison
#   text-as-box          a message is opened as if it were the box of a number
#   number-ignored       the numbers in two boxes are not compared
#   box-not-number       the boxes are compared by what they hold, not by the number
#   number-as-text       the box of a number is compared as a text
#   itself-differs       a value is unequal to itself
#   boxed-text-differs   two texts in boxes count as equal when they differ
spawn reject outcome-ignored sameText_every 's/(icmp eq i8 (%r[0-9]+)), %r[0-9]+$/\1, \2/'
spawn reject outcomes-differ sameNumber_every 's/icmp eq (i8 %r[0-9]+, %r[0-9]+)$/icmp ne \1/'
spawn reject other-kind-equal sameText_every 's/store i1 0,/store i1 1,/'
spawn reject value-with-itself sameText_every 's/(icmp eq i64 (%r[0-9]+)), %r[0-9]+$/\1, \2/'
spawn reject value-below sameText_every 's/icmp eq i64/icmp sle i64/'
spawn reject text-with-itself sameText_every 's/(@osp_string_compare\(i8\* (%r[0-9]+)), i8\* %r[0-9]+\)/\1, i8* \2)/'
spawn reject text-before sameText_every 's/icmp eq (i32 %r[0-9]+, 0)$/icmp sle \1/'
spawn reject nothing-is-null sameText_every 's/select i1 %r[0-9]+,/select i1 0,/'
spawn reject text-as-box sameText_every 's/icmp eq (i8 %r[0-9]+), 2$/icmp eq \1, 1/'
spawn reject number-ignored sameNumber_every 's/(%r2[0-9] = icmp eq i64 )(%r[0-9]+), %r[0-9]+$/\1\2, \2/'
spawn reject box-not-number sameNumber_every 's/(\{ i8\*, i64 \}\* %r[0-9]+, i32 0), i32 1$/\1, i32 0/'
spawn reject number-as-text sameNumber_every 's/icmp eq (i8 %r[0-9]+), 2$/icmp eq \1, 3/'
spawn reject itself-differs sameText_every 's/^  br i1 %r7, (label %L[0-9]+), (label %L[0-9]+)$/  br i1 %r7, label %itself, \2\nitself:\n  %one = icmp eq i64 %a, %b\n  br i1 %one, \2, \1/'
spawn reject boxed-text-differs sameText_every '{ /^L1:/,/^  br /s/icmp eq (i32 %r[0-9]+, 0)$/icmp ne \1/
}'
await_all
