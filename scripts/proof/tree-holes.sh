#!/usr/bin/env bash
# [MATH-CODE-TREE-AGREES] Every source in osprey-lean/tests/tree_holes is a shape whose Rust once said something else than
# its Lean, or didn't compile. The generator has to refuse each one, or its Rust has to answer what Lean answers.
set -euo pipefail
cd "$(dirname "$0")/../.."
failed=0
for source in src/toolchain/crates/osprey-lean/tests/tree_holes/*.lean; do
  if said=$(bash scripts/proof/trees-agree-with-lean.sh tree-hole - "$source" 2>&1); then
    echo "ok $(basename "$source" .lean): the Rust and Lean agree"
  elif grep -qE '^Error: .*: Unsupported(Term|Type): ' <<< "$said"; then
    echo "ok $(basename "$source" .lean): refused"
  else
    tail -8 <<< "$said" >&2
    echo "FAIL $(basename "$source" .lean): neither refused nor right" >&2
    failed=1
  fi
done
exit "$failed"
