#!/usr/bin/env bash
# [INT-COMPARE-CODE] `LineReader.lean`, which CompareCodeProofs.lean reads the compiler's lines with, reads them as LLVM does.
# The compiler compiles every comparison of an `int` with several numbers, on either side and on both. LLVM runs each `icmp`
# that it wrote for 16 values, and the reader has to answer the same. Then the same for wrong lines: other comparisons, other
# numbers and the operands the other way round. Lines that are no comparison of two words have to get no answer at all.
# It is a test of these lines, not a proof for all.
#   compare-lines.sh <osprey>
set -euo pipefail
osprey=$1
cd "$(dirname "$0")/../.."
out="$PWD/target/proof/compare-lines"
tools=src/toolchain/benchmarks/proof/tools
ELAN_TOOLCHAIN="$(cat "$tools/lean-toolchain")"
export ELAN_TOOLCHAIN
rm -rf "$out" && mkdir -p "$out"
numbers=(0 1 -1 42 -42 9 9223372036854775807 -9223372036854775807)

program() {
  local op number place=0
  for op in '==' '!=' '<' '<=' '>' '>='; do
    for number in "${numbers[@]}"; do
      place=$((place + 1))
      printf 'fn right%s(x: int) -> bool = x %s (%s)\n' "$place" "$op" "$number"
      printf 'fn left%s(x: int) -> bool = (%s) %s x\n' "$place" "$number" "$op"
      printf 'fn both%s() -> bool = (%s) %s 7\n' "$place" "$number" "$op"
    done
  done
  echo 'print("${right1(1)}")'
}
program > "$out/lines.osp"
"$osprey" "$out/lines.osp" --llvm --memory=arc > "$out/lines.ll"
sed -nE 's/^ *(%[a-z0-9_.]+ = icmp [a-z]+ i64 .*)$/\1/p' "$out/lines.ll" | sort -u > "$out/emitted.txt"
wanted=$((6 * ${#numbers[@]} * 3))
found=$(grep -c . "$out/emitted.txt")
[ "$found" -eq "$wanted" ] || { echo "FAIL: the program compares $wanted times and the compiler wrote $found lines" >&2; exit 1; }

{
  cat "$out/emitted.txt"
  # Another comparison, with a sign and without.
  sed -E 's/icmp eq/icmp ne/; t; s/icmp ne/icmp eq/; t; s/icmp sl/icmp sg/; t; s/icmp sg/icmp sl/' "$out/emitted.txt"
  sed -nE 's/icmp s([lg])t/icmp s\1e/p; s/icmp s([lg])e/icmp u\1t/p; s/icmp s([lg])t/icmp u\1e/p' "$out/emitted.txt"
  # The operands the other way round, and another number.
  sed -E 's/i64 (.*), (.*)$/i64 \2, \1/' "$out/emitted.txt"
  sed -nE 's/^(.*, -?)([0-9])$/\14\2/p; s/^(.*, )([0-9]+)$/\1-\2/p; s/^(.*, )-([0-9]+)$/\1\2/p' "$out/emitted.txt"
} | sort -u > "$out/lines.txt"
{
  sed -E 's/i64/i32/' "$out/emitted.txt"
  sed -E 's/icmp [a-z]+/add/' "$out/emitted.txt"
  sed -E 's/, / /' "$out/emitted.txt"
  sed -E 's/$/x/' "$out/emitted.txt"
  sed -E 's/$/, 1/' "$out/emitted.txt"
  sed -E 's/i64 .*,/i64 %other,/' "$out/emitted.txt"
  sed -E 's/, .*$/, 9223372036854775808/' "$out/emitted.txt"
  sed -E 's/, .*$/, -/' "$out/emitted.txt"
  sed -E 's/^/x/' "$out/emitted.txt"
} | sort -u > "$out/refused.txt"

# `register|held|line`: the register that a line reads is the one it names, `%x` where it names none.
rows() {
  awk '{ held = "x"; if (match($0, /i64 .*%[^, ]+/)) { held = substr($0, RSTART, RLENGTH); sub(/.*%/, "", held) } print $1 "|" held "|" $0 }' "$1"
}
rows "$out/lines.txt" > "$out/lines.rows"
sed 's/^\([^|]*\)|[^|]*|/%r0|$p0|/' <(rows "$out/refused.txt") > "$out/refused.rows"

# LLVM's own answers: one function for each line, and a program that calls it with every number that Table.lean has.
awk -F'|' '{ printf "define i1 @line%d(i64 %%%s) {\n  %s\n  ret i1 %s\n}\n", NR, $2, $3, $1 }' "$out/lines.rows" > "$out/module.ll"
{
  printf '#include <stdbool.h>\n#include <stdint.h>\n#include <stdio.h>\n'
  awk -F'|' '{ printf "bool line%d(int64_t);\n", NR }' "$out/lines.rows"
  echo 'static const struct { const char *text; bool (*line)(int64_t); } lines[] = {'
  awk -F'|' '{ printf "  {\"%s\", line%d},\n", $3, NR }' "$out/lines.rows"
  echo '};'
  echo "static const int64_t nums[] = {$(sed -nE '/^def nums/,/\]$/p' scripts/proof/compare-lines-agree/Table.lean |
    tr -d '\n' | sed -E 's/.*:= \[(.*)\].*/\1/; s/-9223372036854775808/INT64_MIN/')};"
  cat << 'C'
int main(void) {
  for (size_t i = 0; i < sizeof lines / sizeof *lines; i++) {
    printf("%s: ", lines[i].text);
    for (size_t j = 0; j < sizeof nums / sizeof *nums; j++) putchar(lines[i].line(nums[j]) ? '1' : '0');
    putchar('\n');
  }
}
C
} > "$out/driver.c"
"${CLANG:-clang}" -O0 -Wno-override-module -o "$out/program" "$out/driver.c" "$out/module.ll"
"$out/program" > "$out/llvm.txt"

lean -o "$out/LineReader.olean" "$tools/LineReader.lean"
LEAN_PATH="$out" lean --run scripts/proof/compare-lines-agree/Table.lean "$out/lines.rows" > "$out/lean.txt"
LEAN_PATH="$out" lean --run scripts/proof/compare-lines-agree/Table.lean "$out/refused.rows" > "$out/lean-refused.txt"
if ! diff "$out/llvm.txt" "$out/lean.txt" > "$out/differ.txt"; then
  head -10 "$out/differ.txt" >&2; echo "FAIL: LineReader.lean does not read these lines as LLVM does" >&2; exit 1
fi
if grep -m 5 -v ': ?*$' "$out/lean-refused.txt" >&2; then
  echo "FAIL: LineReader.lean answers for a line that is no comparison of two such words" >&2; exit 1
fi
echo "LineReader.lean reads $found emitted lines and $(($(wc -l < "$out/lines.txt") - found)) wrong ones as LLVM does, and refuses $(wc -l < "$out/refused.txt") that are no comparison"
