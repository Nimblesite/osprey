#!/usr/bin/env bash
# What the compiler emits for values whose type is only known when the program runs: osprey --llvm --memory=arc ->
# mlir-translate | mlir-opt -> ir_lean -> Lean. Every theorem is replayed in Osprey's proof kernel across gc, arc and wasm32,
# and each broken copy of the IR must lose its theorems.
#   any-inside-ir-lean.sh <osprey> any-inside       [IR-LEAN-ANY-INSIDE] [TYPE-ANY-INSIDE] (#935)
#     A record and a union whose type parameter is `any`: every field of the parameter's type is stored as a box, and a
#     reader finds the int that went in. The same for a `Result` whose success or failure is left open.
#   any-inside-ir-lean.sh <osprey> result-equality  [IR-LEAN-RESULT-EQUALITY] [BUILTIN-STRUCTURAL-EQUALS] (#982)
#     What `structuralEquals` answers for two `Result`s, in the two comparators of `result_equality.osp`, for every pair
#     of values.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
case "$2" in
  any-inside) proofs=EmittedAnyInside program=any_inside refused=kernel_rejected_at ;;
  result-equality) proofs=EmittedResultEquality program=result_equality refused=rejected_at ;;
  *) echo "unknown gate: $2" >&2; exit 2 ;;
esac
module="${proofs}Mod"
out="$root/target/proof/$2-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
read_functions "$2-ir-lean"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$1" "$root/src/osprey/examples/proof/safety/$program.osp" --llvm --memory=arc > "$out/emitted.ll"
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

# reject FAULT THEOREM...: the broken copy that `mutate` makes loses each theorem in Lean's kernel.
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
    "$refused" "$proofs.lean" "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

any_inside() {
# The three functions left out print an `any`, which this program never does.
grep -m1 'Translated 26 of 29' "$out/emitted/$module.lean"
spawn_replay_chunks "$out/emitted" EmittedAnyInside any_inside 3 \
  EmittedAnyInside.erased_answers_its_argument=none \
  EmittedAnyInside.besideErased_boxes_both=none \
  EmittedAnyInside.written_boxes_both=none \
  EmittedAnyInside.inUnion_boxes_both=none \
  EmittedAnyInside.intOf_reads_an_int=none \
  EmittedAnyInside.intOf_refuses_a_bool=none \
  EmittedAnyInside.rightOf_reads_the_right_field=none \
  EmittedAnyInside.leftOf_reads_the_left_field=none \
  EmittedAnyInside.rightOfUnion_reads_the_right_field=none \
  EmittedAnyInside.readBack_answers=none \
  EmittedAnyInside.readLeft_answers=none \
  EmittedAnyInside.readRight_answers=none \
  EmittedAnyInside.readUnion_answers=none \
  EmittedAnyInside.readFlag_answers=none \
  EmittedAnyInside.failureInside_answers=none \
  EmittedAnyInside.failureOf_reads_an_int_failure=none \
  EmittedAnyInside.failureOf_reads_a_flag_failure=none \
  EmittedAnyInside.anyFailure_reads_both_sides=none \
  EmittedAnyInside.failedInt_answers=none \
  EmittedAnyInside.failedFlag_answers=none \
  EmittedAnyInside.givenInt_answers=none \
  EmittedAnyInside.givenFlag_answers=none \
  EmittedAnyInside.givenText_answers=none \
  EmittedAnyInside.main_runs_clean=none
await_all

# Each fault is one change to the emitted IR that a compiler bug would make:
#   record-raw-int       the int beside an `any` goes into the record as it is (#935)
#   union-raw-int        the same in a variant of a union
#   record-wrong-type    a boxed int carries the descriptor of a bool
#   record-wrong-field   the left value is stored in the right field's place
#   record-untraced      the record's layout names only its first field as a
#                        pointer, so the box in the second is never freed
#   reader-trusts-any    a reader takes any payload for an int
#   reader-wrong-field   a reader of the right field reads the left one
#   failure-one-body     the body for an int failure boxes it as a bool, as one
#                        body for every failure type would
#   failure-wrong-type   an `Error` built around an int says it holds a bool
#   failure-untagged     an `Error` built around an int says it holds a text
#   failure-text-as-box  the reader of an `any` failure takes a text for a box
mutate() {
  awk -v fault="$1" '
    /^define / {
      fn = ""
      if (/@besideErased\(/) fn = "besideErased"
      else if (/@written\(/) fn = "written"
      else if (/@inUnion\(/) fn = "inUnion"
      else if (/@intOf\(/) fn = "intOf"
      else if (/@rightOf\(/) fn = "rightOf"
      else if (/@failureOf\$mono0\(/) fn = "failureOf"
      else if (/@givenInt\(/) fn = "givenInt"
      else if (/@failureInside\(/) fn = "failureInside"
      else if (/@anyFailure\(/) fn = "anyFailure"
      seen = 0
    }
    fn == "besideErased" && fault == "record-raw-int" && /= bitcast \{ i8\*, i64 \}\* %r[0-9]+ to i8\*$/ && ++seen == 2 {
      sub(/bitcast .*$/, "inttoptr i64 %$p1 to i8*"); changed++
    }
    fn == "inUnion" && fault == "union-raw-int" && /^  store i64 %r[0-9]+, i64\* %r[0-9]+$/ && ++seen == 3 {
      sub(/store i64 %r[0-9]+,/, "store i64 %$p1,"); changed++
    }
    fn == "written" && fault == "record-wrong-type" && /@osp\.any\.desc\.int/ && ++seen == 1 {
      sub(/@osp\.any\.desc\.int/, "@osp.any.desc.bool"); changed++
    }
    fn == "written" && fault == "record-wrong-field" && /= getelementptr \{ i64, i8\*, i8\* \}, .*, i32 0, i32 1$/ {
      sub(/i32 0, i32 1$/, "i32 0, i32 2"); changed++
    }
    fn == "besideErased" && fault == "record-untraced" && /@osp_alloc_tagged_noinit\(i64 %r[0-9]+, i64 1537\)/ {
      sub(/i64 1537\)/, "i64 513)"); changed++
    }
    fn == "intOf" && fault == "reader-trusts-any" && /^  br i1 %r[0-9]+, label %L2, label %L1$/ {
      sub(/br i1 .*$/, "br label %L2"); changed++
    }
    fn == "rightOf" && fault == "reader-wrong-field" && /= getelementptr \{ i64, i8\*, i8\* \}, .*, i32 0, i32 2$/ {
      sub(/i32 0, i32 2$/, "i32 0, i32 1"); changed++
    }
    ((fn == "failureOf" && fault == "failure-one-body") || (fn == "givenInt" && fault == "failure-wrong-type")) && /@osp\.any\.desc\.int/ {
      sub(/@osp\.any\.desc\.int/, "@osp.any.desc.bool"); changed++
    }
    fn == "failureInside" && fault == "failure-untagged" && /^  store i8 2, i8\* %r[0-9]+$/ {
      sub(/i8 2,/, "i8 1,"); changed++
    }
    fn == "anyFailure" && fault == "failure-text-as-box" && /= select i1 %r[0-9]+, i8\* %r[0-9]+, i8\* %r[0-9]+$/ && ++seen == 3 {
      sub(/select i1 %r[0-9]+,/, "select i1 true,"); changed++
    }
    { print }
    END { exit changed != 1 }
  ' "$2" > "$3"
}

spawn reject record-raw-int besideErased_boxes_both readBack_answers main_runs_clean
spawn reject union-raw-int inUnion_boxes_both rightOfUnion_reads_the_right_field readUnion_answers main_runs_clean
spawn reject record-wrong-type written_boxes_both intOf_reads_an_int readLeft_answers main_runs_clean
spawn reject record-wrong-field written_boxes_both leftOf_reads_the_left_field readLeft_answers main_runs_clean
spawn reject record-untraced readBack_answers readFlag_answers main_runs_clean
spawn reject reader-trusts-any intOf_refuses_a_bool readFlag_answers main_runs_clean
spawn reject reader-wrong-field rightOf_reads_the_right_field readBack_answers readRight_answers main_runs_clean
spawn reject failure-one-body failureOf_reads_an_int_failure failedInt_answers
spawn reject failure-wrong-type givenInt_answers
spawn reject failure-untagged failureInside_answers
spawn reject failure-text-as-box givenText_answers
await_all
}

result_equality() {
spawn_replay_chunks "$out/emitted" "$proofs" result_equality 1 \
  "$proofs.sameText_every=propext" \
  "$proofs.sameNumber_every=propext"
await_all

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
mutate() {
  local fault=$1 comparator edit
  case $fault in
    outcomes-differ|number-ignored|box-not-number|number-as-text) comparator='osp\.seq\.Result\.int\.\.int\.' ;;
    *) comparator='osp\.seq\.Result\.int\.\.string\.' ;;
  esac
  case $fault in
    outcome-ignored) edit='s/(icmp eq i8 (%r[0-9]+)), %r[0-9]+$/\1, \2/' ;;
    outcomes-differ) edit='s/icmp eq (i8 %r[0-9]+, %r[0-9]+)$/icmp ne \1/' ;;
    other-kind-equal) edit='s/store i1 0,/store i1 1,/' ;;
    value-with-itself) edit='s/(icmp eq i64 (%r[0-9]+)), %r[0-9]+$/\1, \2/' ;;
    value-below) edit='s/icmp eq i64/icmp sle i64/' ;;
    text-with-itself) edit='s/(@osp_string_compare\(i8\* (%r[0-9]+)), i8\* %r[0-9]+\)/\1, i8* \2)/' ;;
    text-before) edit='s/icmp eq (i32 %r[0-9]+, 0)$/icmp sle \1/' ;;
    nothing-is-null) edit='s/select i1 %r[0-9]+,/select i1 0,/' ;;
    text-as-box) edit='s/icmp eq (i8 %r[0-9]+), 2$/icmp eq \1, 1/' ;;
    number-ignored) edit='s/(%r2[0-9] = icmp eq i64 )(%r[0-9]+), %r[0-9]+$/\1\2, \2/' ;;
    box-not-number) edit='s/(\{ i8\*, i64 \}\* %r[0-9]+, i32 0), i32 1$/\1, i32 0/' ;;
    number-as-text) edit='s/icmp eq (i8 %r[0-9]+), 2$/icmp eq \1, 3/' ;;
    itself-differs) edit='s/^  br i1 %r7, (label %L[0-9]+), (label %L[0-9]+)$/  br i1 %r7, label %itself, \2\nitself:\n  %one = icmp eq i64 %a, %b\n  br i1 %one, \2, \1/' ;;
    boxed-text-differs) edit='{ /^L1:/,/^  br /s/icmp eq (i32 %r[0-9]+, 0)$/icmp ne \1/
}' ;;
  esac
  sed -E "/^define .*@$comparator\(/,/^\}/ $edit" "$2" > "$3"
  ! cmp -s "$2" "$3"
}

spawn reject outcome-ignored sameText_every
spawn reject outcomes-differ sameNumber_every
spawn reject other-kind-equal sameText_every
spawn reject value-with-itself sameText_every
spawn reject value-below sameText_every
spawn reject text-with-itself sameText_every
spawn reject text-before sameText_every
spawn reject nothing-is-null sameText_every
spawn reject text-as-box sameText_every
spawn reject number-ignored sameNumber_every
spawn reject box-not-number sameNumber_every
spawn reject number-as-text sameNumber_every
spawn reject itself-differs sameText_every
spawn reject boxed-text-differs sameText_every
await_all
}

"$program"
