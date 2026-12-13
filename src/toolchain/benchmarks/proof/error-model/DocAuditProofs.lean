/- [ERR-MODEL-SEVEN] Proofs for the cross-spec documentation audit (`axioms: none`).

   Each section proves a rule repaired or cross-referenced during the full 80-spec
   and plan audit, replayed by Osprey's proof kernel (`check-batch.gc`,
   `check-batch.arc`, `check-batch.wasm`) via `verify_osprey_kernel.sh`.
   Every proof uses only `rfl`, `cases`, `injection`, or structural induction.

   1. [ERR-DROP] / [BUILTIN-RESULT] / [BLOCK-USE-RESULT] (0004, 0007, 0008, 0012)
   2. [STAGE-STATIC-TOTAL] / [MULTI-STAGE] / [LSP-EFFECT-MULTIPLICITY] (0017, 0020)
   3. [TARGET-CAPS] / [MULTI-DEFERRED] / [PYTHON-HOST] (Targets, 0017, 0022, 0042, iOS, Android)
   4. [FLAVOR-BOUNDARY] / [ERR-MATCH] / [ARITH-CHECKED] / [PORT-SUITE] (0001-03, 0023-24, 0041, 0043, 0054, 0057)
   5. [LINT-LEVELS] / [ERR-LINT-UNUSED] / [BLOCK-DISCARD] (0004, 0008, 0020, 0026, 0054)
   6. [GPU-BUFFER] / [GPU-SCAN] / [GPU-FILTER] / [GPU-KERNEL-PURE] / [GPU-BACKEND-DEVICE] (0034, 0017, 0037)
   7. [FFI-CALLBACKS] / [EFFECTS-IDENTITY] / [TYPE-LIST] / [META-EVAL-AGREE] / [HTTP-RESPONSE-HANDLE] / [DEBUGGER-EFFECT-TRACE]
   8. [EFFECTS-FINALLY-TOTAL] / [CANCEL-FINALLY] (0017, 0036)
-/

namespace DocAudit

inductive Res (T E : Type) where
  | success : T → Res T E
  | failure : E → Res T E

inductive Opt (T : Type) where
  | some : T → Opt T
  | none : Opt T

def isFailure {T E : Type} : Res T E → Bool
  | .success _ => false
  | .failure _ => true

theorem nat_beq_refl : ∀ n : Nat, Nat.beq n n = true
  | 0 => rfl
  | n + 1 => nat_beq_refl n

theorem nat_beq_false_of_ne : ∀ (u t : Nat), (u = t → False) → Nat.beq u t = false
  | 0, 0, h => (h rfl).elim
  | 0, _ + 1, _ => rfl
  | _ + 1, 0, _ => rfl
  | u + 1, t + 1, h => nat_beq_false_of_ne u t (fun e => h (congrArg (· + 1) e))

/-! ## 1. Error drops & Result helpers — [ERR-DROP], [BUILTIN-RESULT], [BLOCK-USE-RESULT] -/

def orDefault {T E : Type} (r : Res T E) (d : T) : T :=
  match r with
  | .success v => v
  | .failure _ => d

def discardError {T E : Type} : Res T E → Opt T
  | .success v => .some v
  | .failure _ => .none

def andThen {T U E : Type} (r : Res T E) (next : T → Res U E) : Res U E :=
  match r with
  | .success v => next v
  | .failure e => .failure e

def mapError {T E F : Type} (r : Res T E) (f : E → F) : Res T F :=
  match r with
  | .success v => .success v
  | .failure e => .failure (f e)

theorem orDefault_keeps_success {T E : Type} (v d : T) :
    orDefault (.success v : Res T E) d = v := rfl

theorem orDefault_uses_default_on_failure {T E : Type} (e : E) (d : T) :
    orDefault (.failure e : Res T E) d = d := rfl

theorem discardError_none_iff_failure {T E : Type} (r : Res T E) :
    (match discardError r with | .none => true | .some _ => false) = isFailure r := by
  cases r <;> rfl

theorem discardError_some_means_success {T E : Type} (r : Res T E) (v : T) :
    discardError r = .some v → r = .success v := by
  cases r with
  | success a => intro h; injection h with heq; rw [heq]
  | failure _ => intro h; exact Opt.noConfusion h

theorem andThen_short_circuits_failure {T U E : Type} (e : E) (next : T → Res U E) :
    andThen (.failure e) next = .failure e := rfl

theorem mapError_comp {T E F G : Type} (r : Res T E) (f : E → F) (g : F → G) :
    mapError (mapError r f) g = mapError r (fun e => g (f e)) := by
  cases r <;> rfl

/-- `orFail(r, onAbort)` raises the caller's own abort tag with no shared prelude `Fail`. -/
def orFailEval {T E : Type} (tag : Nat) (r : Res T E) : Except (Nat × E) T :=
  match r with
  | .success v => .ok v
  | .failure e => .error (tag, e)

def handleAbortTag {T E : Type} (hTag : Nat) (x : Except (Nat × E) T) : Except (Nat × E) (Res T E) :=
  match x with
  | .ok v => .ok (.success v)
  | .error (t, e) => if Nat.beq t hTag then .ok (.failure e) else .error (t, e)

theorem orFail_catches_own_tag {T E : Type} (tag : Nat) (e : E) :
    handleAbortTag tag (orFailEval (T := T) tag (.failure e)) = .ok (.failure e) := by
  show (if Nat.beq tag tag then Except.ok (Res.failure e) else .error (tag, e)) = _
  rw [nat_beq_refl]
  rfl

theorem orFail_isolates_distinct_user_tags {T E : Type} (t1 t2 : Nat) (e : E) (hne : t1 = t2 → False) :
    handleAbortTag t2 (orFailEval (T := T) t1 (.failure e)) = .error (t1, e) := by
  show (if Nat.beq t1 t2 then Except.ok (Res.failure e) else .error (t1, e)) = _
  rw [nat_beq_false_of_ne t1 t2 hne]
  rfl

/-! ## 2. Static stage admits value ops only — [STAGE-STATIC-TOTAL], [LSP-EFFECT-MULTIPLICITY] -/

inductive OpMode where
  | value | controlAbort | controlOnce | controlMany

def staticAdmissible : OpMode → Bool
  | .value => true
  | .controlAbort | .controlOnce | .controlMany => false

def canSuggestStatic (m : OpMode) (pureTotal : Bool) : Bool :=
  match staticAdmissible m with
  | true => pureTotal
  | false => false

theorem static_only_admits_value (m : OpMode) :
    staticAdmissible m = true → m = .value := by
  cases m with
  | value => intro _; rfl
  | controlAbort => intro h; exact Bool.noConfusion h
  | controlOnce => intro h; exact Bool.noConfusion h
  | controlMany => intro h; exact Bool.noConfusion h

theorem control_once_never_suggested_static (pureTotal : Bool) :
    canSuggestStatic .controlOnce pureTotal = false := rfl

theorem static_hint_requires_value_mode (m : OpMode) (p : Bool) :
    canSuggestStatic m p = true → m = .value ∧ p = true := by
  cases m with
  | value => intro h; exact ⟨rfl, h⟩
  | controlAbort => intro h; exact Bool.noConfusion h
  | controlOnce => intro h; exact Bool.noConfusion h
  | controlMany => intro h; exact Bool.noConfusion h

/-! ## 3. Target capability matrix — [TARGET-CAPS], [MULTI-DEFERRED], [PYTHON-HOST] -/

inductive Target where
  | native | wasm32 | ios | macos | android | pythonHost

inductive EffectFeature where
  | staticValue | dynamicValue | controlAbort | controlOnce | controlMany

def targetSupports : Target → EffectFeature → Bool
  | _, .staticValue => true
  | _, .dynamicValue => true
  | _, .controlAbort => true
  | _, .controlMany => false
  | .native, .controlOnce => true
  | .wasm32, .controlOnce => false
  | .ios, .controlOnce => false
  | .macos, .controlOnce => false
  | .android, .controlOnce => false
  | .pythonHost, .controlOnce => false

theorem every_target_rejects_many (t : Target) :
    targetSupports t .controlMany = false := by
  cases t <;> rfl

theorem every_target_supports_abort (t : Target) :
    targetSupports t .controlAbort = true := by
  cases t <;> rfl

theorem native_supports_once :
    targetSupports .native .controlOnce = true := rfl

theorem rejected_feature_is_once_or_deferred_many (t : Target) (f : EffectFeature) :
    targetSupports t f = false → f = .controlOnce ∨ f = .controlMany := by
  cases t <;> cases f <;> intro h <;> first | exact Or.inl rfl | exact Or.inr rfl | exact Bool.noConfusion h

theorem python_host_matches_mobile_and_wasm (f : EffectFeature) :
    targetSupports .pythonHost f = targetSupports .wasm32 f := by
  cases f <;> rfl

/-! ## 4. Cross-flavor lowering parity — [FLAVOR-BOUNDARY], [ERR-MATCH], [PORT-SUITE] -/

inductive Flavor where
  | default | ml | python | typescript | dart

inductive LoweredTry where
  | sealedArithHandler

inductive LoweredDrop where
  | matchFailureDiscard

inductive MatchArmForm where
  | explicitFailureBind | explicitFailureDiscard | wildcardReachesFailure | bareFailureNoPayload

def lowerTry : Flavor → LoweredTry
  | .default | .ml | .python | .typescript | .dart => .sealedArithHandler

def lowerDrop : Flavor → LoweredDrop
  | .default | .ml | .python | .typescript | .dart => .matchFailureDiscard

def lowerShortFailureArm : Flavor → MatchArmForm
  | .python => .explicitFailureDiscard
  | .typescript => .explicitFailureDiscard
  | .default | .ml | .dart => .bareFailureNoPayload

def armAccepted : MatchArmForm → Bool
  | .explicitFailureBind | .explicitFailureDiscard => true
  | .wildcardReachesFailure | .bareFailureNoPayload => false

theorem all_five_flavors_lower_try_identically (fl : Flavor) :
    lowerTry fl = .sealedArithHandler := by
  cases fl <;> rfl

theorem all_five_flavors_lower_drop_identically (fl : Flavor) :
    lowerDrop fl = .matchFailureDiscard := by
  cases fl <;> rfl

theorem python_and_ts_short_failure_arms_accepted :
    armAccepted (lowerShortFailureArm .python) = true ∧
    armAccepted (lowerShortFailureArm .typescript) = true := ⟨rfl, rfl⟩

theorem default_bare_failure_rejected :
    armAccepted (lowerShortFailureArm .default) = false := rfl

theorem wildcard_reaching_failure_always_rejected :
    armAccepted .wildcardReachesFailure = false := rfl

/-! ## 5. Lint levels & discarded statements — [LINT-LEVELS], [ERR-LINT-UNUSED], [BLOCK-DISCARD] -/

inductive LintLevel where
  | allow | info | warn | deny

inductive StmtTy where
  | unit | result | nonUnitOther

inductive DiscardVerdict where
  | ok | lint : LintLevel → DiscardVerdict | compileError

def unusedResultDefault : LintLevel := .warn

def lintFailsBuild (lvl : LintLevel) (warningsAsErrors : Bool) : Bool :=
  match lvl with
  | .allow | .info => false
  | .warn => warningsAsErrors
  | .deny => true

/-- A discard is a bare statement, or `let _ =` when `explicit`. -/
def discardVerdict (ty : StmtTy) (explicit : Bool) : DiscardVerdict :=
  match ty with
  | .unit => .ok
  | .result => .compileError
  | .nonUnitOther => if explicit then .ok else .compileError

theorem unused_result_defaults_to_warn : unusedResultDefault = .warn := rfl

theorem deny_always_fails_build (w : Bool) : lintFailsBuild .deny w = true := rfl

theorem allow_never_fails_build (w : Bool) : lintFailsBuild .allow w = false := rfl

theorem warn_fails_iff_warnings_as_errors (w : Bool) : lintFailsBuild .warn w = w := rfl

theorem non_unit_non_result_bare_discard_errors :
    discardVerdict .nonUnitOther false = .compileError := rfl

theorem explicit_discard_drops_non_result :
    discardVerdict .nonUnitOther true = .ok := rfl

theorem discarded_result_always_errors (explicit : Bool) :
    discardVerdict .result explicit = .compileError := rfl

inductive BindingRole where
  | ordinary | result | failurePayload

def unusedResultBinding (role : BindingRole) (read ignored : Bool) : Bool :=
  if read || ignored then false else
    match role with
    | .result | .failurePayload => true
    | .ordinary => false

theorem read_binding_has_no_unused_result_lint (role : BindingRole) (ignored : Bool) :
    unusedResultBinding role true ignored = false := rfl

theorem explicit_discard_has_no_unused_result_lint (role : BindingRole) :
    unusedResultBinding role false true = false := rfl

theorem unused_result_and_failure_payload_share_one_rule :
    unusedResultBinding .result false false = true ∧
    unusedResultBinding .failurePayload false false = true ∧
    unusedResultBinding .ordinary false false = false :=
  ⟨rfl, rfl, rfl⟩

/-! ## 6. GPU allocation, launch decline vs ArithFault, and kernel purity — [GPU-BUFFER], [GPU-KERNEL-PURE] -/

inductive AllocFault where
  | negativeLength | byteSizeOverflow | outOfMemory

def gpuAlloc (isNeg byteOverflow oom : Bool) (len : Nat) : Res Nat AllocFault :=
  match isNeg with
  | true => .failure .negativeLength
  | false =>
    match byteOverflow with
    | true => .failure .byteSizeOverflow
    | false =>
      match oom with
      | true => .failure .outOfMemory
      | false => .success len

theorem gpu_alloc_refusal_never_fabricates_empty (isNeg byteOverflow oom : Bool) (len : Nat)
    (h : isNeg = true ∨ byteOverflow = true ∨ oom = true) :
    isFailure (gpuAlloc isNeg byteOverflow oom len) = true := by
  cases isNeg with
  | true => rfl
  | false =>
    cases byteOverflow with
    | true => rfl
    | false =>
      cases oom with
      | true => rfl
      | false =>
        cases h with
        | inl h1 => exact Bool.noConfusion h1
        | inr h2 =>
          cases h2 with
          | inl h3 => exact Bool.noConfusion h3
          | inr h4 => exact Bool.noConfusion h4

theorem gpu_alloc_zero_succeeds :
    gpuAlloc false false false 0 = .success 0 := rfl

inductive ArithKind where
  | overflow | divideByZero | remainderByZero

inductive GpuOutcome (T : Type) where
  | ok : T → GpuOutcome T
  | arithFault : ArithKind → GpuOutcome T
  | declinedLaunch : Nat → GpuOutcome T

theorem gpu_arith_fault_ne_declined_launch {T : Type} (k : ArithKind) (reason : Nat) :
    (GpuOutcome.arithFault k : GpuOutcome T) ≠ .declinedLaunch reason :=
  fun h => GpuOutcome.noConfusion h

inductive KernelOp where
  | pureScalar | arith | localScalarAbort | dynamicEffect | controlOnce | controlMany | divOp | finallyClause | nonScalarAbort

def kernelAdmissible : KernelOp → Bool
  | .pureScalar | .arith | .localScalarAbort => true
  | .dynamicEffect | .controlOnce | .controlMany | .divOp | .finallyClause | .nonScalarAbort => false

theorem gpu_kernel_admits_only_safe_ops (op : KernelOp) :
    kernelAdmissible op = true →
    op = .pureScalar ∨ op = .arith ∨ op = .localScalarAbort := by
  cases op with
  | pureScalar => intro _; exact Or.inl rfl
  | arith => intro _; exact Or.inr (Or.inl rfl)
  | localScalarAbort => intro _; exact Or.inr (Or.inr rfl)
  | dynamicEffect => intro h; exact Bool.noConfusion h
  | controlOnce => intro h; exact Bool.noConfusion h
  | controlMany => intro h; exact Bool.noConfusion h
  | divOp => intro h; exact Bool.noConfusion h
  | finallyClause => intro h; exact Bool.noConfusion h
  | nonScalarAbort => intro h; exact Bool.noConfusion h

/-! ## 7. C callbacks, private effects, indexing, meta-eval, handle free, trace -/

inductive RowEntry where
  | pureVal | abortOp | onceOp | manyOp | divOp

def cCallbackAdmissible : RowEntry → Bool
  | .pureVal => true
  | .abortOp | .onceOp | .manyOp | .divOp => false

theorem c_callback_rejects_control_and_div (r : RowEntry) :
    cCallbackAdmissible r = true → r = .pureVal := by
  cases r with
  | pureVal => intro _; rfl
  | abortOp => intro h; exact Bool.noConfusion h
  | onceOp => intro h; exact Bool.noConfusion h
  | manyOp => intro h; exact Bool.noConfusion h
  | divOp => intro h; exact Bool.noConfusion h

def effectVisible (sameModule exported : Bool) : Bool :=
  match sameModule with
  | true => true
  | false => exported

theorem private_effect_hidden_outside_module :
    effectVisible false false = false := rfl

theorem exported_effect_visible_outside_module :
    effectVisible false true = true := rfl

inductive IndexTarget where
  | listTarget | mapTarget | stringTarget

inductive IndexErrKind where
  | indexOutOfBounds | stringMessage

def indexErrorKind : IndexTarget → IndexErrKind
  | .listTarget => .indexOutOfBounds
  | .mapTarget => .stringMessage
  | .stringTarget => .stringMessage

theorem list_index_is_structured_string_and_map_are_text :
    indexErrorKind .listTarget = .indexOutOfBounds ∧
    indexErrorKind .mapTarget = .stringMessage ∧
    indexErrorKind .stringTarget = .stringMessage := ⟨rfl, rfl, rfl⟩

def evalCheckedDiv (a b : Nat) : Res Nat ArithKind :=
  match b with
  | 0 => .failure .divideByZero
  | d + 1 => .success (a / (d + 1))

def metaEvalDiv (a b : Nat) : Res Nat ArithKind := evalCheckedDiv a b

theorem meta_eval_agrees_with_runtime_arith (a b : Nat) :
    metaEvalDiv a b = evalCheckedDiv a b := rfl

structure LiveTable where
  live : Nat → Bool

inductive FreeErr where
  | invalidOrFreed

def dropHandle (t : LiveTable) (h : Nat) : LiveTable :=
  LiveTable.mk (fun k => if Nat.beq k h then false else t.live k)

/-- Strict free (`httpResponseFree`, `jsonFree`, `runFree`: 0014, 0012): double free is `Error`. -/
def freeStrict (t : LiveTable) (h : Nat) : LiveTable × Res Nat FreeErr :=
  match t.live h with
  | true => (dropHandle t h, .success 0)
  | false => (t, .failure .invalidOrFreed)

/-- Idempotent close (`websocketClose`: 0015): closing an already-closed handle is `Success 0`. -/
def closeIdempotent (t : LiveTable) (h : Nat) : LiveTable × Res Nat FreeErr :=
  (dropHandle t h, .success 0)

theorem dropHandle_clears_target (t : LiveTable) (h : Nat) :
    (dropHandle t h).live h = false := by
  show (if Nat.beq h h then false else t.live h) = false
  rw [nat_beq_refl]
  rfl

theorem strict_double_free_returns_failure (t : LiveTable) (h : Nat) :
    (freeStrict (freeStrict t h).1 h).2 = .failure .invalidOrFreed := by
  unfold freeStrict
  cases hlive : t.live h with
  | false =>
    change (match t.live h with | true => (dropHandle t h, Res.success 0) | false => (t, Res.failure FreeErr.invalidOrFreed)).2 = _
    rw [hlive]
  | true =>
    change (match (dropHandle t h).live h with | true => (dropHandle (dropHandle t h) h, Res.success 0) | false => (dropHandle t h, Res.failure FreeErr.invalidOrFreed)).2 = _
    rw [dropHandle_clears_target]

theorem idempotent_double_close_succeeds (t : LiveTable) (h : Nat) :
    (closeIdempotent (closeIdempotent t h).1 h).2 = .success 0 := rfl

structure ArithFaultVal where
  kind : ArithKind

structure TracedFault where
  fault : ArithFaultVal
  raiseSite : Nat

theorem arith_trace_preserves_fault_equality (k : ArithKind) (s1 s2 : Nat) :
    (TracedFault.mk (ArithFaultVal.mk k) s1).fault =
    (TracedFault.mk (ArithFaultVal.mk k) s2).fault := rfl

/-! ## 8. Total finalizers never suspend — [EFFECTS-FINALLY-TOTAL], [CANCEL-FINALLY] -/

def finallyAdmissible : RowEntry → Bool
  | .pureVal => true
  | .abortOp | .onceOp | .manyOp | .divOp => false

def canSuspend : RowEntry → Bool
  | .pureVal => false
  | .abortOp => false
  | .onceOp | .manyOp | .divOp => true

theorem admissible_finalizer_never_suspends (e : RowEntry) :
    finallyAdmissible e = true → canSuspend e = false := by
  cases e with
  | pureVal => intro _; rfl
  | abortOp => intro h; exact Bool.noConfusion h
  | onceOp => intro h; exact Bool.noConfusion h
  | manyOp => intro h; exact Bool.noConfusion h
  | divOp => intro h; exact Bool.noConfusion h

theorem admissible_finalizer_is_total (e : RowEntry) :
    finallyAdmissible e = true → e = .pureVal := by
  cases e with
  | pureVal => intro _; rfl
  | abortOp => intro h; exact Bool.noConfusion h
  | onceOp => intro h; exact Bool.noConfusion h
  | manyOp => intro h; exact Bool.noConfusion h
  | divOp => intro h; exact Bool.noConfusion h

/-! ## 9. No control operation crosses `spawn` — [ERR-FIBER]. `validate_handler_arms`
    (`src/toolchain/crates/osprey-types/src/effect_rows/validate_handlers.rs`)
    rejects a `spawn` body whose row still needs an `abort` or `once`
    operation; `div` belongs to the deadline ([ERR-DEADLINE]). The Rust test
    `boundary_rules_match_the_kernel_model` enumerates this table. -/

def spawnAdmissible : RowEntry → Bool
  | .pureVal | .divOp => true
  | .abortOp | .onceOp | .manyOp => false

theorem spawn_rejects_every_control_op (e : RowEntry) :
    spawnAdmissible e = true → e = .pureVal ∨ e = .divOp := by
  cases e with
  | pureVal => intro _; exact Or.inl rfl
  | divOp => intro _; exact Or.inr rfl
  | abortOp => intro h; exact Bool.noConfusion h
  | onceOp => intro h; exact Bool.noConfusion h
  | manyOp => intro h; exact Bool.noConfusion h

theorem admissible_c_callback_may_be_spawned (e : RowEntry) :
    cCallbackAdmissible e = true → spawnAdmissible e = true := by
  cases e with
  | pureVal => intro _; rfl
  | divOp => intro _; rfl
  | abortOp => intro h; exact Bool.noConfusion h
  | onceOp => intro h; exact Bool.noConfusion h
  | manyOp => intro h; exact Bool.noConfusion h

theorem admissible_finalizer_may_be_spawned (e : RowEntry) :
    finallyAdmissible e = true → spawnAdmissible e = true := by
  cases e with
  | pureVal => intro _; rfl
  | divOp => intro _; rfl
  | abortOp => intro h; exact Bool.noConfusion h
  | onceOp => intro h; exact Bool.noConfusion h
  | manyOp => intro h; exact Bool.noConfusion h

end DocAudit
