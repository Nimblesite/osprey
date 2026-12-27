#!/usr/bin/env bash
# [MATH-CODE-TREE-AGREES] Every source in osprey-lean/tests/tree_holes is a shape whose Rust once said something else than
# its Lean, or didn't compile. The Rust of each one in `agree` has to answer what Lean answers, and the generator has to refuse
# each one in `refused`: a source that goes from the one to the other is a change to look at.
set -euo pipefail
cd "$(dirname "$0")/../.."
failed=0
for source in src/toolchain/crates/osprey-lean/tests/tree_holes/agree/*.lean \
  src/toolchain/crates/osprey-lean/tests/tree_holes/refused/*.lean; do
  wanted=$(basename "$(dirname "$source")")
  if said=$(bash scripts/proof/trees-agree-with-lean.sh tree-hole - "$source" 2>&1); then
    got=agree
  elif grep -qE '^Error: .*: (Unsupported(Term|Type)|UnexpectedToken): ' <<< "$said"; then
    got=refused
  else
    tail -8 <<< "$said" >&2
    got="neither right nor refused"
  fi
  if [ "$got" = "$wanted" ]; then
    echo "ok $(basename "$source" .lean): $got"
  else
    echo "FAIL $(basename "$source" .lean): $got, not $wanted" >&2
    failed=1
  fi
done
exit "$failed"
