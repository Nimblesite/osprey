#!/usr/bin/env bash
# Code-linked checks for @osprey/overwatch's Lean math (`src/score_math.lean`),
# Osprey-only source check, and package typecheck.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../../../../.." && pwd)"
OSPREY_BIN="${OSPREY_BIN:-$(test -x "$REPO_ROOT/target/release/osprey" && echo "$REPO_ROOT/target/release/osprey" || echo "$REPO_ROOT/target/debug/osprey")}"
PROOFS_DIR="$REPO_ROOT/src/osprey/packages/overwatch/proofs"
PKG_DIR="$REPO_ROOT/src/osprey/packages/overwatch"

echo "=== [0/3] [OVERWATCH-OSPREY-ONLY] verify zero Rust/C/C++ files in @osprey/overwatch ==="
BANNED="$(find "$PKG_DIR" -not -path '*/node_modules/*' -not -path '*/.osprey/*' -type f \( -name '*.rs' -o -name '*.c' -o -name '*.cc' -o -name '*.cpp' -o -name '*.cxx' -o -name '*.h' -o -name '*.hpp' \))"
if [[ -n "$BANNED" ]]; then
  echo "FAIL: banned non-Osprey native source files found in @osprey/overwatch:" >&2
  echo "$BANNED" >&2
  exit 1
fi
echo "PASS: 0 Rust/C/C++ files in @osprey/overwatch"

echo "=== [1/3] Code-linked Lean 4.25.0 + mutation + bit-exact oracle + AST-extracted Z3 on src/score_math.lean ==="
OSPREY_BIN="$OSPREY_BIN" python3 "$PROOFS_DIR/verify_code_linked.py"

echo "=== [2/3] CI Lean proof check (scripts/proof/kernel-proofs.sh) ==="
bash "$REPO_ROOT/scripts/proof/kernel-proofs.sh"

echo "=== [3/3] Full @osprey/overwatch package typecheck ==="
"$OSPREY_BIN" "$PKG_DIR" --check --no-warnings
echo "PASS: all 3 Overwatch checks passed"
