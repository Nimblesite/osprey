/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-OPERATORS] For every truth value, the code the compiler emits for wasm32 for each operator of `bool` answers what the
   operator means when the program names the other operand. `bool` has two constants, and both stand here on either side.

   Each function of `src/osprey/examples/proof/safety/flag_constants.osp` is one operator and nothing else, and
   `scripts/proof/ir-features.txt` ties it to that operator. The rest of the note in `EmittedOperators.lean` holds here too:
   what the IR is, what the theorems are not about, and what is trusted. -/
import LlvmSubset
import EmittedFlagConstantsWasmMod

namespace EmittedFlagConstantsWasm
open LlvmSubset

/-- What the emitted function `index` answers to these arguments. -/
def run := runLeaf EmittedFlagConstantsWasmMod.module

/-- If false: `==` with a constant calls two different truth values the same, or one different from itself, on whichever side the constant stands. -/
theorem equal_every (a : Bool) :
    run EmittedFlagConstantsWasmMod.«sameAsTrue(i1)» [flag a] = .ok (flag (a == true)) ∧
    run EmittedFlagConstantsWasmMod.«sameAsFalse(i1)» [flag a] = .ok (flag (a == false)) ∧
    run EmittedFlagConstantsWasmMod.«trueSameAs(i1)» [flag a] = .ok (flag (true == a)) ∧
    run EmittedFlagConstantsWasmMod.«falseSameAs(i1)» [flag a] = .ok (flag (false == a)) := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> cases a <;> kernel_rfl

/-- If false: `!=` with a constant misses that two truth values differ, or sees a difference where there is none. -/
theorem unequal_every (a : Bool) :
    run EmittedFlagConstantsWasmMod.«otherThanTrue(i1)» [flag a] = .ok (flag (a != true)) ∧
    run EmittedFlagConstantsWasmMod.«otherThanFalse(i1)» [flag a] = .ok (flag (a != false)) ∧
    run EmittedFlagConstantsWasmMod.«trueOtherThan(i1)» [flag a] = .ok (flag (true != a)) ∧
    run EmittedFlagConstantsWasmMod.«falseOtherThan(i1)» [flag a] = .ok (flag (false != a)) := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> cases a <;> kernel_rfl

/-- If false: `&&` with a constant answers `true` when one side is `false`, or `false` when both are `true`. -/
theorem and_every (a : Bool) :
    run EmittedFlagConstantsWasmMod.«andTrue(i1)» [flag a] = .ok (flag (a && true)) ∧
    run EmittedFlagConstantsWasmMod.«andFalse(i1)» [flag a] = .ok (flag (a && false)) ∧
    run EmittedFlagConstantsWasmMod.«trueAnd(i1)» [flag a] = .ok (flag (true && a)) ∧
    run EmittedFlagConstantsWasmMod.«falseAnd(i1)» [flag a] = .ok (flag (false && a)) := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> cases a <;> kernel_rfl

/-- If false: `||` with a constant answers `false` when one side is `true`, or `true` when both are `false`. -/
theorem or_every (a : Bool) :
    run EmittedFlagConstantsWasmMod.«orTrue(i1)» [flag a] = .ok (flag (a || true)) ∧
    run EmittedFlagConstantsWasmMod.«orFalse(i1)» [flag a] = .ok (flag (a || false)) ∧
    run EmittedFlagConstantsWasmMod.«trueOr(i1)» [flag a] = .ok (flag (true || a)) ∧
    run EmittedFlagConstantsWasmMod.«falseOr(i1)» [flag a] = .ok (flag (false || a)) := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> cases a <;> kernel_rfl

/-- If false: `!` answers the value it was given. -/
theorem not_every : run EmittedFlagConstantsWasmMod.«notTrue()» [] = .ok (flag false) ∧ run EmittedFlagConstantsWasmMod.«notFalse()» [] = .ok (flag true) := by
  exact ⟨by kernel_rfl, by kernel_rfl⟩

end EmittedFlagConstantsWasm
