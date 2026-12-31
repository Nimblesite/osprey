/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import literal_math
import Int64Facts

/-!
  Which `int` a sign and written digits stand for, for both signs and every 64-bit magnitude
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-RUST], [ARITH-NEG-LITERAL]). This file imports
  `src/toolchain/crates/osprey-syntax/src/literal_math.lean`, the one that the build of
  `osprey-syntax` writes its Rust from, so a wrong rule there fails here.
  `make _test_literal_proofs` checks it on every CI run.

  Not proved here:
  - that the parser finds the minus sign in the source and hands it over. The bug of #984 was
    there, and only tests cover it;
  - that `signed_int` in `lib.rs` asks `literalFits` first, and that digits above 64 bits are refused;
  - the generator. `make _test_rust_agrees_with_lean` runs Lean and the generated Rust on the same
    chosen inputs and compares every answer.
  Trusted: Lean and the Rust compiler.
-/

namespace syntax.LiteralMathProofs

open syntax.LiteralMath
open Int64Facts

/-- The number that is written: a minus sign takes the digits below zero. -/
def written (negative : Bool) (magnitude : UInt64) : Int :=
  if negative then -(magnitude.toNat : Int) else magnitude.toNat

/-- A written number is accepted exactly when an `int` holds it, and its word, read as signed, is that number exactly then.
    If this is false: `case -1` matches another number, or the smallest `int` can't be written, or a number that is too large turns into another one without an error. -/
theorem literal_exact (negative : Bool) (magnitude : UInt64) :
    (literalFits negative magnitude = true ↔ Fits (written negative magnitude)) ∧
      ((word negative magnitude).toInt64.toInt = written negative magnitude ↔ Fits (written negative magnitude)) := by
  have bound := magnitude.toNat_lt
  have least : (9223372036854775807 + 1 : UInt64).toNat = 9223372036854775808 := by decide
  have most : (9223372036854775807 : UInt64).toNat = 9223372036854775807 := by decide
  refine ⟨?_, fun same => same ▸ fits _, fun holds => ?_⟩
  · unfold literalFits written Fits
    cases negative <;> simp only [Bool.false_eq_true, ↓reduceIte, decide_eq_true_iff, UInt64.le_iff_toNat_le, least, most] <;> omega
  · unfold written Fits at holds
    show (word negative magnitude).toBitVec.toInt = _
    rw [BitVec.toInt_eq_toNat_bmod]
    unfold word written
    cases negative <;> simp only [Bool.false_eq_true, ↓reduceIte, UInt64.toNat_toBitVec, UInt64.toNat_sub, UInt64.toNat_one] at * <;>
      simp only [Int.bmod_def] <;> omega

end syntax.LiteralMathProofs
