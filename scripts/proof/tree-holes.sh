#!/usr/bin/env bash
# [MATH-CODE-TREE-AGREES] Every source in osprey-lean/tests/tree_holes is a shape whose Rust once said something else than
# its Lean, or didn't compile. The Rust of each one in `agree` has to answer what Lean answers, and the generator has to refuse
# each one in `refused`: a source that goes from the one to the other is a change to look at. As many run at once as there
# are processors, each in its own folder.
#   tree-holes.sh [SOURCE]
set -euo pipefail
cd "$(dirname "$0")/../.."

checked() {
  local source=$1 name wanted got said
  name=$(basename "$source" .lean)
  wanted=$(basename "$(dirname "$source")")
  if said=$(bash scripts/proof/trees-agree-with-lean.sh "tree-holes/$name" - "$source" 2>&1); then
    got=agree
  elif grep -qE '^Error: .*: (Unsupported(Term|Type)|UnexpectedToken): ' <<< "$said"; then
    got=refused
  else
    got="neither right nor refused: $(tail -8 <<< "$said")"
  fi
  if [ "$got" = "$wanted" ]; then
    echo "ok $name: $got"
  else
    echo "FAIL $name: $got, not $wanted" >&2
    return 1
  fi
}

if [ $# -gt 0 ]; then
  checked "$1"
  exit
fi
# Built once here, so that no run waits for another one's build.
cargo build --quiet --manifest-path src/toolchain/Cargo.toml -p osprey-lean --example trees
printf '%s\0' src/toolchain/crates/osprey-lean/tests/tree_holes/agree/*.lean \
  src/toolchain/crates/osprey-lean/tests/tree_holes/refused/*.lean |
  xargs -0 -n 1 -P "$(getconf _NPROCESSORS_ONLN)" bash scripts/proof/tree-holes.sh
