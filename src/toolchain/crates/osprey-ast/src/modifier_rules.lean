/-!
[CORRECT-BY-CONSTRUCTION] [MATH-CODE-TREE] [MULTI-DECL] [MULTI-DEFERRED] [MULTI-AXIS-STATIC] Which modifiers an effect
operation may be declared with, and what is wrong with a declaration that may not. `build.rs` compiles this file into the
module that `signature.rs` holds, and `EffectOperation::modifier_error` asks it for every declared operation;
`src/toolchain/benchmarks/proof/tools/ModifierRulesProofs.lean` is about this definition.
-/

namespace ast.ModifierRules

/-- Whether the operation is a plain one, whose arm returns its answer, or is declared `control`. -/
inductive Mode where
  /-- Its arm returns the answer. -/
  | value
  /-- Its arm gets the continuation. -/
  | control

/-- The multiplicity that is written on an operation. -/
inductive Written where
  /-- None. -/
  | nothing
  /-- `abort`. -/
  | abort
  /-- `once`. -/
  | once
  /-- `many`. -/
  | many

/-- What is wrong with a declaration. -/
inductive Defect where
  /-- It is declared `many`. -/
  | many
  /-- It is marked `replayable`. -/
  | replayable
  /-- It is a `control` operation of an effect that is answered at compile time. -/
  | staticControl
  /-- It is a value operation with a multiplicity. -/
  | valueTimes

/-- The first rule that an operation breaks, if any, with what is `written` on it, whether or not its effect is answered at
    compile time. -/
def modifierDefect (mode : Mode) (written : Written) (replayable compileTime : Bool) : Option Defect :=
  match written with
  | .many => some .many
  | _ => if replayable then some .replayable else match mode with
    | .control => if compileTime then some .staticControl else none
    | .value => match written with
      | .nothing => none
      | _ => some .valueTimes

end ast.ModifierRules
