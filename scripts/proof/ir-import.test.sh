#!/usr/bin/env bash
# [IR-LEAN-POISON] Tests of `spell_promises` in ir-import.sh: a promise that
# MLIR's importer would drop without a word is written out as a call, or the
# code is refused. A gate that lost one here would prove a weaker program.
set -euo pipefail
source "$(dirname "$0")/ir-import.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failures=0

report() {
  if [[ $1 == pass ]]; then echo "ok - $2"; else echo "not ok - $2"; failures=$((failures + 1)); fi
}

# spelled <name> <code> <expected>: `code` becomes exactly `expected`.
spelled() {
  printf '%s\n' "$2" > "$work/in.ll"
  if spell_promises "$work/in.ll" > "$work/out.ll" 2> "$work/err" && diff <(printf '%s\n' "$3") "$work/out.ll"; then
    report pass "$1"
  else
    cat "$work/err"
    report fail "$1"
  fi
}

# refused <name> <reason> <code>: the gate stops, and says which line and why.
refused() {
  printf '%s\n' "$3" > "$work/in.ll"
  if spell_promises "$work/in.ll" > /dev/null 2> "$work/err"; then
    report fail "$1 was accepted"
  elif grep -qF "ir-import: line 1: $2: " "$work/err"; then
    report pass "$1"
  else
    cat "$work/err"
    report fail "$1 was refused for another reason"
  fi
}

plain='define i64 @f(i64 %0, ptr %1) {
  %3 = icmp slt i64 %0, 7
  %4 = load i64, ptr %1, align 8, !tbaa !5
  br i1 %3, label %5, label %6, !prof !7
}
!5 = !{!6, !6, i64 0}'
spelled 'code without a hidden promise is left alone' "$plain" "$plain"

spelled 'samesign becomes a call on the left operand' \
  '  %3 = icmp samesign ult i64 %0, 7' \
  '  %osprey.samesign.1 = call i64 @osprey.promise.samesign.i64(i64 %0, i64 7)
  %3 = icmp ult i64 %osprey.samesign.1, 7
declare i64 @osprey.promise.samesign.i64(i64, i64)'

spelled 'samesign keeps its predicate, its width and both registers' \
  '  %9 = icmp samesign uge i32 %a, %b' \
  '  %osprey.samesign.1 = call i32 @osprey.promise.samesign.i32(i32 %a, i32 %b)
  %9 = icmp uge i32 %osprey.samesign.1, %b
declare i32 @osprey.promise.samesign.i32(i32, i32)'

spelled 'a range becomes a call on the loaded word, and other metadata stays' \
  '  %4 = load i64, ptr %3, align 8, !tbaa !5, !range !6, !noundef !9
!6 = !{i64 0, i64 2}' \
  '  %osprey.range.1 = load i64, ptr %3, align 8, !tbaa !5, !noundef !9
  %4 = call i64 @osprey.promise.range.i64(i64 %osprey.range.1, i64 0, i64 2)
!6 = !{i64 0, i64 2}
declare i64 @osprey.promise.range.i64(i64, i64, i64)'

spelled 'a range may wrap past the largest word' \
  '  %4 = load i8, ptr %3, align 1, !range !6
!6 = !{i8 1, i8 -128}' \
  '  %osprey.range.1 = load i8, ptr %3, align 1
  %4 = call i8 @osprey.promise.range.i8(i8 %osprey.range.1, i8 1, i8 -128)
!6 = !{i8 1, i8 -128}
declare i8 @osprey.promise.range.i8(i8, i8, i8)'

spelled 'the range a function gives for its answer is checked where it returns' \
  'define noundef range(i64 -1, 4) i64 @f(i64 noundef range(i64 0, 2) %0) {
  ret i64 %0
}
define i64 @g(i64 %0) {
  ret i64 %0
}' \
  'define noundef range(i64 -1, 4) i64 @f(i64 noundef range(i64 0, 2) %0) {
  %osprey.answer.2 = call i64 @osprey.promise.range.i64(i64 %0, i64 -1, i64 4)
  ret i64 %osprey.answer.2
}
define i64 @g(i64 %0) {
  ret i64 %0
}
declare i64 @osprey.promise.range.i64(i64, i64, i64)'

twice='  %3 = icmp samesign ult i64 %0, 7
  %4 = icmp samesign ult i64 %0, 8'
printf '%s\n' "$twice" > "$work/in.ll"
if [[ $(spell_promises "$work/in.ll" | grep -c '^declare') == 1 ]]; then
  report pass 'a marker used twice is declared once'
else
  report fail 'a marker used twice is declared once'
fi

refused 'a pointer that promises not to be null' 'metadata the importer would drop' \
  '  %4 = load ptr, ptr %3, align 8, !nonnull !5'
refused 'a pointer that promises its alignment' 'metadata the importer would drop' \
  '  %4 = load ptr, ptr %3, align 8, !align !5'
refused 'a call with a promise about its answer' 'metadata the importer would drop' \
  '  %4 = call ptr @g(), !nonnull !5'
refused 'a range of several pieces' 'a range that is not one pair of integers' \
  '  %4 = load i64, ptr %3, align 8, !range !6
!6 = !{i64 0, i64 2, i64 5, i64 9}'
refused 'a call with a range for its answer' 'a range on the answer of a call' \
  '  %4 = call range(i32 0, 2) i32 @g()'
refused 'a tail call with a range for its answer' 'a range on the answer of a call' \
  '  %4 = tail call fastcc noundef range(i32 0, 2) i32 @g()'
refused 'samesign on vectors' 'samesign on something that is not an integer' \
  '  %3 = icmp samesign ult <2 x i64> %0, %1'

(( failures == 0 )) || { echo "$failures of the promise tests failed" >&2; exit 1; }
