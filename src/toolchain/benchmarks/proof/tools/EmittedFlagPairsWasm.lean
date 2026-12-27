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

/-! `==` answers whether the two are the same. -/

/-- If false: `true == true` answers `false`. -/
theorem trueSameAsTrue_every : run EmittedFlagPairsWasmMod.«trueSameAsTrue()» [] = .ok (flag (decide ((true : Bool) = true))) := by
  kernel_rfl

/-- If false: `true == false` answers `true`. -/
theorem trueSameAsFalse_every : run EmittedFlagPairsWasmMod.«trueSameAsFalse()» [] = .ok (flag (decide ((true : Bool) = false))) := by
  kernel_rfl

/-- If false: `false == true` answers `true`. -/
theorem falseSameAsTrue_every : run EmittedFlagPairsWasmMod.«falseSameAsTrue()» [] = .ok (flag (decide ((false : Bool) = true))) := by
  kernel_rfl

/-- If false: `false == false` answers `false`. -/
theorem falseSameAsFalse_every : run EmittedFlagPairsWasmMod.«falseSameAsFalse()» [] = .ok (flag (decide ((false : Bool) = false))) := by
  kernel_rfl

/-! `!=` answers whether the two differ. -/

/-- If false: `true != true` answers `true`. -/
theorem trueOtherThanTrue_every : run EmittedFlagPairsWasmMod.«trueOtherThanTrue()» [] = .ok (flag (decide ((true : Bool) ≠ true))) := by
  kernel_rfl

/-- If false: `true != false` answers `false`. -/
theorem trueOtherThanFalse_every : run EmittedFlagPairsWasmMod.«trueOtherThanFalse()» [] = .ok (flag (decide ((true : Bool) ≠ false))) := by
  kernel_rfl

/-- If false: `false != true` answers `false`. -/
theorem falseOtherThanTrue_every : run EmittedFlagPairsWasmMod.«falseOtherThanTrue()» [] = .ok (flag (decide ((false : Bool) ≠ true))) := by
  kernel_rfl

/-- If false: `false != false` answers `true`. -/
theorem falseOtherThanFalse_every : run EmittedFlagPairsWasmMod.«falseOtherThanFalse()» [] = .ok (flag (decide ((false : Bool) ≠ false))) := by
  kernel_rfl

/-! `&&` answers whether both are `true`. -/

/-- If false: `true && true` answers `false`. -/
theorem trueAndTrue_every : run EmittedFlagPairsWasmMod.«trueAndTrue()» [] = .ok (flag (decide (true = true ∧ true = true))) := by
  kernel_rfl

/-- If false: `true && false` answers `true`. -/
theorem trueAndFalse_every : run EmittedFlagPairsWasmMod.«trueAndFalse()» [] = .ok (flag (decide (true = true ∧ false = true))) := by
  kernel_rfl

/-- If false: `false && true` answers `true`. -/
theorem falseAndTrue_every : run EmittedFlagPairsWasmMod.«falseAndTrue()» [] = .ok (flag (decide (false = true ∧ true = true))) := by
  kernel_rfl

/-- If false: `false && false` answers `true`. -/
theorem falseAndFalse_every : run EmittedFlagPairsWasmMod.«falseAndFalse()» [] = .ok (flag (decide (false = true ∧ false = true))) := by
  kernel_rfl

/-! `||` answers whether at least one is `true`. -/

/-- If false: `true || true` answers `false`. -/
theorem trueOrTrue_every : run EmittedFlagPairsWasmMod.«trueOrTrue()» [] = .ok (flag (decide (true = true ∨ true = true))) := by
  kernel_rfl

/-- If false: `true || false` answers `false`. -/
theorem trueOrFalse_every : run EmittedFlagPairsWasmMod.«trueOrFalse()» [] = .ok (flag (decide (true = true ∨ false = true))) := by
  kernel_rfl

/-- If false: `false || true` answers `false`. -/
theorem falseOrTrue_every : run EmittedFlagPairsWasmMod.«falseOrTrue()» [] = .ok (flag (decide (false = true ∨ true = true))) := by
  kernel_rfl

/-- If false: `false || false` answers `true`. -/
theorem falseOrFalse_every : run EmittedFlagPairsWasmMod.«falseOrFalse()» [] = .ok (flag (decide (false = true ∨ false = true))) := by
  kernel_rfl

end EmittedFlagPairsWasm
