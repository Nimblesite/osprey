/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when a break changes its answer for an ordinary number, and this rule takes only
   modifiers and flags ([PROOF-GUARD-SIGNED]). -/
import modifier_rules

/-!
  Which modifiers an effect operation may be declared with, and which diagnostics the others get ([MULTI-DECL],
  [MULTI-DEFERRED], [MULTI-AXIS-STATIC] in `docs/specs/language/0017-AlgebraicEffects.md`).

  This file imports `src/toolchain/crates/osprey-ast/src/modifier_rules.lean`, the very file that `osprey-ast`'s
  `build.rs` compiles into the Rust that `EffectOperation::modifier_errors` runs. `make _test_modifier_rules_proofs`
  checks it on every CI run.

  Not shown here:
  - that `signature.rs` hands over the modifiers as they were declared, and picks the messages that belong to the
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

/-- Whether what a diagnostic says is true of the declaration. Nothing may ask for a second resumption: neither `many` nor `replayable`
    ([MULTI-DEFERRED]). An effect that is answered at compile time has no `control`, for it has no continuation to give away
    ([MULTI-AXIS-STATIC]). A multiplicity stands only on a control operation ([MULTI-DECL]). -/
def says (mode : Mode) (written : Written) (replayable compileTime : Bool) : Defect → Bool
  | .many => (written matches .many)
  | .replayable => replayable
  | .staticControl => compileTime && (mode matches .control)
  | .valueTimes => (mode matches .value) && !(written matches .nothing)

/-- [MULTI-DECL] [MULTI-DEFERRED] [MULTI-AXIS-STATIC] A declaration gets every diagnostic that is true of it, once, and no other. They come
    in the order in which [MULTI-DECL] lists the rules, so that the same program always prints the same text.
    If false: a program with `control many` or `replayable`, which no handler can answer, compiles; or its author is told to
    remove a modifier that isn't there, or finds the second mistake only after mending the first. -/
theorem every_broken_rule (mode : Mode) (written : Written) (replayable compileTime : Bool) :
    brokenRules mode written replayable compileTime
      = [.many, .replayable, .staticControl, .valueTimes].filter (says mode written replayable compileTime) := by
  cases mode <;> cases written <;> cases replayable <;> cases compileTime <;> rfl

end ast.ModifierRulesProofs
