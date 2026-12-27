/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-OPERATORS] The code the compiler emits for each operator of `bool` when the program names both operands. `bool` has two
   constants, so there are four pairs, and all of them stand here. The compiler emits other code for these than for one
   constant beside a variable: a compiler that gets only these wrong passes every theorem about the other forms.

   Each function of `src/osprey/examples/proof/safety/flag_pairs.osp` is one operator and nothing else. The rest of the note
   in `EmittedOperators.lean` holds here too: what the IR is, what the theorems are not about, and what is trusted. -/
import LlvmSubset
import EmittedFlagPairsMod

namespace EmittedFlagPairs
open LlvmSubset

/-- What the emitted function `index` answers to these arguments. -/
def run := runLeaf EmittedFlagPairsMod.module

/-! `==` answers whether the two are the same. -/

/-- If false: `true == true` answers `false`. -/
theorem trueSameAsTrue_every : run EmittedFlagPairsMod.«trueSameAsTrue()» [] = .ok (flag (decide ((true : Bool) = true))) := by
  kernel_rfl

/-- If false: `true == false` answers `true`. -/
theorem trueSameAsFalse_every : run EmittedFlagPairsMod.«trueSameAsFalse()» [] = .ok (flag (decide ((true : Bool) = false))) := by
  kernel_rfl

/-- If false: `false == true` answers `true`. -/
theorem falseSameAsTrue_every : run EmittedFlagPairsMod.«falseSameAsTrue()» [] = .ok (flag (decide ((false : Bool) = true))) := by
  kernel_rfl

/-- If false: `false == false` answers `false`. -/
theorem falseSameAsFalse_every : run EmittedFlagPairsMod.«falseSameAsFalse()» [] = .ok (flag (decide ((false : Bool) = false))) := by
  kernel_rfl

/-! `!=` answers whether the two differ. -/

/-- If false: `true != true` answers `true`. -/
theorem trueOtherThanTrue_every : run EmittedFlagPairsMod.«trueOtherThanTrue()» [] = .ok (flag (decide ((true : Bool) ≠ true))) := by
  kernel_rfl

/-- If false: `true != false` answers `false`. -/
theorem trueOtherThanFalse_every : run EmittedFlagPairsMod.«trueOtherThanFalse()» [] = .ok (flag (decide ((true : Bool) ≠ false))) := by
  kernel_rfl

/-- If false: `false != true` answers `false`. -/
theorem falseOtherThanTrue_every : run EmittedFlagPairsMod.«falseOtherThanTrue()» [] = .ok (flag (decide ((false : Bool) ≠ true))) := by
  kernel_rfl

/-- If false: `false != false` answers `true`. -/
theorem falseOtherThanFalse_every : run EmittedFlagPairsMod.«falseOtherThanFalse()» [] = .ok (flag (decide ((false : Bool) ≠ false))) := by
  kernel_rfl

/-! `&&` answers whether both are `true`. -/

/-- If false: `true && true` answers `false`. -/
theorem trueAndTrue_every : run EmittedFlagPairsMod.«trueAndTrue()» [] = .ok (flag (decide (true = true ∧ true = true))) := by
  kernel_rfl

/-- If false: `true && false` answers `true`. -/
theorem trueAndFalse_every : run EmittedFlagPairsMod.«trueAndFalse()» [] = .ok (flag (decide (true = true ∧ false = true))) := by
  kernel_rfl

/-- If false: `false && true` answers `true`. -/
theorem falseAndTrue_every : run EmittedFlagPairsMod.«falseAndTrue()» [] = .ok (flag (decide (false = true ∧ true = true))) := by
  kernel_rfl

/-- If false: `false && false` answers `true`. -/
theorem falseAndFalse_every : run EmittedFlagPairsMod.«falseAndFalse()» [] = .ok (flag (decide (false = true ∧ false = true))) := by
  kernel_rfl

/-! `||` answers whether at least one is `true`. -/

/-- If false: `true || true` answers `false`. -/
theorem trueOrTrue_every : run EmittedFlagPairsMod.«trueOrTrue()» [] = .ok (flag (decide (true = true ∨ true = true))) := by
  kernel_rfl

/-- If false: `true || false` answers `false`. -/
theorem trueOrFalse_every : run EmittedFlagPairsMod.«trueOrFalse()» [] = .ok (flag (decide (true = true ∨ false = true))) := by
  kernel_rfl

/-- If false: `false || true` answers `false`. -/
theorem falseOrTrue_every : run EmittedFlagPairsMod.«falseOrTrue()» [] = .ok (flag (decide (false = true ∨ true = true))) := by
  kernel_rfl

/-- If false: `false || false` answers `true`. -/
theorem falseOrFalse_every : run EmittedFlagPairsMod.«falseOrFalse()» [] = .ok (flag (decide (false = true ∨ false = true))) := by
  kernel_rfl

end EmittedFlagPairs
