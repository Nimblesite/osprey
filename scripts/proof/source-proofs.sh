#!/usr/bin/env bash
# [CORRECT-BY-CONSTRUCTION] [MATH-CODE] The pinned Lean checks theorems about shipped math.
# SOURCE is the very file that `osprey math` compiles into its package, and PROOFS, in
# src/toolchain/benchmarks/proof/tools, imports it. No other copy of the math exists.
# Fails on any Lean error, on a `sorry` and on an axiom. The modules go to target/proof/FOLDER.
# LEMMAS are the other files they import, each after those it imports itself: beside PROOFS by name, or anywhere by a path from
# the root. One that SOURCE imports is checked before SOURCE.
#   source-proofs.sh FOLDER SOURCE PROOFS [LEMMAS...]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SOURCE="$ROOT/$2"
PROOFS="$ROOT/src/toolchain/benchmarks/proof/tools/$3"
PIN_FILE="$ROOT/src/toolchain/benchmarks/proof/tools/lean-toolchain"
OUT="$ROOT/target/proof/$1"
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

imports() { grep -qxF "import $(basename "$2" .lean)" "$1"; }
place() { case "$1" in */*) echo "$ROOT/$1" ;; *) echo "$(dirname "$PROOFS")/$1" ;; esac; }

imports "$PROOFS" "$SOURCE" || { echo "FAIL: $3 does not import $2" >&2; exit 1; }
for lemmas in "${@:4}"; do
  if imports "$SOURCE" "$lemmas"; then checked "$(place "$lemmas")"; fi
done
checked "$SOURCE"
for lemmas in "${@:4}"; do
  if imports "$SOURCE" "$lemmas"; then continue; fi
  checked "$(place "$lemmas")"
done
checked "$PROOFS"
echo "$2: $(grep -cE '^theorem ' "$PROOFS") theorems checked by Lean $PIN"
