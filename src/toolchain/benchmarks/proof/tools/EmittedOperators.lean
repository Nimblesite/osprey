/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-OPERATORS] For every pair of values, the code the compiler emits for each comparison of `int` and each operator of
   `bool` answers what the operator means. Once on variables, and once with an operand that the compiler can see.

   Each function of `src/osprey/examples/proof/safety/operators.osp` is one operator and nothing else, and
   `scripts/proof/ir-features.txt` ties it to that operator. The IR is what `osprey --llvm` prints: no optimiser ran on it.
   It calls nothing, so no theorem here rests on a description of the runtime.

   WHAT THIS IS ABOUT: the IR of an operator on operands that are values already. Not how the compiler works out an
   operand that is an expression, and not the machine code LLVM makes of the IR.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedOperatorsMod

namespace EmittedOperators
open LlvmSubset

/-- What the emitted function `index` answers to these arguments. -/
def run := runLeaf EmittedOperatorsMod.module

private theorem int64_is_int (a : Int64) : IsInt a.toInt := by
  have hlt : a.toBitVec.toFin.val < 2 ^ 64 := a.toBitVec.toFin.isLt
  show IsInt (if 2 * a.toBitVec.toFin.val < 2 ^ 64 then (a.toBitVec.toFin.val : Int) else (a.toBitVec.toFin.val : Int) - (2 ^ 64 : Nat))
  split
  case isTrue h =>
    have hlt63 : a.toBitVec.toFin.val < 2 ^ 63 := by
      cases Nat.lt_or_ge a.toBitVec.toFin.val (2 ^ 63) with
      | inl hsmall => exact hsmall
      | inr hbig => exact absurd h (Nat.not_lt.mpr (Nat.mul_le_mul_left 2 hbig))
    exact ⟨Int.le_trans (by decide) (Int.natCast_nonneg _), Int.ofNat_lt.mpr hlt63⟩
  case isFalse h =>
    have hge : 2 ^ 63 ≤ a.toBitVec.toFin.val := by
      cases Nat.lt_or_ge a.toBitVec.toFin.val (2 ^ 63) with
      | inl hsmall => exact absurd (Nat.mul_lt_mul_of_pos_left hsmall (by decide : 0 < 2)) h
      | inr hbig => exact hbig
    have sub_lt : (a.toBitVec.toFin.val : Int) - (2 ^ 64 : Nat) < 0 := by
      have h1 : (a.toBitVec.toFin.val : Int) < (2 ^ 64 : Nat) := Int.ofNat_lt.mpr hlt
      rw [← Int.sub_self (2 ^ 64 : Int)]
      exact Int.sub_lt_sub_right h1 _
    have sub_ge : Int.negOfNat (2 ^ 63) ≤ (a.toBitVec.toFin.val : Int) - (2 ^ 64 : Nat) := by
      have h1 : (2 ^ 63 : Int) ≤ (a.toBitVec.toFin.val : Int) := Int.ofNat_le.mpr hge
      have h2 : Int.negOfNat (2 ^ 63) = (2 ^ 63 : Int) - (2 ^ 64 : Nat) := by decide
      rw [h2]
      exact Int.sub_le_sub_right h1 _
    exact ⟨sub_ge, Int.lt_trans sub_lt (by decide)⟩

/-! ### `int`: the answer is the one the numbers have, for every pair of 64-bit numbers -/

/-- If false: `==` calls two different numbers the same, or a number different from itself. -/
theorem sameInt_every (a b : Int64) :
    run EmittedOperatorsMod.«sameInt(i64,i64)» [.int a.toInt, .int b.toInt] = .ok (flag (decide (a.toInt = b.toInt))) := by
  rw [← says_equal (int64_is_int a) (int64_is_int b)]; run_leaf []

/-- If false: `==` calls two different numbers the same, or a number different from itself, when the program names one of them. -/
theorem sameIntAs_every {a : Int} (ha : IsInt a) :
    run EmittedOperatorsMod.«sameIntAs(i64)» [.int a] = .ok (flag (decide (a = 42))) := by
  rw [← says_equal ha (by decide)]; run_leaf []

/-- If false: `!=` misses a difference between two numbers, or sees one where there is none. -/
theorem otherInt_every (a b : Int64) :
    run EmittedOperatorsMod.«otherInt(i64,i64)» [.int a.toInt, .int b.toInt] = .ok (flag (decide (a.toInt ≠ b.toInt))) := by
  rw [← says_other (int64_is_int a) (int64_is_int b)]; run_leaf []

/-- If false: `!=` misses a difference between two numbers, or sees one where there is none, when the program names one of them. -/
theorem otherIntThan_every {a : Int} (ha : IsInt a) :
    run EmittedOperatorsMod.«otherIntThan(i64)» [.int a] = .ok (flag (decide (a ≠ 42))) := by
  rw [← says_other ha (by decide)]; run_leaf []

/-- If false: `<` puts two numbers in the wrong order, say a negative one above a positive one. -/
theorem less_every (a b : Int64) :
    run EmittedOperatorsMod.«less(i64,i64)» [.int a.toInt, .int b.toInt] = .ok (flag (decide (a.toInt < b.toInt))) := by
  rw [← says_less (int64_is_int a) (int64_is_int b)]; run_leaf []

/-- If false: `<` puts two numbers in the wrong order, say a negative one above a positive one, when the program names one of them. -/
theorem lessThan_every {a : Int} (ha : IsInt a) :
    run EmittedOperatorsMod.«lessThan(i64)» [.int a] = .ok (flag (decide (a < 42))) := by
  rw [← says_less ha (by decide)]; run_leaf []

/-- If false: `<=` puts two numbers in the wrong order, or leaves out the case that they are equal. -/
theorem atMost_every (a b : Int64) :
    run EmittedOperatorsMod.«atMost(i64,i64)» [.int a.toInt, .int b.toInt] = .ok (flag (decide (a.toInt ≤ b.toInt))) := by
  rw [← says_at_most (int64_is_int a) (int64_is_int b)]; run_leaf []

/-- If false: `<=` puts two numbers in the wrong order, or leaves out the case that they are equal, when the program names one of them. -/
theorem atMostThis_every {a : Int} (ha : IsInt a) :
    run EmittedOperatorsMod.«atMostThis(i64)» [.int a] = .ok (flag (decide (a ≤ 42))) := by
  rw [← says_at_most ha (by decide)]; run_leaf []

/-- If false: `>` puts two numbers in the wrong order, say a negative one above a positive one. -/
theorem more_every (a b : Int64) :
    run EmittedOperatorsMod.«more(i64,i64)» [.int a.toInt, .int b.toInt] = .ok (flag (decide (b.toInt < a.toInt))) := by
  rw [← says_less (int64_is_int b) (int64_is_int a)]; run_leaf []

/-- If false: `>` puts two numbers in the wrong order, say a negative one above a positive one, when the program names one of them. -/
theorem moreThan_every {a : Int} (ha : IsInt a) :
    run EmittedOperatorsMod.«moreThan(i64)» [.int a] = .ok (flag (decide (42 < a))) := by
  rw [← says_less (by decide) ha]; run_leaf []

/-- If false: `>=` puts two numbers in the wrong order, or leaves out the case that they are equal. -/
theorem atLeast_every (a b : Int64) :
    run EmittedOperatorsMod.«atLeast(i64,i64)» [.int a.toInt, .int b.toInt] = .ok (flag (decide (b.toInt ≤ a.toInt))) := by
  rw [← says_at_most (int64_is_int b) (int64_is_int a)]; run_leaf []

/-- If false: `>=` puts two numbers in the wrong order, or leaves out the case that they are equal, when the program names one of them. -/
theorem atLeastThis_every {a : Int} (ha : IsInt a) :
    run EmittedOperatorsMod.«atLeastThis(i64)» [.int a] = .ok (flag (decide (42 ≤ a))) := by
  rw [← says_at_most (by decide) ha]; run_leaf []

/-! ### `bool` -/

/-- If false: `==` answers wrongly for two truth values. -/
theorem sameBool_every (a b : Bool) :
    run EmittedOperatorsMod.«sameBool(i1,i1)» [flag a, flag b] = .ok (flag (a == b)) := by
  cases a <;> cases b <;> kernel_rfl

/-- If false: `==` answers wrongly for two truth values, when the program names one of them. -/
theorem sameBoolAs_every (a : Bool) :
    run EmittedOperatorsMod.«sameBoolAs(i1)» [flag a] = .ok (flag (a)) := by
  cases a <;> kernel_rfl

/-- If false: `!=` answers wrongly for two truth values. -/
theorem otherBool_every (a b : Bool) :
    run EmittedOperatorsMod.«otherBool(i1,i1)» [flag a, flag b] = .ok (flag (a != b)) := by
  cases a <;> cases b <;> kernel_rfl

/-- If false: `!=` answers wrongly for two truth values, when the program names one of them. -/
theorem otherBoolThan_every (a : Bool) :
    run EmittedOperatorsMod.«otherBoolThan(i1)» [flag a] = .ok (flag (!a)) := by
  cases a <;> kernel_rfl

/-- If false: `&&` answers `true` when one side is `false`, or `false` when both are `true`. -/
theorem both_every (a b : Bool) :
    run EmittedOperatorsMod.«both(i1,i1)» [flag a, flag b] = .ok (flag (a && b)) := by
  cases a <;> cases b <;> kernel_rfl

/-- If false: `&&` answers `true` when one side is `false`, or `false` when both are `true`, when the program names one of them. -/
theorem bothWith_every (a : Bool) :
    run EmittedOperatorsMod.«bothWith(i1)» [flag a] = .ok (flag (a)) := by
  cases a <;> kernel_rfl

/-- If false: `||` answers `false` when one side is `true`, or `true` when both are `false`. -/
theorem either_every (a b : Bool) :
    run EmittedOperatorsMod.«either(i1,i1)» [flag a, flag b] = .ok (flag (a || b)) := by
  cases a <;> cases b <;> kernel_rfl

/-- If false: `||` answers `false` when one side is `true`, or `true` when both are `false`, when the program names one of them. -/
theorem eitherWith_every (a : Bool) :
    run EmittedOperatorsMod.«eitherWith(i1)» [flag a] = .ok (flag (a)) := by
  cases a <;> kernel_rfl

/-- If false: `!` answers the value it was given. -/
theorem opposite_every (a : Bool) :
    run EmittedOperatorsMod.«opposite(i1)» [flag a] = .ok (flag (!a)) := by
  cases a <;> kernel_rfl

/-- If false: `!true` is `true`. -/
theorem oppositeOfTrue_every :
    run EmittedOperatorsMod.«oppositeOfTrue()» [] = .ok (flag false) := by
  kernel_rfl

end EmittedOperators
