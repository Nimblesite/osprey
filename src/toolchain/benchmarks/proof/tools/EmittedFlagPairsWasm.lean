/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-OPERATORS] The code the compiler emits for wasm32 for each operator of `bool` when the program names both operands. `bool` has two
   constants, so there are four pairs, and all of them stand here. The compiler emits other code for these than for one
   constant beside a variable: a compiler that gets only these wrong passes every theorem about the other forms.

   Each function of `src/osprey/examples/proof/safety/flag_pairs.osp` is one operator and nothing else. The rest of the note
   in `EmittedOperators.lean` holds here too: what the IR is, what the theorems are not about, and what is trusted. -/
import LlvmSubset
import EmittedFlagPairsWasmMod

namespace EmittedFlagPairsWasm
open LlvmSubset

/-- What the emitted function `index` answers to these arguments. -/
def run := runLeaf EmittedFlagPairsWasmMod.module

/-- If false: `==` of two constants says that one differs from itself, or that `true` and `false` are the same. -/
theorem equal_every :
    run EmittedFlagPairsWasmMod.«trueSameAsTrue()» [] = .ok (flag true) ∧
    run EmittedFlagPairsWasmMod.«trueSameAsFalse()» [] = .ok (flag false) ∧
    run EmittedFlagPairsWasmMod.«falseSameAsTrue()» [] = .ok (flag false) ∧
    run EmittedFlagPairsWasmMod.«falseSameAsFalse()» [] = .ok (flag true) := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-- If false: `!=` of two constants says that one differs from itself, or that `true` and `false` do not differ. -/
theorem unequal_every :
    run EmittedFlagPairsWasmMod.«trueOtherThanTrue()» [] = .ok (flag false) ∧
    run EmittedFlagPairsWasmMod.«trueOtherThanFalse()» [] = .ok (flag true) ∧
    run EmittedFlagPairsWasmMod.«falseOtherThanTrue()» [] = .ok (flag true) ∧
    run EmittedFlagPairsWasmMod.«falseOtherThanFalse()» [] = .ok (flag false) := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-- If false: `&&` of two constants answers `true` when one of them is `false`, or `false` when both are `true`. -/
theorem and_every :
    run EmittedFlagPairsWasmMod.«trueAndTrue()» [] = .ok (flag true) ∧
    run EmittedFlagPairsWasmMod.«trueAndFalse()» [] = .ok (flag false) ∧
    run EmittedFlagPairsWasmMod.«falseAndTrue()» [] = .ok (flag false) ∧
    run EmittedFlagPairsWasmMod.«falseAndFalse()» [] = .ok (flag false) := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-- If false: `||` of two constants answers `false` when one of them is `true`, or `true` when both are `false`. -/
theorem or_every :
    run EmittedFlagPairsWasmMod.«trueOrTrue()» [] = .ok (flag true) ∧
    run EmittedFlagPairsWasmMod.«trueOrFalse()» [] = .ok (flag true) ∧
    run EmittedFlagPairsWasmMod.«falseOrTrue()» [] = .ok (flag true) ∧
    run EmittedFlagPairsWasmMod.«falseOrFalse()» [] = .ok (flag false) := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> kernel_rfl

end EmittedFlagPairsWasm
