#!/usr/bin/env bash
# The checks behind @osprey/overwatch's scoring maths: Lean, Z3 and @osprey/bounded.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../../../../.." && pwd)"
OSPREY_BIN="${OSPREY_BIN:-$REPO_ROOT/target/debug/osprey}"
PROOFS_DIR="$REPO_ROOT/src/osprey/packages/overwatch/proofs"
PKG_DIR="$REPO_ROOT/src/osprey/packages/overwatch"
MATH_LEAN="$PKG_DIR/src/score_math.lean"

echo "=== [0/2] [OVERWATCH-OSPREY-ONLY] verify zero Rust/C/C++ files in @osprey/overwatch ==="
BANNED="$(find "$PKG_DIR" -not -path '*/node_modules/*' -not -path '*/.osprey/*' -type f \( -name '*.rs' -o -name '*.c' -o -name '*.cc' -o -name '*.cpp' -o -name '*.cxx' -o -name '*.h' -o -name '*.hpp' \))"
if [[ -n "$BANNED" ]]; then
  echo "FAIL: banned non-Osprey native source files found in @osprey/overwatch:" >&2
  echo "$BANNED" >&2
  exit 1
fi
echo "PASS: 0 Rust/C/C++ files in @osprey/overwatch"

echo "=== [1/2] Lean 4.25.0 proofs about the compiled [MATH-CODE] sources (11 theorems), source mutations, Lean-vs-Osprey values, Z3 on formulas extracted from score_math.lean, export replay, SHA-256 ==="
OSPREY_BIN="$OSPREY_BIN" python3 "$PROOFS_DIR/verify_code_linked.py"

echo "=== [2/2] @osprey/bounded static contract check + full package typecheck ==="
"$OSPREY_BIN" "$PKG_DIR" --check --no-warnings
echo "PASS: @osprey/bounded contracts + Lean math + Overwatch package verified"

echo "PASS: all checks"
