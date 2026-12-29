/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-OPERATORS] For every pair of values, the code the compiler emits for each comparison of `int` and each operator of
   `bool` answers what the operator means, on variables.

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
theorem sameInt_every (a b : Int64) :
    run EmittedOperatorsMod.«sameInt(i64,i64)» [.int a.toInt, .int b.toInt] = .ok (flag (decide (a.toInt = b.toInt))) := by
  rw [← says_equal (int64_is_int a) (int64_is_int b)]; run_leaf []

/-- If false: `!=` misses a difference between two numbers, or sees one where there is none. -/
theorem otherInt_every (a b : Int64) :
    run EmittedOperatorsMod.«otherInt(i64,i64)» [.int a.toInt, .int b.toInt] = .ok (flag (decide (a.toInt ≠ b.toInt))) := by
  rw [← says_other (int64_is_int a) (int64_is_int b)]; run_leaf []

/-- If false: `<` puts two numbers in the wrong order, say a negative one above a positive one. -/
theorem less_every (a b : Int64) :
    run EmittedOperatorsMod.«less(i64,i64)» [.int a.toInt, .int b.toInt] = .ok (flag (decide (a.toInt < b.toInt))) := by
  rw [← says_less (int64_is_int a) (int64_is_int b)]; run_leaf []

/-- If false: `<=` puts two numbers in the wrong order, or leaves out the case that they are equal. -/
theorem atMost_every (a b : Int64) :
    run EmittedOperatorsMod.«atMost(i64,i64)» [.int a.toInt, .int b.toInt] = .ok (flag (decide (a.toInt ≤ b.toInt))) := by
  rw [← says_at_most (int64_is_int a) (int64_is_int b)]; run_leaf []

/-- If false: `>` puts two numbers in the wrong order, say a negative one above a positive one. -/
theorem more_every (a b : Int64) :
    run EmittedOperatorsMod.«more(i64,i64)» [.int a.toInt, .int b.toInt] = .ok (flag (decide (b.toInt < a.toInt))) := by
  rw [← says_less (int64_is_int b) (int64_is_int a)]; run_leaf []

/-- If false: `>=` puts two numbers in the wrong order, or leaves out the case that they are equal. -/
theorem atLeast_every (a b : Int64) :
    run EmittedOperatorsMod.«atLeast(i64,i64)» [.int a.toInt, .int b.toInt] = .ok (flag (decide (b.toInt ≤ a.toInt))) := by
  rw [← says_at_most (int64_is_int b) (int64_is_int a)]; run_leaf []

/-! ### `bool` -/

/-- If false: `==` answers wrongly for two truth values. -/
theorem sameBool_every (a b : Bool) :
    run EmittedOperatorsMod.«sameBool(i1,i1)» [flag a, flag b] = .ok (flag (a == b)) := by
  cases a <;> cases b <;> kernel_rfl

/-- If false: `!=` answers wrongly for two truth values. -/
theorem otherBool_every (a b : Bool) :
    run EmittedOperatorsMod.«otherBool(i1,i1)» [flag a, flag b] = .ok (flag (a != b)) := by
  cases a <;> cases b <;> kernel_rfl

/-- If false: `&&` answers `true` when one side is `false`, or `false` when both are `true`. -/
theorem both_every (a b : Bool) :
    run EmittedOperatorsMod.«both(i1,i1)» [flag a, flag b] = .ok (flag (a && b)) := by
  cases a <;> cases b <;> kernel_rfl

/-- If false: `||` answers `false` when one side is `true`, or `true` when both are `false`. -/
theorem either_every (a b : Bool) :
    run EmittedOperatorsMod.«either(i1,i1)» [flag a, flag b] = .ok (flag (a || b)) := by
  cases a <;> cases b <;> kernel_rfl

/-- If false: `!` answers the value it was given. -/
theorem opposite_every (a : Bool) :
    run EmittedOperatorsMod.«opposite(i1)» [flag a] = .ok (flag (!a)) := by
  cases a <;> kernel_rfl

end EmittedOperators
