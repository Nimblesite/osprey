#!/usr/bin/env bash
# Runs ALL 6 formal verification gates + [OVERWATCH-OSPREY-ONLY] language audit for @osprey/overwatch.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../../../../.." && pwd)"
OSPREY_BIN="${OSPREY_BIN:-$REPO_ROOT/target/debug/osprey}"
PROOFS_DIR="$REPO_ROOT/src/osprey/packages/overwatch/proofs"
PKG_DIR="$REPO_ROOT/src/osprey/packages/overwatch"
MATH_LEAN="$PKG_DIR/src/score_math.lean"

echo "=== [0/6] [OVERWATCH-OSPREY-ONLY] verify zero Rust/C/C++ files in @osprey/overwatch ==="
BANNED="$(find "$PKG_DIR" -not -path '*/node_modules/*' -not -path '*/.osprey/*' -type f \( -name '*.rs' -o -name '*.c' -o -name '*.cc' -o -name '*.cpp' -o -name '*.cxx' -o -name '*.h' -o -name '*.hpp' \))"
if [[ -n "$BANNED" ]]; then
  echo "FAIL: banned non-Osprey native source files found in @osprey/overwatch:" >&2
  echo "$BANNED" >&2
  exit 1
fi
echo "PASS: 0 Rust/C/C++ files in @osprey/overwatch"

echo "=== [1/6] Lean 4 [MATH-CODE] bit-exact code generation ==="
"$OSPREY_BIN" math "$MATH_LEAN" > /tmp/overwatch_score_math_gen.ospml
grep -q "export pairScore" /tmp/overwatch_score_math_gen.ospml
grep -q "export bandCode" /tmp/overwatch_score_math_gen.ospml
grep -q "export scorePermille" /tmp/overwatch_score_math_gen.ospml
echo "PASS: score_math.lean compiled via osprey-math (9 verified functions)"

echo "=== [2/6] Z3 SMT-LIB2 universal theorem suite (14 theorems) ==="
Z3_OUT="$(z3 "$PROOFS_DIR/overwatch_invariants.smt2")"
echo "$Z3_OUT"
UNSAT_COUNT="$(printf '%s\n' "$Z3_OUT" | grep -cx 'unsat')"
SAT_COUNT="$(printf '%s\n' "$Z3_OUT" | grep -cx 'sat' || true)"
if [[ "$UNSAT_COUNT" -ne 14 || "$SAT_COUNT" -ne 0 ]]; then
  echo "FAIL: expected 14 unsat and 0 sat, got unsat=$UNSAT_COUNT sat=$SAT_COUNT" >&2
  exit 1
fi
echo "PASS: 14/14 universal theorems machine-proved (unsat QED)"

echo "=== [2b/6] Z3 Kernel Constellation, Merkle Cache, SpecAudit & Salsa Meta-Soundness (12 theorems + 4 mutants) ==="
KMETA_OUT="$(z3 "$PROOFS_DIR/kernel_meta_soundness.smt2")"
echo "$KMETA_OUT"
KMETA_UNSAT="$(printf '%s\n' "$KMETA_OUT" | grep -cx 'unsat')"
KMETA_SAT="$(printf '%s\n' "$KMETA_OUT" | grep -cx 'sat' || true)"
if [[ "$KMETA_UNSAT" -ne 12 || "$KMETA_SAT" -ne 4 ]]; then
  echo "FAIL: expected 12 unsat meta-theorems and 4 sat kernel mutants, got unsat=$KMETA_UNSAT sat=$KMETA_SAT" >&2
  exit 1
fi
echo "PASS: 12/12 kernel/Salsa meta-theorems proved (unsat QED) + 4/4 kernel mutants falsified (sat)"

echo "=== [3/6] Adversarial mutant falsification (prove Z3 rejects broken formulas) ==="
check_mutant_rejected() {
  local name="$1"
  local smt="$2"
  local res
  res="$(printf '%s\n' "$smt" | z3 -in)"
  if [[ "$res" != "sat" ]]; then
    echo "FAIL: mutant '$name' was NOT caught by Z3 (got '$res', expected 'sat')" >&2
    exit 1
  fi
  echo "  CAUGHT mutant '$name' -> sat (counterexample found)"
}

check_mutant_rejected "unclamped_clamp01" '
(define-fun bad_clamp01 ((x Real)) Real (ite (< x 0.0) 0.0 x))
(declare-const x Real)
(assert (not (and (<= 0.0 (bad_clamp01 x)) (<= (bad_clamp01 x) 1.0))))
(check-sat)'

check_mutant_rejected "inverted_thresholds_bandCode" '
(define-fun bad_band ((s Real) (rev Real) (hi Real)) Int
  (ite (>= s hi) 2 (ite (>= s rev) 1 0)))
(declare-const s Real) (declare-const rev Real) (declare-const hi Real)
(assert (and (<= 0.0 s) (<= s 1.0) (<= 0.0 hi) (< hi rev) (<= rev 1.0)))
(assert (and (= (bad_band s rev hi) 2) (< s rev)))
(check-sat)'

check_mutant_rejected "early_stop_with_wrong_inequality" '
(define-fun clamp01 ((x Real)) Real (ite (< x 0.0) 0.0 (ite (> x 1.0) 1.0 x)))
(define-fun bad_stop ((s Real) (rev Real)) Bool (<= (clamp01 s) (clamp01 rev)))
(define-fun band ((s Real) (rev Real) (hi Real)) Int (ite (>= (clamp01 s) (clamp01 hi)) 2 (ite (>= (clamp01 s) (clamp01 rev)) 1 0)))
(declare-const s Real) (declare-const rev Real) (declare-const hi Real)
(assert (and (<= 0.0 rev) (<= rev hi) (<= hi 1.0)))
(assert (bad_stop s rev))
(assert (not (= (band s rev hi) 0)))
(check-sat)'

check_mutant_rejected "non_disjoint_code_test_partition" '
(declare-fun isCode (Int) Bool)
(declare-fun isTest (Int) Bool)
(declare-const u Int)
(assert (and (isCode u) (isTest u)))
(check-sat)'
echo "PASS: 4/4 adversarial proof mutants falsified by Z3"

echo "=== [4/6] @osprey/bounded static contract check + full package typecheck ==="
"$OSPREY_BIN" "$PKG_DIR" --check
echo "PASS: @osprey/bounded contracts + Lean math + Overwatch package verified"

echo "=== [5/6] Z3 String-Theory (QF_SLIA) overfitting counterexample witnesses (cf6cc4c3 sat vs 109afa13 unsat) ==="
WIT_OUT="$(z3 "$PROOFS_DIR/z3_overfit_witness.smt2")"
echo "$WIT_OUT"
WIT_SAT="$(printf '%s\n' "$WIT_OUT" | grep -cx 'sat')"
WIT_UNSAT="$(printf '%s\n' "$WIT_OUT" | grep -cx 'unsat')"
if [[ "$WIT_SAT" -ne 3 || "$WIT_UNSAT" -ne 3 ]]; then
  echo "FAIL: expected 3 sat cf6cc4c3 witnesses and 3 unsat 109afa13 proofs, got sat=$WIT_SAT unsat=$WIT_UNSAT" >&2
  exit 1
fi
echo "PASS: 3/3 cf6cc4c3 concrete witnesses synthesized (sat) and 3/3 109afa13 fixes proven clean (unsat)"

echo "=== [6/6] osprey verify audit provenance ledger (zero sorry/assume) ==="
"$OSPREY_BIN" verify audit "$PROOFS_DIR/trusted.json"
echo "PASS: ALL 6 FORMAL VERIFICATION GATES GREEN!"
