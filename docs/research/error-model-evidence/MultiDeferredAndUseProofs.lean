/- [MULTI-DEFERRED] [BLOCK-USE] [FLAVOR-ML-USE] [BLOCK-USE-REJECT] [EFFECTS-WORKFLOW]
   Osprey-kernel-checked proofs (`axioms: none`) for:
   1. Multishot deferral (`many` and `replayable` rejected in every flavor; bare
      `control` valid and identical to `control once`; `control abort` active on
      every target; `many` remains legal as an ordinary identifier/op name).
   2. Existing `use` lowering (`use <- h()`, `use <- breaker(policy)`,
      `use x <- f(a, b)`): zero new AST node, call-RHS requirement (rejecting bare
      `use <- outer`), Default/ML parity, left-to-right argument order, exact-once
      cleanup on normal return, `Arith` fault, and unrelated abort.
   3. Handler-owned `mut` discipline ([EFFECTS-HANDLER-STATE]): assignment legal
      only in handler arms, rejecting ordinary-statement mutation.

   Every proof uses only `rfl`, `cases`, `injection`, `rw`, or structural induction.
-/

namespace MultiDeferredAndUse

inductive Res (T E : Type) where
  | success : T → Res T E
  | failure : E → Res T E

/-! ## 1. [MULTI-DEFERRED] Continuation surface across all five flavors -/

inductive Flavor where
  | default | ml | python | typescript | dart

inductive SurfaceOpModifier where
  | none
  | controlBare
  | controlOnce
  | controlAbort
  | controlMany
  | replayableValue
  | replayableControl

inductive ActiveOpMode where
  | value | controlOnce | controlAbort

inductive OpDeclError where
  | multishotDeferred | replayableDeferred

def checkOpDecl (_fl : Flavor) : SurfaceOpModifier → Res ActiveOpMode OpDeclError
  | .none => .success .value
  | .controlBare => .success .controlOnce
  | .controlOnce => .success .controlOnce
  | .controlAbort => .success .controlAbort
  | .controlMany => .failure .multishotDeferred
  | .replayableValue => .failure .replayableDeferred
  | .replayableControl => .failure .replayableDeferred

theorem control_many_rejected_every_flavor (fl : Flavor) :
    checkOpDecl fl .controlMany = .failure .multishotDeferred := by
  cases fl <;> rfl

theorem replayable_rejected_every_flavor (fl : Flavor) :
    checkOpDecl fl .replayableValue = .failure .replayableDeferred ∧
    checkOpDecl fl .replayableControl = .failure .replayableDeferred := by
  cases fl <;> exact ⟨rfl, rfl⟩

theorem bare_control_equals_control_once (fl : Flavor) :
    checkOpDecl fl .controlBare = checkOpDecl fl .controlOnce := by
  cases fl <;> rfl

theorem bare_control_is_single_shot (fl : Flavor) :
    checkOpDecl fl .controlBare = .success .controlOnce := by
  cases fl <;> rfl

theorem control_abort_accepted_every_flavor (fl : Flavor) :
    checkOpDecl fl .controlAbort = .success .controlAbort := by
  cases fl <;> rfl

theorem accepted_op_is_value_once_or_abort (fl : Flavor) (m : SurfaceOpModifier) (mode : ActiveOpMode) :
    checkOpDecl fl m = .success mode →
    m = .none ∨ m = .controlBare ∨ m = .controlOnce ∨ m = .controlAbort := by
  cases m with
  | none => intro _; exact Or.inl rfl
  | controlBare => intro _; exact Or.inr (Or.inl rfl)
  | controlOnce => intro _; exact Or.inr (Or.inr (Or.inl rfl))
  | controlAbort => intro _; exact Or.inr (Or.inr (Or.inr rfl))
  | controlMany => intro h; exact Res.noConfusion h
  | replayableValue => intro h; exact Res.noConfusion h
  | replayableControl => intro h; exact Res.noConfusion h

/-! ## 1b. The shipped rule, line for line: `EffectOperation::modifier_error`
    (`src/toolchain/crates/osprey-ast/src/signature.rs`). The first failing
    check wins, so precedence is part of the contract. The Rust conformance test
    `modifier_error_matches_the_kernel_model` enumerates all 32 inputs against
    this table. -/

inductive Mode where | value | control
inductive Mult where | abort | once | many
inductive Stage where | runtime | compileTime

structure OpDecl where
  mode : Mode
  declared : Option Mult
  replayable : Bool
  stage : Stage

inductive ModifierError where
  | manyDeferred | replayableDeferred | controlOnStatic | multiplicityOnValue

def modifierError : OpDecl → Option ModifierError
  | ⟨_, some .many, _, _⟩ => some .manyDeferred
  | ⟨_, _, true, _⟩ => some .replayableDeferred
  | ⟨.control, _, _, .compileTime⟩ => some .controlOnStatic
  | ⟨.value, some _, _, _⟩ => some .multiplicityOnValue
  | _ => none

/-- What a declaration means once accepted: absent is `once` ([MULTI-COMPAT]). -/
def effective (d : OpDecl) : Mult := d.declared.getD .once

theorem shipped_many_rejected_first (m : Mode) (r : Bool) (s : Stage) :
    modifierError ⟨m, some .many, r, s⟩ = some .manyDeferred := by
  cases m <;> cases r <;> cases s <;> rfl

theorem shipped_replayable_rejected (m : Mode) (o : Option Mult) (s : Stage)
    (h : o ≠ some .many) : modifierError ⟨m, o, true, s⟩ = some .replayableDeferred := by
  cases o with
  | none => cases m <;> cases s <;> rfl
  | some k => cases k with
    | many => exact absurd rfl h
    | abort => cases m <;> cases s <;> rfl
    | once => cases m <;> cases s <;> rfl

/-- The deleted `many` pipeline is unreachable: no accepted declaration means
    `many`, so `arm_errors` never sees one. -/
theorem shipped_accepted_never_many (d : OpDecl) (h : modifierError d = none) :
    effective d ≠ .many := by
  obtain ⟨m, o, r, s⟩ := d
  cases o with
  | none => intro e; cases e
  | some k => cases k with
    | many => cases m <;> cases r <;> cases s <;> cases h
    | abort => intro e; cases e
    | once => intro e; cases e

theorem shipped_accepted_never_replayable (d : OpDecl) (h : modifierError d = none) :
    d.replayable = false := by
  obtain ⟨m, o, r, s⟩ := d
  cases r with
  | false => rfl
  | true => cases o with
    | none => cases m <;> cases s <;> cases h
    | some k => cases k <;> cases m <;> cases s <;> cases h

theorem shipped_bare_control_is_control_once (r : Bool) (s : Stage) :
    modifierError ⟨.control, none, r, s⟩ = modifierError ⟨.control, some .once, r, s⟩ ∧
    effective ⟨.control, none, r, s⟩ = .once := by
  cases r <;> cases s <;> exact ⟨rfl, rfl⟩

theorem shipped_runtime_control_accepted :
    modifierError ⟨.control, none, false, .runtime⟩ = none ∧
    modifierError ⟨.control, some .once, false, .runtime⟩ = none ∧
    modifierError ⟨.control, some .abort, false, .runtime⟩ = none ∧
    modifierError ⟨.value, none, false, .runtime⟩ = none ∧
    modifierError ⟨.value, none, false, .compileTime⟩ = none :=
  ⟨rfl, rfl, rfl, rfl, rfl⟩

/-- The pre-existing static and value rules keep their verdicts below the deferral. -/
theorem shipped_existing_rules_unchanged (o : Option Mult) (h : o ≠ some .many) :
    modifierError ⟨.control, o, false, .compileTime⟩ = some .controlOnStatic ∧
    (o ≠ none → modifierError ⟨.value, o, false, .runtime⟩ = some .multiplicityOnValue) := by
  cases o with
  | none => exact ⟨rfl, fun e => absurd rfl e⟩
  | some k => cases k with
    | many => exact absurd rfl h
    | abort => exact ⟨rfl, fun _ => rfl⟩
    | once => exact ⟨rfl, fun _ => rfl⟩

/-! ## 1c. `abort` returns `never` ([MULTI-DECL-ABORT-RESULT]): `collect_effect`
    (`src/toolchain/crates/osprey-types/src/check/declarations.rs`) reports
    `modifier_error` first, then `abort_result_error`. The Rust test
    `abort_result_rule_matches_the_kernel_model` enumerates this table. -/

inductive DeclError where
  | modifier (e : ModifierError) | abortResultNotNever

def abortResultError (d : OpDecl) (retNever : Bool) : Option DeclError :=
  match d.declared, retNever with
  | some .abort, false => some .abortResultNotNever
  | _, _ => none

def declError (d : OpDecl) (retNever : Bool) : Option DeclError :=
  match modifierError d with
  | some e => some (.modifier e)
  | none => abortResultError d retNever

theorem abort_result_not_never_rejected (d : OpDecl) (hm : modifierError d = none)
    (hd : d.declared = some .abort) : declError d false = some .abortResultNotNever := by
  unfold declError
  rw [hm]
  unfold abortResultError
  rw [hd]

theorem abort_returning_never_accepted :
    declError ⟨.control, some .abort, false, .runtime⟩ true = none := rfl

theorem accepted_abort_returns_never (d : OpDecl) (r : Bool)
    (hd : d.declared = some .abort) (h : declError d r = none) : r = true := by
  obtain ⟨m, o, rp, s⟩ := d
  cases o with
  | none => cases hd
  | some k => cases k with
    | once => cases hd
    | many => cases hd
    | abort => cases r with
      | true => rfl
      | false => cases m <;> cases rp <;> cases s <;> cases h

theorem result_rule_only_for_abort (d : OpDecl) (r : Bool) (h : d.declared ≠ some .abort) :
    declError d r = (modifierError d).map DeclError.modifier := by
  obtain ⟨m, o, rp, s⟩ := d
  cases o with
  | none => cases m <;> cases rp <;> cases s <;> cases r <;> rfl
  | some k => cases k with
    | abort => exact absurd rfl h
    | once => cases m <;> cases rp <;> cases s <;> cases r <;> rfl
    | many => cases m <;> cases rp <;> cases s <;> cases r <;> rfl

theorem modifier_errors_take_precedence (d : OpDecl) (r : Bool) (e : ModifierError)
    (h : modifierError d = some e) : declError d r = some (.modifier e) := by
  unfold declError
  rw [h]

/-! ## 1d. `never` fits every slot without deciding it ([TYPE-NEVER-BOTTOM]):
    `unify_assignable` (`src/toolchain/crates/osprey-types/src/unify.rs`) and a
    list literal's elements (`expr.rs`) record `never` reaching an open
    variable as a lower bound (`ctx/bottom.rs`); the next value decides it.
    Generalization settles a variable nothing decided to `never` only when the
    function returns it and no parameter mentions it. The Rust test
    `never_bottom_rule_matches_the_kernel_model` enumerates `assignAll`. -/

inductive Ty where | never | int | str

def sameTy : Ty → Ty → Bool
  | .never, .never | .int, .int | .str, .str => true
  | _, _ => false

structure Slot where
  decided : Option Ty
  bottom : Bool

def assign (s : Slot) : Ty → Option Slot
  | .never => some ⟨s.decided, true⟩
  | t => match s.decided with
    | none => some ⟨some t, s.bottom⟩
    | some d => if sameTy d t then some s else none

def assignAll (s : Slot) : List Ty → Option Slot
  | [] => some s
  | t :: ts => match assign s t with
    | none => none
    | some s' => assignAll s' ts

def dropNever : List Ty → List Ty
  | [] => []
  | .never :: ts => dropNever ts
  | t :: ts => t :: dropNever ts

/-- What generalization leaves: the decided type, `never` for a bottom only
    the result mentions, otherwise nothing, so the variable generalizes. -/
def settle (s : Slot) (onlyReturned : Bool) : Option Ty :=
  match s.decided, s.bottom, onlyReturned with
  | some t, _, _ => some t
  | none, true, true => some .never
  | none, _, _ => none

theorem never_fits_every_slot (s : Slot) : (assign s .never).isSome = true := rfl

theorem never_decides_nothing (s : Slot) :
    (assign s .never).map Slot.decided = some s.decided := rfl

theorem decision_ignores_bottom (d : Option Ty) (b c : Bool) (ts : List Ty) :
    (assignAll ⟨d, b⟩ ts).map Slot.decided = (assignAll ⟨d, c⟩ ts).map Slot.decided := by
  induction ts generalizing d b c with
  | nil => rfl
  | cons t ts ih =>
    cases t with
    | never => exact ih d true true
    | int => cases d with
      | none => exact ih (some .int) b c
      | some e => cases e with
        | int => exact ih (some .int) b c
        | never => rfl
        | str => rfl
    | str => cases d with
      | none => exact ih (some .str) b c
      | some e => cases e with
        | str => exact ih (some .str) b c
        | never => rfl
        | int => rfl

theorem never_elements_change_nothing (s : Slot) (ts : List Ty) :
    (assignAll s ts).map Slot.decided = (assignAll s (dropNever ts)).map Slot.decided := by
  obtain ⟨d, b⟩ := s
  induction ts generalizing d b with
  | nil => rfl
  | cons t ts ih =>
    cases t with
    | never => exact (ih d true).trans (decision_ignores_bottom d true b (dropNever ts))
    | int => cases d with
      | none => exact ih (some .int) b
      | some e => cases e with
        | int => exact ih (some .int) b
        | never => rfl
        | str => rfl
    | str => cases d with
      | none => exact ih (some .str) b
      | some e => cases e with
        | str => exact ih (some .str) b
        | never => rfl
        | int => rfl

theorem never_beside_a_value_takes_the_value :
    (assignAll ⟨none, false⟩ [.never, .int]).map Slot.decided = some (some .int) ∧
    (assignAll ⟨none, false⟩ [.str, .never]).map Slot.decided = some (some .str) := ⟨rfl, rfl⟩

theorem mismatch_still_rejected : assignAll ⟨none, false⟩ [.int, .never, .str] = none := rfl

theorem bottom_only_returned_is_never : settle ⟨none, true⟩ true = some .never := rfl

theorem bottom_in_a_parameter_generalizes : settle ⟨none, true⟩ false = none := rfl

theorem decided_wins_over_bottom (t : Ty) (b r : Bool) : settle ⟨some t, b⟩ r = some t := rfl

/-- The rule is one-way: a value is not a `never`. A slot already decided
    `never` (a `-> never` result) refuses an `int` or a `string`, so
    `fn f() -> never = 42` is rejected. -/
theorem value_into_never_rejected (b : Bool) :
    assign ⟨some .never, b⟩ .int = none ∧ assign ⟨some .never, b⟩ .str = none := ⟨rfl, rfl⟩

/-- Binding one open variable to another (`carry_bottom` in `ctx/bottom.rs`)
    keeps the lower bound and takes the decision of the target. -/
def link (x y : Slot) : Slot := ⟨y.decided, x.bottom || y.bottom⟩

theorem link_keeps_the_bottom (x y : Slot) (h : x.bottom = true) : (link x y).bottom = true := by
  unfold link
  rw [h]
  rfl

theorem linked_bottom_only_returned_is_never (x : Slot) (h : x.bottom = true) :
    settle (link x ⟨none, false⟩) true = some .never := by
  unfold link settle
  rw [h]
  rfl

inductive IdentPos where
  | ordinaryBinding | operationName | controlModifier

def manyAcceptedAt : IdentPos → Bool
  | .ordinaryBinding | .operationName => true
  | .controlModifier => false

theorem many_usable_as_ordinary_name_but_not_control_modifier :
    manyAcceptedAt .ordinaryBinding = true ∧
    manyAcceptedAt .operationName = true ∧
    manyAcceptedAt .controlModifier = false := ⟨rfl, rfl, rfl⟩

inductive Target where
  | native | wasm32 | ios | macos | android | pythonHost

def targetSupportsActive : Target → ActiveOpMode → Bool
  | _, .value => true
  | _, .controlAbort => true
  | .native, .controlOnce => true
  | .wasm32, .controlOnce => false
  | .ios, .controlOnce => false
  | .macos, .controlOnce => false
  | .android, .controlOnce => false
  | .pythonHost, .controlOnce => false

theorem every_target_supports_active_value_and_abort (t : Target) :
    targetSupportsActive t .value = true ∧ targetSupportsActive t .controlAbort = true := by
  cases t <;> exact ⟨rfl, rfl⟩

theorem non_native_targets_reject_bare_control :
    targetSupportsActive .wasm32 .controlOnce = false ∧
    targetSupportsActive .ios .controlOnce = false ∧
    targetSupportsActive .macos .controlOnce = false ∧
    targetSupportsActive .android .controlOnce = false ∧
    targetSupportsActive .pythonHost .controlOnce = false :=
  ⟨rfl, rfl, rfl, rfl, rfl⟩

/-! ## 2. [BLOCK-USE] / [FLAVOR-ML-USE] / [BLOCK-USE-REJECT] Lowering and scope -/

inductive RhsKind where
  | callExpr | methodCallExpr | bareIdent | literalExpr

def isCallRhs : RhsKind → Bool
  | .callExpr | .methodCallExpr => true
  | .bareIdent | .literalExpr => false

inductive UseReject where
  | needsBlock | needsRest | needsCall

/-- Exact decision model of `src/toolchain/crates/osprey-syntax/src/default/use_rest.rs`. -/
def checkUse (inBlock hasRest : Bool) (rhs : RhsKind) : Res Unit UseReject :=
  match inBlock with
  | false => .failure .needsBlock
  | true =>
    match hasRest with
    | false => .failure .needsRest
    | true =>
      match isCallRhs rhs with
      | true => .success ()
      | false => .failure .needsCall

theorem use_bare_ident_rejected :
    checkUse true true .bareIdent = .failure .needsCall := rfl

theorem use_literal_rejected :
    checkUse true true .literalExpr = .failure .needsCall := rfl

theorem use_call_and_method_call_accepted :
    checkUse true true .callExpr = .success () ∧
    checkUse true true .methodCallExpr = .success () := ⟨rfl, rfl⟩

theorem use_last_line_rejected (rhs : RhsKind) :
    checkUse true false rhs = .failure .needsRest := by
  cases rhs <;> rfl

theorem use_outside_block_rejected (hasRest : Bool) (rhs : RhsKind) :
    checkUse false hasRest rhs = .failure .needsBlock := by
  cases hasRest <;> cases rhs <;> rfl

/-- Canonical AST call node: no separate `Expr::Use` node exists. -/
inductive CallArg where
  | expr (id : Nat)
  | callback (arity : Nat) (bodyId : Nat)

structure CanonicalCall where
  callee : Nat
  args : List CallArg

def explicitScopedCall (callee : Nat) (args : List Nat) (arity bodyId : Nat) : CanonicalCall :=
  CanonicalCall.mk callee (args.map CallArg.expr ++ [CallArg.callback arity bodyId])

def lowerDefaultUse (callee : Nat) (args : List Nat) (binders restId : Nat) : CanonicalCall :=
  CanonicalCall.mk callee (args.map CallArg.expr ++ [CallArg.callback binders restId])

def lowerMlUse (callee : Nat) (args : List Nat) (binders restId : Nat) : CanonicalCall :=
  CanonicalCall.mk callee (args.map CallArg.expr ++ [CallArg.callback binders restId])

theorem use_zero_arg_call_lowers_to_unary_callback (callee restId : Nat) :
    lowerDefaultUse callee [] 0 restId =
    CanonicalCall.mk callee [CallArg.callback 0 restId] := rfl

theorem use_with_args_appends_callback_last (callee a b restId : Nat) :
    lowerDefaultUse callee [a, b] 1 restId =
    CanonicalCall.mk callee [CallArg.expr a, CallArg.expr b, CallArg.callback 1 restId] := rfl

theorem default_and_ml_use_lower_identically (callee : Nat) (args : List Nat) (binders restId : Nat) :
    lowerDefaultUse callee args binders restId = lowerMlUse callee args binders restId := rfl

theorem use_equals_explicit_call_ast (callee : Nat) (args : List Nat) (binders restId : Nat) :
    lowerDefaultUse callee args binders restId = explicitScopedCall callee args binders restId := rfl

/-- Evaluation trace of a resource/handler-owning helper invoked via `use` or explicit call. -/
inductive TraceEvent where
  | evalArg (id : Nat)
  | acquire
  | runBody (resource : Nat)
  | release

inductive BodyOutcome where
  | normal (value : Nat)
  | arithFault
  | otherAbort (tag : Nat)

inductive BoundaryOutcome where
  | returned (value : Nat)
  | reifiedArithFault
  | unwinding (tag : Nat)

def handleAtResourceBoundary : BodyOutcome → BoundaryOutcome
  | .normal v => .returned v
  | .arithFault => .reifiedArithFault
  | .otherAbort tag => .unwinding tag

def evalCanonicalScoped (call : CanonicalCall) (resVal : Nat) (out : BodyOutcome) :
    List TraceEvent × BoundaryOutcome :=
  let argEvents := call.args.foldr
    (fun a acc => match a with | .expr id => .evalArg id :: acc | .callback _ _ => acc)
    []
  (argEvents ++ [.acquire, .runBody resVal, .release], handleAtResourceBoundary out)

def releaseCount : List TraceEvent → Nat
  | [] => 0
  | .release :: rest => releaseCount rest + 1
  | _ :: rest => releaseCount rest

theorem releaseCount_append (xs ys : List TraceEvent) :
    releaseCount (xs ++ ys) = releaseCount xs + releaseCount ys := by
  induction xs with
  | nil =>
    change releaseCount ys = 0 + releaseCount ys
    exact (Nat.zero_add (releaseCount ys)).symm
  | cons x rest ih =>
    cases x with
    | evalArg _ => exact ih
    | acquire => exact ih
    | runBody _ => exact ih
    | release =>
      change releaseCount (rest ++ ys) + 1 = (releaseCount rest + 1) + releaseCount ys
      rw [ih, Nat.add_right_comm]

theorem argEvents_have_no_release (args : List CallArg) :
    releaseCount (args.foldr
      (fun a acc => match a with | .expr id => .evalArg id :: acc | .callback _ _ => acc)
      []) = 0 := by
  induction args with
  | nil => rfl
  | cons a rest ih =>
    cases a with
    | expr _ => exact ih
    | callback _ _ => exact ih

theorem use_scope_matches_explicit_call (callee : Nat) (args : List Nat)
    (binders restId resVal : Nat) (out : BodyOutcome) :
    evalCanonicalScoped (lowerDefaultUse callee args binders restId) resVal out =
    evalCanonicalScoped (explicitScopedCall callee args binders restId) resVal out := rfl

theorem use_resource_releases_exactly_once (callee : Nat) (args : List Nat)
    (binders restId resVal : Nat) (out : BodyOutcome) :
    releaseCount (evalCanonicalScoped (lowerDefaultUse callee args binders restId) resVal out).1 = 1 := by
  unfold evalCanonicalScoped
  rw [releaseCount_append]
  rw [argEvents_have_no_release]
  rfl

theorem use_unrelated_abort_keeps_unwinding (callee : Nat) (args : List Nat)
    (binders restId resVal tag : Nat) :
    (evalCanonicalScoped (lowerDefaultUse callee args binders restId) resVal (.otherAbort tag)).2 =
    .unwinding tag := rfl

theorem use_arith_fault_reifies_after_release (callee : Nat) (args : List Nat)
    (binders restId resVal : Nat) :
    (evalCanonicalScoped (lowerDefaultUse callee args binders restId) resVal .arithFault).2 =
    .reifiedArithFault := rfl

/-! ## 3. [EFFECTS-HANDLER-STATE] Handler-owned `mut` discipline -/

inductive AssignSite where
  | handlerArm | ordinaryStmt | finallyClause

def assignPermitted : AssignSite → Bool
  | .handlerArm => true
  | .ordinaryStmt | .finallyClause => false

theorem mut_assign_only_in_handler_arm (s : AssignSite) :
    assignPermitted s = true → s = .handlerArm := by
  cases s with
  | handlerArm => intro _; rfl
  | ordinaryStmt => intro h; exact Bool.noConfusion h
  | finallyClause => intro h; exact Bool.noConfusion h

theorem ordinary_stmt_mutation_rejected :
    assignPermitted .ordinaryStmt = false := rfl

end MultiDeferredAndUse
