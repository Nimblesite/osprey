/-!
[CORRECT-BY-CONSTRUCTION] [MATH-CODE-TREE] [MULTI-DECL] [MULTI-DEFERRED] [MULTI-AXIS-STATIC] Which modifiers an effect
operation may be declared with, and what is wrong with a declaration that may not. `build.rs` compiles this file into the
module that `signature.rs` holds, and `EffectOperation::modifier_errors` asks it for every declared operation;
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

/-- The rule that `written` breaks wherever it stands. -/
def ruled (written : Written) : List Defect :=
  match written with
  | .many => [.many]
  | _ => []

/-- The rule that `control` or a multiplicity breaks where it stands. -/
def placed (mode : Mode) (written : Written) (compileTime : Bool) : List Defect :=
  match mode with
  | .control => if compileTime then [.staticControl] else []
  | .value => match written with
    | .nothing => []
    | _ => [.valueTimes]

/-- Every rule that an operation breaks, each once, with what is `written` on it, whether or not its effect is answered at
    compile time. -/
def brokenRules (mode : Mode) (written : Written) (replayable compileTime : Bool) : List Defect :=
  if replayable then ruled written ++ [.replayable] ++ placed mode written compileTime
  else ruled written ++ placed mode written compileTime

end ast.ModifierRules
