#!/usr/bin/env bash
# [MATH-CODE-LLVM] The LLVM IR that the compiler puts in every program (checked arithmetic, the list cursor's test, the 128-bit product) answers
# what Lean computes from the definitions it is generated from, at every width, on every combination of the edges in
# llvm-rules-agree/Table.lean. The generator is not proved, so this is the check on it: a test of those inputs, not a proof
# for all. With PLANT set to a sed script the generated IR is changed first, and the run must fail.
#   [PLANT=<sed script>] llvm-agrees-with-lean.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
out="$PWD/target/proof/llvm-rules-agree"
tools=src/toolchain/benchmarks/proof/tools
codegen=src/toolchain/crates/osprey-codegen/src
sources=("$codegen/arithmetic/checked_math.lean" "$codegen/list_cursor/cursor_math.lean" "$codegen/arithmetic/wide_math.lean")
ELAN_TOOLCHAIN="$(cat "$tools/lean-toolchain")"
export ELAN_TOOLCHAIN
rm -rf "$out" && mkdir -p "$out"
for source in "${sources[@]}"; do
  name=$(basename "$source" .lean)
  cargo run --quiet --manifest-path src/toolchain/Cargo.toml -p osprey-lean --example llvm -- "$source" > "$out/$name.rs"
  {
    echo 'fn main() {'
    sed -nE 's/^pub\(crate\) const ([A-Z_]+): &\[Generated\].*/  for one in \1 { println!("{}\\n{}", one.declares.unwrap_or_default(), one.ir); }/p' "$out/$name.rs"
    echo '}'
  } >> "$out/$name.rs"
  rustc --edition 2021 -A dead_code -o "$out/$name" "$out/$name.rs"
  "$out/$name"
done | awk '/^declare / && seen[$0]++ { next } { print }' > "$out/program.ll"
if [ -n "${PLANT:-}" ]; then
  cp "$out/program.ll" "$out/shipped.ll"
  sed -i.bak -E "$PLANT" "$out/program.ll"
  ! cmp -s "$out/shipped.ll" "$out/program.ll" || { echo "FAIL: $PLANT changes nothing" >&2; exit 2; }
fi
for file in "$tools/llvm_ops.lean" "${sources[@]}"; do
  LEAN_PATH="$out" lean -o "$out/$(basename "$file" .lean).olean" "$file"
done
LEAN_PATH="$out" lean --run scripts/proof/llvm-rules-agree/Table.lean > "$out/table.ll" || { head -5 "$out/table.ll" >&2; exit 1; }
cat "$out/table.ll" >> "$out/program.ll"
"${CLANG:-clang}" -O0 -Wno-override-module -o "$out/program" "$out/program.ll"
if ! "$out/program" > "$out/answers.txt"; then
  grep -v ', 0 wrong$' "$out/answers.txt" >&2
  echo "FAIL: the generated LLVM IR does not answer what Lean answers" >&2
  exit 1
fi
awk -F'[ :]+' '{ cases += $2; n++ } END { print "the generated LLVM IR and Lean agree: " n " functions, " cases " cases" }' "$out/answers.txt"
