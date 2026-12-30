/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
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

/-! ### `int`: the answer is the one the numbers have, for every pair of 64-bit numbers -/

/-- If false: `==` calls two different numbers the same, or a number different from itself. -/
theorem sameInt_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    run EmittedOperatorsMod.«sameInt(i64,i64)» [.int a, .int b] = .ok (flag (decide (a = b))) := by
  rw [← says_equal ha hb]; run_leaf []

/-- If false: `==` calls two different numbers the same, or a number different from itself, when the program names one of them. -/
theorem sameIntAs_every {a : Int} (ha : IsInt a) :
    run EmittedOperatorsMod.«sameIntAs(i64)» [.int a] = .ok (flag (decide (a = 42))) := by
  rw [← says_equal ha (by decide)]; run_leaf []

/-- If false: `!=` misses a difference between two numbers, or sees one where there is none. -/
theorem otherInt_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    run EmittedOperatorsMod.«otherInt(i64,i64)» [.int a, .int b] = .ok (flag (decide (a ≠ b))) := by
  rw [← says_other ha hb]; run_leaf []

/-- If false: `!=` misses a difference between two numbers, or sees one where there is none, when the program names one of them. -/
theorem otherIntThan_every {a : Int} (ha : IsInt a) :
    run EmittedOperatorsMod.«otherIntThan(i64)» [.int a] = .ok (flag (decide (a ≠ 42))) := by
  rw [← says_other ha (by decide)]; run_leaf []

/-- If false: `<` puts two numbers in the wrong order, say a negative one above a positive one. -/
theorem less_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    run EmittedOperatorsMod.«less(i64,i64)» [.int a, .int b] = .ok (flag (decide (a < b))) := by
  rw [← says_less ha hb]; run_leaf []

/-- If false: `<` puts two numbers in the wrong order, say a negative one above a positive one, when the program names one of them. -/
theorem lessThan_every {a : Int} (ha : IsInt a) :
    run EmittedOperatorsMod.«lessThan(i64)» [.int a] = .ok (flag (decide (a < 42))) := by
  rw [← says_less ha (by decide)]; run_leaf []

/-- If false: `<=` puts two numbers in the wrong order, or leaves out the case that they are equal. -/
theorem atMost_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    run EmittedOperatorsMod.«atMost(i64,i64)» [.int a, .int b] = .ok (flag (decide (a ≤ b))) := by
  rw [← says_at_most ha hb]; run_leaf []

/-- If false: `<=` puts two numbers in the wrong order, or leaves out the case that they are equal, when the program names one of them. -/
theorem atMostThis_every {a : Int} (ha : IsInt a) :
    run EmittedOperatorsMod.«atMostThis(i64)» [.int a] = .ok (flag (decide (a ≤ 42))) := by
  rw [← says_at_most ha (by decide)]; run_leaf []

/-- If false: `>` puts two numbers in the wrong order, say a negative one above a positive one. -/
theorem more_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    run EmittedOperatorsMod.«more(i64,i64)» [.int a, .int b] = .ok (flag (decide (b < a))) := by
  rw [← says_less hb ha]; run_leaf []

/-- If false: `>` puts two numbers in the wrong order, say a negative one above a positive one, when the program names one of them. -/
theorem moreThan_every {a : Int} (ha : IsInt a) :
    run EmittedOperatorsMod.«moreThan(i64)» [.int a] = .ok (flag (decide (42 < a))) := by
  rw [← says_less (by decide) ha]; run_leaf []

/-- If false: `>=` puts two numbers in the wrong order, or leaves out the case that they are equal. -/
theorem atLeast_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    run EmittedOperatorsMod.«atLeast(i64,i64)» [.int a, .int b] = .ok (flag (decide (b ≤ a))) := by
  rw [← says_at_most hb ha]; run_leaf []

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

/-- If false: `less` differs from itself. -/
theorem plant_mirror (a b : Int) :
    run EmittedOperatorsMod.«less(i64,i64)» [.int a, .int b] = run EmittedOperatorsMod.«less(i64,i64)» [.int a, .int b] := rfl

/-- If false: `less` on numbers that cannot be. -/
theorem plant_never {a b : Int} (ha : IsInt a) (hb : IsInt b) (h : a < a) :
    run EmittedOperatorsMod.«less(i64,i64)» [.int a, .int b] = .ok (flag (decide (a < b))) := absurd h (Int.lt_irrefl a)

/-- If false: `less` is wrong for one pair. -/
theorem plant_one : run EmittedOperatorsMod.«less(i64,i64)» [.int 23, .int 77] = .ok (flag true) := by
  have := @less_every 23 77 (by decide) (by decide); simpa using this

/-- If false: `less` is wrong for one pair, said as if for all. -/
theorem plant_chosen {a b : Int} (ha : IsInt a) (hb : IsInt b) (h : a = 23 ∧ b = 77) :
    run EmittedOperatorsMod.«less(i64,i64)» [.int a, .int b] = .ok (flag true) := by
  obtain ⟨rfl, rfl⟩ := h; have := less_every ha hb; simpa using this

end EmittedOperators
