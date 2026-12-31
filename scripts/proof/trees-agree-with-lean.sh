#!/usr/bin/env bash
# [MATH-CODE-TREE-AGREES] Lean runs every definition of a tree SOURCE on sampled inputs, the Rust generated from SOURCE is
# compiled and runs on the same inputs, and every answer must be the same value. The generator is not proved: this is the
# check that what it wrote says what Lean says. It is a test of those inputs, not a proof for all inputs.
# NAMES gives the Lean types that have another name in Rust (`Ty=Type`, or `-`). KEYS says in what order the entries of a
# map are given: `sorted`, or `unsorted` or `repeated`, which Lean has to refuse, or the run fails.
# With PLANT set to a sed script the generated Rust is changed first, and the run must fail.
#   [PLANT=<sed script>] [KEYS=sorted] [SAMPLES=60] trees-agree-with-lean.sh FOLDER NAMES SOURCE [IMPORTED...]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HERE="$ROOT/scripts/proof/tree-agree"
OUT="$ROOT/target/proof/$1/agree"
names="$2" source="$3"
shift 3
ELAN_TOOLCHAIN="$(cat "$ROOT/src/toolchain/benchmarks/proof/tools/lean-toolchain")"
export ELAN_TOOLCHAIN
rm -rf "$OUT" && mkdir -p "$OUT"
cd "$ROOT"
stem() { basename "$1" .lean; }
generated() { cargo run --quiet --manifest-path src/toolchain/Cargo.toml -p osprey-lean --example trees -- "$names" "$@"; }

{
  echo "use std::collections::BTreeMap;"
  for imported in "$@"; do generated "$imported"; done
  generated "$source" "$@"
} > "$OUT/generated.rs"
if [ -n "${PLANT:-}" ]; then
  sed -i.bak -E "$PLANT" "$OUT/generated.rs"
  ! cmp -s "$OUT/generated.rs.bak" "$OUT/generated.rs" || { echo "FAIL: $PLANT changes nothing" >&2; exit 2; }
fi

for file in sorted_map decimal; do lean -o "$OUT/$file.olean" "src/toolchain/crates/osprey-lean/src/$file.lean"; done
LEAN_PATH="$OUT" lean -o "$OUT/TreeAgree.olean" "$HERE/TreeAgree.lean"
for file in "$@" "$source"; do LEAN_PATH="$OUT" lean -o "$OUT/$(stem "$file").olean" "$file"; done
{
  echo "import TreeAgree"
  echo "import $(stem "$source")"
  echo "set_option maxHeartbeats 0"
  echo "#tree_agree $(stem "$source") ${KEYS:-sorted} ${SAMPLES:-60} renaming \"$names\""
} > "$OUT/Ask.lean"
# Lean can't write to this folder here [PROOF-GUARD-CONTAINED], so it says the cases, and how many samples it refuses.
LEAN_PATH="$OUT" lean "$OUT/Ask.lean" > "$OUT/said.txt" || { cat "$OUT/said.txt" >&2; exit 1; }
sed -E -i.bak 's/^[^ ]*Ask\.lean:[0-9:]* info: //' "$OUT/said.txt"
grep '^Lean refuses ' "$OUT/said.txt" || true
grep -v '^Lean refuses ' "$OUT/said.txt" > "$OUT/cases.rs"
cat "$OUT/generated.rs" "$HERE/harness.rs" "$OUT/cases.rs" > "$OUT/agree.rs"
rustc --edition 2021 -A dead_code -C overflow-checks=on -C opt-level=0 -C debuginfo=0 -o "$OUT/agree" "$OUT/agree.rs"
if ! "$OUT/agree" > "$OUT/answers.txt"; then
  cat "$OUT/answers.txt" >&2
  echo "FAIL: the Rust generated from $source does not answer what Lean answers" >&2
  exit 1
fi
echo "ok $source: $(tail -1 "$OUT/answers.txt")"
