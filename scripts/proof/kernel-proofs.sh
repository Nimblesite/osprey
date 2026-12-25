#!/usr/bin/env bash
# [MATH-CODE] Checks Overwatch's real code-linked Lean theorems with the Lean
# release pinned in src/osprey/packages/overwatch/proofs/lean-toolchain:
# `score_math.lean` (the exact source `osprey-math` compiles into
# `overwatch::ScoreMath`) and `ScoreMathProofs.lean` (which imports it directly).
# Fails on any Lean error, on a `sorry`, and on an `axiom` declaration.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PROOFS="$ROOT/src/osprey/packages/overwatch/proofs"
SCORE="$ROOT/src/osprey/packages/overwatch/src/score_math.lean"
OUT="$ROOT/target/proof/kernel_proofs"
PIN="$(sed 's/.*:v//' "$PROOFS/lean-toolchain")"

rm -rf "$OUT" && mkdir -p "$OUT"
# elan takes the pin from ELAN_TOOLCHAIN; Lean needs every file under its root.
export ELAN_TOOLCHAIN="$(cat "$PROOFS/lean-toolchain")"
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

for file in "$SCORE" "$PROOFS/ScoreMathProofs.lean"; do
  checked "$file"
done
count="$(grep -cE '^(private )?theorem ' "$PROOFS/ScoreMathProofs.lean")"
echo "overwatch math proofs: $count theorems checked by Lean $PIN"
