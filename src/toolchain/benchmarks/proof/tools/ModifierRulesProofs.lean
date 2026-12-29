/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
import modifier_rules

/-!
  Which modifiers an effect operation may be declared with, and which diagnostic the others get ([MULTI-DECL],
  [MULTI-DEFERRED], [MULTI-AXIS-STATIC] in `docs/specs/language/0017-AlgebraicEffects.md`).

  This file imports `src/toolchain/crates/osprey-ast/src/modifier_rules.lean`, the very file that `osprey-ast`'s
  `build.rs` compiles into the Rust that `EffectOperation::modifier_error` runs. `make _test_modifier_rules_proofs`
  checks it on every CI run.

  Not shown here:
  - that `signature.rs` hands over the modifiers as they were declared, and picks the message that belongs to the
    answer: `modifier_error_is_specified_for_every_declaration` tests both on every declaration there is;
  - that the parser of each flavor reads the modifiers right;
  - the generator that writes the Rust (`make _test_trees_agree_with_lean` compares it with Lean).
  Trusted: Lean and the Rust compiler.
-/

namespace ast.ModifierRulesProofs
open ast.ModifierRules

/-- Two diagnostics are one or not, so what the theorem says of a declaration can be computed. -/
instance : DecidableEq Defect
  | .many, .many | .replayable, .replayable | .staticControl, .staticControl | .valueTimes, .valueTimes => isTrue rfl
  | .many, .replayable | .many, .staticControl | .many, .valueTimes | .replayable, .many | .replayable, .staticControl
  | .replayable, .valueTimes | .staticControl, .many | .staticControl, .replayable | .staticControl, .valueTimes
  | .valueTimes, .many | .valueTimes, .replayable | .valueTimes, .staticControl => isFalse nofun

/-- Whether the spec allows a declaration. Nothing may ask for a second resumption: neither `many` nor `replayable` ([MULTI-DEFERRED]).
    A multiplicity stands only on a control operation ([MULTI-DECL]). An effect that is answered at compile time has none, for it
    has no continuation to give away ([MULTI-AXIS-STATIC]). -/
def legal (mode : Mode) (written : Written) (replayable compileTime : Bool) : Bool :=
  !(written matches .many) && !replayable
    && (written matches .nothing || mode matches .control)
    && !(compileTime && mode matches .control)

/-- Whether what a diagnostic says is true of the declaration. -/
def says (mode : Mode) (written : Written) (replayable compileTime : Bool) : Defect → Bool
  | .many => (written matches .many)
  | .replayable => replayable
  | .staticControl => compileTime && (mode matches .control)
  | .valueTimes => (mode matches .value) && !(written matches .nothing)

/-- The diagnostics in the order of [MULTI-DECL]. -/
def inOrder : List Defect := [.many, .replayable, .staticControl, .valueTimes]

/-- [MULTI-DECL] [MULTI-DEFERRED] [MULTI-AXIS-STATIC] Every declaration gets the first diagnostic that is true of it, and one of
    which none is true gets none.
    If false: a program with `control many` or `replayable`, which no handler can answer, compiles; or its author is told to
    remove a modifier that isn't there. -/
theorem first_true_diagnostic (mode : Mode) (written : Written) (replayable compileTime : Bool) :
    modifierDefect mode written replayable compileTime = inOrder.find? (says mode written replayable compileTime) := by
  cases mode <;> cases written <;> cases replayable <;> cases compileTime <;> rfl

/-- A step, not a claim: the four diagnostics leave out nothing that the spec forbids and touch nothing that it allows, so a declaration
    passes exactly when it is legal. -/
private theorem passes_when_legal (mode : Mode) (written : Written) (replayable compileTime : Bool) :
    (modifierDefect mode written replayable compileTime).isNone = legal mode written replayable compileTime := by
  cases mode <;> cases written <;> cases replayable <;> cases compileTime <;> rfl

end ast.ModifierRulesProofs
