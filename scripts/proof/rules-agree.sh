#!/usr/bin/env bash
# [MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] The C that the runtime's build writes from a Lean
# file of rules answers what Lean itself computes from that file, on every combination of
# the boundary values in scripts/proof/NAME-agree/Table.lean: the generator is not proved,
# so this is the check on it. The C is compiled with undefined behaviour fatal.
#   rules-agree.sh NAME PREFIX QUALIFIER MIN_ROWS
# NAME is the Lean file in the runtime folder without `.lean`, with `_` for `-`. SOURCE names a file elsewhere.
set -euo pipefail
name="$1" prefix="$2" qualifier="$3" least="$4"
root=$(cd "$(dirname "$0")/../.." && pwd)
here="$root/scripts/proof/${name//_/-}-agree"
source="$root/${SOURCE:-src/toolchain/compiler/runtime/$name.lean}"
out="$root/target/proof/${name//_/-}-agree"
ELAN_TOOLCHAIN="$(cat "$root/src/toolchain/benchmarks/proof/tools/lean-toolchain")"
export ELAN_TOOLCHAIN
mkdir -p "$out"
cd "$root"
cargo run --quiet --manifest-path src/toolchain/Cargo.toml -p osprey-lean --example c -- \
  "$source" "$prefix" "$qualifier" "$out/${name}_gen.h"
"${CC:-${OSPREY_PROOF_CLANG:-clang}}" -std=c11 -O2 -Wall -Wextra -Werror -fsanitize=undefined -fno-sanitize-recover=all \
  -I "$out" "$here/table.c" -o "$out/table"
"$out/table" > "$out/c.txt"
lean -o "$out/$name.olean" "$source"
LEAN_PATH="$out" lean --run "$here/Table.lean" > "$out/lean.txt"
rows=$(wc -l < "$out/lean.txt")
if ! cmp -s "$out/c.txt" "$out/lean.txt"; then
  diff "$out/c.txt" "$out/lean.txt" | head -20 >&2
  echo "FAIL: the generated C and Lean disagree on $name" >&2
  exit 1
fi
[ "$rows" -ge "$least" ] || { echo "FAIL: only $rows rows compared for $name" >&2; exit 1; }
echo "$name: the generated C and Lean agree on $rows rows"
