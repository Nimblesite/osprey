#!/usr/bin/env bash
# [MATH-CODE] The pinned Lean checks the theorems about Overwatch's shipped math.
# ScoreMathProofs.lean imports score_math.lean, the very file `osprey math` compiles
# into `overwatch::ScoreMath`. Fails on any Lean error, on a `sorry` and on an axiom.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SCORE="$ROOT/src/osprey/packages/overwatch/src/score_math.lean"
PROOFS="$ROOT/src/toolchain/benchmarks/proof/overwatch/ScoreMathProofs.lean"
PIN_FILE="$ROOT/src/toolchain/benchmarks/proof/tools/lean-toolchain"
OUT="$ROOT/target/proof/overwatch"
PIN="$(sed 's/.*:v//' "$PIN_FILE")"

rm -rf "$OUT" && mkdir -p "$OUT"
# elan takes the pin from ELAN_TOOLCHAIN; Lean needs every file under its root.
ELAN_TOOLCHAIN="$(cat "$PIN_FILE")"
export ELAN_TOOLCHAIN
cd "$ROOT"
lean --version | grep -q "version $PIN," || { echo "FAIL: need Lean $PIN, got: $(lean --version)" >&2; exit 1; }

checked() {
  local file="$1" name
  name="$(basename "$file" .lean)"
  if grep -nE '^[[:space:]]*(axiom|unsafe|opaque)[[:space:]]|\bsorry\b|\bnative_decide\b' "$file" | grep -v '`sorry`'; then
    echo "FAIL: $file has a sorry, an axiom or an unchecked declaration" >&2; exit 1
  fi
  if ! LEAN_PATH="$OUT" lean -o "$OUT/$name.olean" "$file" > "$OUT/$name.log" 2>&1 || grep -qE 'error|sorry' "$OUT/$name.log"; then
    cat "$OUT/$name.log" >&2; echo "FAIL: Lean rejected $file" >&2; exit 1
  fi
  echo "ok $name"
}

checked "$SCORE"
checked "$PROOFS"
echo "overwatch math proofs: $(grep -cE '^theorem ' "$PROOFS") theorems checked by Lean $PIN"
