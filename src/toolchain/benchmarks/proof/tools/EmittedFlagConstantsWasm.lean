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

/-- If false: `a == true` calls two different truth values the same, or one different from itself. -/
theorem sameAsTrue_every (a : Bool) : run EmittedFlagConstantsWasmMod.«sameAsTrue(i1)» [flag a] = .ok (flag (a == true)) := by
  cases a <;> kernel_rfl

/-- If false: `a == false` calls two different truth values the same, or one different from itself. -/
theorem sameAsFalse_every (a : Bool) : run EmittedFlagConstantsWasmMod.«sameAsFalse(i1)» [flag a] = .ok (flag (a == false)) := by
  cases a <;> kernel_rfl

/-- If false: `true == a` calls two different truth values the same, or one different from itself. -/
theorem trueSameAs_every (a : Bool) : run EmittedFlagConstantsWasmMod.«trueSameAs(i1)» [flag a] = .ok (flag (true == a)) := by
  cases a <;> kernel_rfl

/-- If false: `false == a` calls two different truth values the same, or one different from itself. -/
theorem falseSameAs_every (a : Bool) : run EmittedFlagConstantsWasmMod.«falseSameAs(i1)» [flag a] = .ok (flag (false == a)) := by
  cases a <;> kernel_rfl

/-- If false: `a != true` misses that two truth values differ, or sees a difference where there is none. -/
theorem otherThanTrue_every (a : Bool) : run EmittedFlagConstantsWasmMod.«otherThanTrue(i1)» [flag a] = .ok (flag (a != true)) := by
  cases a <;> kernel_rfl

/-- If false: `a != false` misses that two truth values differ, or sees a difference where there is none. -/
theorem otherThanFalse_every (a : Bool) : run EmittedFlagConstantsWasmMod.«otherThanFalse(i1)» [flag a] = .ok (flag (a != false)) := by
  cases a <;> kernel_rfl

/-- If false: `true != a` misses that two truth values differ, or sees a difference where there is none. -/
theorem trueOtherThan_every (a : Bool) : run EmittedFlagConstantsWasmMod.«trueOtherThan(i1)» [flag a] = .ok (flag (true != a)) := by
  cases a <;> kernel_rfl

/-- If false: `false != a` misses that two truth values differ, or sees a difference where there is none. -/
theorem falseOtherThan_every (a : Bool) : run EmittedFlagConstantsWasmMod.«falseOtherThan(i1)» [flag a] = .ok (flag (false != a)) := by
  cases a <;> kernel_rfl

/-- If false: `a && true` answers `true` when one side is `false`, or `false` when both are `true`. -/
theorem andTrue_every (a : Bool) : run EmittedFlagConstantsWasmMod.«andTrue(i1)» [flag a] = .ok (flag (a && true)) := by
  cases a <;> kernel_rfl

/-- If false: `a && false` answers `true` when one side is `false`, or `false` when both are `true`. -/
theorem andFalse_every (a : Bool) : run EmittedFlagConstantsWasmMod.«andFalse(i1)» [flag a] = .ok (flag (a && false)) := by
  cases a <;> kernel_rfl

/-- If false: `true && a` answers `true` when one side is `false`, or `false` when both are `true`. -/
theorem trueAnd_every (a : Bool) : run EmittedFlagConstantsWasmMod.«trueAnd(i1)» [flag a] = .ok (flag (true && a)) := by
  cases a <;> kernel_rfl

/-- If false: `false && a` answers `true` when one side is `false`, or `false` when both are `true`. -/
theorem falseAnd_every (a : Bool) : run EmittedFlagConstantsWasmMod.«falseAnd(i1)» [flag a] = .ok (flag (false && a)) := by
  cases a <;> kernel_rfl

/-- If false: `a || true` answers `false` when one side is `true`, or `true` when both are `false`. -/
theorem orTrue_every (a : Bool) : run EmittedFlagConstantsWasmMod.«orTrue(i1)» [flag a] = .ok (flag (a || true)) := by
  cases a <;> kernel_rfl

/-- If false: `a || false` answers `false` when one side is `true`, or `true` when both are `false`. -/
theorem orFalse_every (a : Bool) : run EmittedFlagConstantsWasmMod.«orFalse(i1)» [flag a] = .ok (flag (a || false)) := by
  cases a <;> kernel_rfl

/-- If false: `true || a` answers `false` when one side is `true`, or `true` when both are `false`. -/
theorem trueOr_every (a : Bool) : run EmittedFlagConstantsWasmMod.«trueOr(i1)» [flag a] = .ok (flag (true || a)) := by
  cases a <;> kernel_rfl

/-- If false: `false || a` answers `false` when one side is `true`, or `true` when both are `false`. -/
theorem falseOr_every (a : Bool) : run EmittedFlagConstantsWasmMod.«falseOr(i1)» [flag a] = .ok (flag (false || a)) := by
  cases a <;> kernel_rfl

/-- If false: `!true` answers the value it was given. -/
theorem notTrue_every : run EmittedFlagConstantsWasmMod.«notTrue()» [] = .ok (flag (!true)) := by
  kernel_rfl

/-- If false: `!false` answers the value it was given. -/
theorem notFalse_every : run EmittedFlagConstantsWasmMod.«notFalse()» [] = .ok (flag (!false)) := by
  kernel_rfl

end EmittedFlagConstantsWasm
