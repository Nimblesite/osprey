#!/usr/bin/env bash
# [PROOF-SOURCE-SURFACE] [PROOF-SOURCE-CONVERGE] The pinned Lean reads the `def` and `theorem` lines of the
# dependent round trip exactly as Osprey's kernel read them, so two checkers agree on every line:
#   1. each accepted module's lines pass in Lean, with no warning;
#   2. each change the kernel refuses in `make _test_disciplines` is refused by Lean too;
#   3. the library the module names is byte for byte what `lean4export` writes from the pinned core,
#      so nobody edited it by hand.
# Lean's own library stands in for the `library` line: that is what the certificate was exported from.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
TOOLS="$ROOT/src/toolchain/benchmarks/proof/tools"
PROJECT="$ROOT/src/osprey/examples/disciplines/dependent_roundtrip"
OUT="$ROOT/target/proof/dependent-in-lean"
PIN="$(sed 's/.*:v//' "$TOOLS/lean-toolchain")"
# The constants the library certificate is the closure of.
ROOTS="BitVec.add BitVec.saddOverflow BitVec.ofNat BitVec.toInt Int.add Prod.mk Prod.fst Prod.snd Bool.false Bool.true Eq.refl"

rm -rf "$OUT" && mkdir -p "$OUT"
ELAN_TOOLCHAIN="$(cat "$TOOLS/lean-toolchain")"
export ELAN_TOOLCHAIN
lean --version | grep -q "version $PIN," || { echo "FAIL: need Lean $PIN, got: $(lean --version)" >&2; exit 1; }

# The declaration lines of one module, as Lean source.
lines() { sed -n -E 's/^[[:space:]]+((def|theorem) .*)$/\1/p' "$1"; }

accepted() {
  local name=$1
  lines "$PROJECT/src/$name.ospml" > "$OUT/$name.lean"
  [ -s "$OUT/$name.lean" ] || { echo "FAIL: $name.ospml has no def or theorem line" >&2; exit 1; }
  lean -DwarningAsError=true --root="$OUT" "$OUT/$name.lean" || { echo "FAIL: Lean refuses $name.ospml, which the kernel accepts" >&2; exit 1; }
  echo "PASS: Lean accepts the $(wc -l < "$OUT/$name.lean" | tr -d ' ') lines of $name.ospml"
}

refused() {
  local label=$1 name=$2 change=$3
  lines "$PROJECT/src/$name.ospml" | sed "$change" > "$OUT/$label.lean"
  cmp -s "$OUT/$label.lean" "$OUT/$name.lean" && { echo "FAIL: the change '$label' changed nothing" >&2; exit 1; }
  if lean --root="$OUT" "$OUT/$label.lean" > "$OUT/$label.txt" 2>&1; then
    echo "FAIL: Lean accepts '$label', which the kernel refuses" >&2; exit 1
  fi
  echo "PASS: Lean refuses $label"
}

accepted access
accepted sums
lines "$PROJECT/src/bad.ospml.rejected" > "$OUT/bad.lean"
lean --root="$OUT" "$OUT/bad.lean" > "$OUT/bad.txt" 2>&1 && { echo "FAIL: Lean accepts bad.ospml.rejected" >&2; exit 1; }
echo "PASS: Lean refuses bad.ospml.rejected"
refused false-sum sums 's/(answer (word 5) Bool.false) :=/(answer (word 6) Bool.false) :=/'
refused false-fault sums 's/(answer (word 9223372036854775808) Bool.true) :=/(answer (word 9223372036854775808) Bool.false) :=/'
refused false-no-fault sums 's/(answer (word 0) Bool.false) := @Eq.refl.{1} Answer (answer (word 0) Bool.false)$/(answer (word 0) Bool.true) := @Eq.refl.{1} Answer (answer (word 0) Bool.true)/'
refused broken-sum sums 's/@BitVec.add 64 a b/@BitVec.add 64 a a/'
refused broken-fault sums 's/@BitVec.saddOverflow 64 a b/Bool.false/'
refused swapped-operands-fault sums 's/@BitVec.saddOverflow 64 a b/@BitVec.saddOverflow 64 a a/'
refused ill-typed-definition sums 's/:= BitVec.ofNat 64 n/:= n/'
refused number-as-word sums 's/(checkedAdd (word 2) (word 3))/(checkedAdd 2 (word 3))/'
refused defined-twice sums 's/def Answer : Type/def Word : Type/'
refused no-proof sums 's/def Word : Type := BitVec 64/def Word : Type/'
refused wrong-universe sums 's/Prod.{0, 0} Word Bool$/Prod.{0, 1} Word Bool/'

cd "$TOOLS"
lake build lean4export > "$OUT/lake.txt" 2>&1 || { cat "$OUT/lake.txt" >&2; exit 1; }
# shellcheck disable=SC2086
"$(lake env which lean4export)" Init -- $ROOTS > "$OUT/int64.ndjson"
cmp "$OUT/int64.ndjson" "$PROJECT/proofs/int64.ndjson" || { echo "FAIL: proofs/int64.ndjson is not what lean4export writes from Lean $PIN" >&2; exit 1; }
echo "PASS: proofs/int64.ndjson is Lean $PIN's own export of: $ROOTS"
