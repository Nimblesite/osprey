#!/usr/bin/env bash
# [MATH-CODE] Checks the Lean theorems beside the proof kernel with the Lean
# release pinned in kernel_proofs/lean-toolchain: the [MATH-CODE] sources the
# kernel modules and Overwatch are compiled from, then the three proof files.
# Fails on any Lean error, on a `sorry`, and on an `axiom` declaration.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PROOFS="$ROOT/src/osprey/examples/proof/kernel_proofs"
MATH="$ROOT/src/osprey/examples/proof/kernel/src"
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

for file in "$MATH/interval_math.lean" "$MATH/sat_math.lean" "$MATH/cubical_math.lean" "$MATH/kernel_rules.lean" "$SCORE" \
  "$PROOFS/CodeLinkedProofs.lean" "$PROOFS/AlgorithmSoundness.lean" "$PROOFS/OverwatchProofs.lean"; do
  checked "$file"
done
count="$(cat "$PROOFS"/*.lean | grep -cE '^(private )?theorem ')"
echo "kernel proofs: $count theorems checked by Lean $PIN"
