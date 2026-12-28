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
ROOTS="Bool Bool.false Bool.noConfusion Bool.not Bool.of_not_eq_true Bool.rec Bool.true Eq Eq.rec Eq.refl Eq.symm Eq.trans Exists.elim False GE.ge HAdd.hAdd HSub.hSub LT.lt Nat Nat.add Nat.add_assoc Nat.add_comm Nat.add_le_add Nat.add_le_add_left Nat.add_lt_add Nat.add_right_comm Nat.ble Nat.ble_eq_true_of_le Nat.le Nat.le.dest Nat.le_add_left Nat.le_of_ble_eq_true Nat.le_trans Nat.lt Nat.lt_of_add_lt_add_right Nat.lt_of_not_le Nat.lt_or_ge Nat.not_le_of_lt Nat.rec Nat.sub Nat.sub_zero Nat.succ Nat.succ_add Nat.succ_sub_succ Nat.zero Nat.zero_add Or Or.elim Or.inl Or.inr cond congrArg instAddNat instHAdd instHSub instLENat instLTNat instSubNat"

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
  local status=0
  timeout 120 lean --root="$OUT" "$OUT/$label.lean" > "$OUT/$label.txt" 2>&1 || status=$?
  [ "$status" = 0 ] && { echo "FAIL: Lean accepts '$label', which the kernel refuses" >&2; exit 1; }
  [ "$status" = 124 ] && { echo "FAIL: Lean gave no answer on '$label' in two minutes" >&2; exit 1; }
  echo "PASS: Lean refuses $label"
}

accepted access
accepted sums
# Lean itself names what the two theorems rest on: nothing but the kernel's rules.
{ cat "$OUT/sums.lean"; printf '#print axioms true_sum_or_fault\n#print axioms fault_means_past\n'; } > "$OUT/axioms.lean"
lean --root="$OUT" "$OUT/axioms.lean" > "$OUT/axioms.txt"
[ "$(grep -c 'does not depend on any axioms' "$OUT/axioms.txt")" = 2 ] || { echo "FAIL: a theorem of sums.ospml rests on an axiom:" >&2; cat "$OUT/axioms.txt" >&2; exit 1; }
grep -q '"axiom"' "$PROJECT/proofs/words.ndjson" && { echo "FAIL: proofs/words.ndjson declares an axiom" >&2; exit 1; }
echo "PASS: true_sum_or_fault and fault_means_past rest on no axiom, and the library declares none"
lines "$PROJECT/src/bad.ospml.rejected" > "$OUT/bad.lean"
lean --root="$OUT" "$OUT/bad.lean" > "$OUT/bad.txt" 2>&1 && { echo "FAIL: Lean accepts bad.ospml.rejected" >&2; exit 1; }
echo "PASS: Lean refuses bad.ospml.rejected"
refused limit-off-by-one sums 's/def limit : Nat := 18446744073709551616/def limit : Nat := 18446744073709551615/'
refused half-off-by-one sums 's/def half : Nat := 9223372036854775808/def half : Nat := 9223372036854775807/'
refused sign-backwards sums 's/=> Nat.ble half x$/=> Nat.ble x half/'
refused wrap-compares-backwards sums 's/(Nat.ble limit s) (Nat.sub s limit) s$/(Nat.ble s limit) (Nat.sub s limit) s/'
refused wrap-subtracts-half sums 's/(Nat.sub s limit) s$/(Nat.sub s half) s/'
refused wrap-keeps-the-wrong-side sums 's/(Nat.sub s limit) s$/s (Nat.sub s limit)/'
refused offset-swapped sums 's/(neg x) (Nat.sub x half) (Nat.add x half)$/(neg x) (Nat.add x half) (Nat.sub x half)/'
refused sum-unwrapped sums 's/=> wrap (Nat.add x y)$/=> Nat.add x y/'
refused sum-of-one-operand sums 's/=> wrap (Nat.add x y)$/=> wrap (Nat.add x x)/'
refused fault-never sums 's/def fault : Nat → Nat → Bool := .*/def fault : Nat → Nat → Bool := fun (x y : Nat) => Bool.false/'
refused fault-always sums 's/def fault : Nat → Nat → Bool := .*/def fault : Nat → Nat → Bool := fun (x y : Nat) => Bool.true/'
refused fault-without-not sums 's/(Bool.not (neg (sum x y))) Bool.false/(neg (sum x y)) Bool.false/'
refused fault-ignores-second sums 's/Bool (neg y) \(.Bool.not\)/Bool (neg x) \1/'
refused fault-on-operand-sign sums 's/(neg y) Bool.false (neg (sum x y))\(.\)$/(neg y) Bool.false (neg x)\1/'
refused claim-without-range sums 's/theorem true_sum_or_fault : ∀ (x y : Nat)\(.\) Nat.lt x limit → Nat.lt y limit → /theorem true_sum_or_fault : ∀ (x y : Nat)\1 /'
refused false-sum sums 's/(sum 2 3) 5 :=/(sum 2 3) 6 :=/'
refused false-fault sums 's/(fault 9223372036854775807 1) Bool.true :=/(fault 9223372036854775807 1) Bool.false :=/'
refused false-no-fault sums 's/(fault 18446744073709551615 1) Bool.false := @Eq.refl.{1} Bool Bool.false/(fault 18446744073709551615 1) Bool.true := @Eq.refl.{1} Bool Bool.true/'
refused ill-typed-definition sums 's/def half : Nat := /def half : Bool := /'
refused defined-twice sums 's/def half : Nat/def limit : Nat/'
refused no-proof sums 's/def half : Nat := 9223372036854775808/def half : Nat/'
refused wrong-universe sums 's/@Eq.{1} Nat (sum 2 3)/@Eq.{2} Nat (sum 2 3)/'

cd "$TOOLS"
lake build lean4export > "$OUT/lake.txt" 2>&1 || { cat "$OUT/lake.txt" >&2; exit 1; }
# shellcheck disable=SC2086
"$(lake env which lean4export)" Init -- $ROOTS > "$OUT/words.ndjson"
cmp "$OUT/words.ndjson" "$PROJECT/proofs/words.ndjson" || { echo "FAIL: proofs/words.ndjson is not what lean4export writes from Lean $PIN" >&2; exit 1; }
echo "PASS: proofs/words.ndjson is Lean $PIN's own export of: $ROOTS"
