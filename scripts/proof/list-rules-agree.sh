#!/usr/bin/env bash
# [MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] The C that the runtime's build writes from
# list_rules.lean answers what Lean itself computes from that file, on every combination of
# the boundary values in list-rules-agree/Table.lean: the generator is not proved, so this
# is the check on it. The C is compiled with undefined behaviour fatal.
#   list-rules-agree.sh
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
here="$root/scripts/proof/list-rules-agree"
source="$root/src/toolchain/compiler/runtime/list_rules.lean"
out="$root/target/proof/list-rules-agree"
ELAN_TOOLCHAIN="$(cat "$root/src/toolchain/benchmarks/proof/tools/lean-toolchain")"
export ELAN_TOOLCHAIN
rm -rf "$out" && mkdir -p "$out"
cd "$root"
cargo run --quiet --manifest-path src/toolchain/Cargo.toml -p osprey-lean --example c -- \
  "$source" osp_list_ OSP_LIST_RULE "$out/list_rules_gen.h"
"${CC:-cc}" -std=c11 -O2 -Wall -Wextra -Werror -fsanitize=undefined -fno-sanitize-recover=all \
  -I "$out" "$here/table.c" -o "$out/table"
"$out/table" > "$out/c.txt"
lean -o "$out/list_rules.olean" "$source"
LEAN_PATH="$out" lean --run "$here/Table.lean" > "$out/lean.txt"
rows=$(wc -l < "$out/lean.txt")
if ! cmp -s "$out/c.txt" "$out/lean.txt"; then
  diff "$out/c.txt" "$out/lean.txt" | head -20 >&2
  echo "FAIL: the generated C and Lean disagree" >&2
  exit 1
fi
[ "$rows" -gt 100000 ] || { echo "FAIL: only $rows rows compared" >&2; exit 1; }
echo "list rules: the generated C and Lean agree on $rows rows"
