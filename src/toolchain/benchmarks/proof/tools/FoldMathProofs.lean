/- A theorem here counts once MutantKit passes it and two agents who did not write it have signed it
   ([PROOF-GUARD-SIGNED]). A theorem that does not count yet says so in its own comment ([PROOF-GUARD-KIND]). -/
import fold_math
import Int64Facts

/-!
  What the type checker's constant arithmetic answers, for every pair of `int`s
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-RUST], [ARITH-EFFECT-CONST]). This file imports
  `src/toolchain/crates/osprey-types/src/arithmetic/fold_math.lean`, the one that the build of
  `osprey-types` writes its Rust from, so a wrong rule there fails here.
  `make _test_fold_proofs` checks it on every CI run.

  Stated: each "fits" test is true exactly when the exact answer is an `int`, and then the folded
  word is that exact answer. The remainder is the exact truncated remainder for every divisor but
  `0`, the least `int` by `-1` included.

  Where a test is false, the function's answer has wrapped modulo `2 ^ 64`.

  Not proved here:
  - that the checker asks the "fits" test before it folds, and reports an overflow when the test
    is false. `fold_integers` and `negated_constant` in `arithmetic.rs` do that by hand, and
    `osprey-types`'s arithmetic tests test it (`constant-overflow`);
  - that the checker folds the right operator on the right operands;
  - the parser's own negation of an integer literal (`osprey-ast/src/expr.rs`, `checked_neg`);
  - the generator. The Rust is written from these definitions by `osprey-lean`, which is not
    proved: `make _test_rust_agrees_with_lean` runs Lean and the generated Rust on the same
    chosen inputs and compares every answer.
  Trusted: Lean and the Rust compiler.
-/

namespace types.FoldMathProofs

open types.FoldMath
open Int64Facts

/-- If this is false: the compiler folds `a + b` that does not fit 64 bits into a wrapped constant instead of reporting the overflow, or refuses a sum that fits. -/
theorem sumFits_iff (a b : Int64) : sumFits a b = true ↔ Fits (a.toInt + b.toInt) := sum_check a b

/-- `a + b` is folded exactly when an `int` holds the exact sum, and the constant is that sum exactly then.
    If this is false: the compiler puts a wrong constant in your program for a folded `a + b`, or reports an overflow for one that fits.
    CONSTRUCTED, NOT YET PROVEN. -/
theorem sum_exact (a b : Int64) :
    (sumFits a b = true ↔ Fits (a.toInt + b.toInt)) ∧ ((sum a b).toInt = a.toInt + b.toInt ↔ Fits (a.toInt + b.toInt)) := by
  exact ⟨sumFits_iff a b, fun same => same ▸ fits (sum a b), toInt_add⟩

/-- If this is false: the compiler folds `a - b` that does not fit 64 bits into a wrapped constant instead of reporting the overflow, or refuses a difference that fits. -/
theorem differenceFits_iff (a b : Int64) : differenceFits a b = true ↔ Fits (a.toInt - b.toInt) :=
  difference_check a b

/-- `a - b` is folded exactly when an `int` holds the exact difference, and the constant is that difference exactly then.
    If this is false: the compiler puts a wrong constant in your program for a folded `a - b`, or reports an overflow for one that fits.
    CONSTRUCTED, NOT YET PROVEN. -/
theorem difference_exact (a b : Int64) :
    (differenceFits a b = true ↔ Fits (a.toInt - b.toInt)) ∧ ((difference a b).toInt = a.toInt - b.toInt ↔ Fits (a.toInt - b.toInt)) := by
  exact ⟨differenceFits_iff a b, fun same => same ▸ fits (difference a b), toInt_sub⟩

/-- If this is false: the compiler folds `a * b` that does not fit 64 bits into a wrapped constant instead of reporting the overflow, or refuses a product that fits. -/
theorem productFits_iff (a b : Int64) : productFits a b = true ↔ Fits (a.toInt * b.toInt) := product_check a b

/-- `a * b` is folded exactly when an `int` holds the exact product, and the constant is that product exactly then.
    If this is false: the compiler puts a wrong constant in your program for a folded `a * b`, or reports an overflow for one that fits.
    CONSTRUCTED, NOT YET PROVEN. -/
theorem product_exact (a b : Int64) :
    (productFits a b = true ↔ Fits (a.toInt * b.toInt)) ∧ ((product a b).toInt = a.toInt * b.toInt ↔ Fits (a.toInt * b.toInt)) := by
  exact ⟨productFits_iff a b, fun same => same ▸ fits (product a b), toInt_mul⟩

/-- If this is false: the compiler folds `-a` for the least integer into a wrapped constant instead of reporting the overflow. -/
theorem negationFits_iff (a : Int64) : negationFits a = true ↔ Fits (-a.toInt) := by
  have ha := Int64Facts.fits a
  unfold negationFits
  rw [bne_iff_ne, ne_eq, eq_toInt, lowest_toInt]
  unfold Fits at *; omega

/-- `-a` is folded exactly when an `int` holds the exact negation, and the constant is that negation exactly then.
    If this is false: the compiler puts a wrong constant in your program for a folded `-a`, or reports an overflow for one that fits.
    CONSTRUCTED, NOT YET PROVEN. -/
theorem negation_exact (a : Int64) :
    (negationFits a = true ↔ Fits (-a.toInt)) ∧ ((negation a).toInt = -a.toInt ↔ Fits (-a.toInt)) := by
  refine ⟨negationFits_iff a, fun same => same ▸ fits (negation a), fun holds => ?_⟩
  unfold negation
  rw [toInt_sub (by rw [zero_toInt]; simpa using holds), zero_toInt]; omega

/-- The remainder is the exact truncated remainder, for every divisor but `0`.
    If this is false: the compiler puts a wrong constant in your program for a folded `a % b`, so the compiled program and the folded one disagree.
    Given nonzero: src/toolchain/crates/osprey-types/src/arithmetic.rs#fold_integers (it folds `a % b` only when `b` is not 0)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem remainder_exact (a b : Int64) (nonzero : b.toInt ≠ 0) : (remainder a b).toInt = a.toInt.tmod b.toInt := by
  have ha := Int64Facts.fits a; have hb := Int64Facts.fits b
  unfold remainder
  split
  · rename_i h
    have minus : b.toInt = -1 := by rw [beq_iff_eq] at h; rw [h]; decide
    rw [minus, zero_toInt]; simp [Int.tmod_def]
  · rename_i h
    have other : b.toInt ≠ -1 := fun e => h (by rw [beq_iff_eq, eq_toInt, e]; decide)
    -- The quotient times the divisor is `a` less a remainder of `a`'s sign and no larger, so it lies between `a` and `0`.
    have parts := Int.tmod_def a.toInt b.toInt
    have within : (a.toInt.tmod b.toInt).natAbs ≤ a.toInt.natAbs := by
      rw [Int.natAbs_tmod]; exact Nat.mod_le _ _
    have above : 0 ≤ a.toInt → 0 ≤ a.toInt.tmod b.toInt := Int.tmod_nonneg b.toInt
    have below : a.toInt ≤ 0 → a.toInt.tmod b.toInt ≤ 0 := by
      intro negative
      have flipped := Int.neg_tmod a.toInt b.toInt
      have := Int.tmod_nonneg (a := -a.toInt) b.toInt (by omega)
      omega
    have whole : Fits (a.toInt.tdiv b.toInt * b.toInt) := by
      rw [Int.mul_comm]; unfold Fits at *; omega
    have quotient : (a / b * b).toInt = a.toInt.tdiv b.toInt * b.toInt := by
      rw [toInt_mul (by rw [toInt_div other]; exact whole), toInt_div other]
    rw [toInt_sub (by rw [quotient]; rw [Int.mul_comm]; unfold Fits at *; omega), quotient, parts, Int.mul_comm]

end types.FoldMathProofs
