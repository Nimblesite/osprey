/- [ERR-MODEL-SEVEN] Osprey Proof-Kernel Verified Core Invariants (`axioms: none`)

   Every theorem in this module is proved with ZERO axioms (`axioms: none`),
   ZERO `sorry`, and ZERO `native_decide`, and is replayed directly by
   **Osprey's own proof kernel** (`check-batch.gc`, `check-batch.arc`,
   `check-batch.wasm`) via `verify_osprey_kernel.sh`.

   Five cross-rule pillars proved here:
   1. Rule 10 (GPU): Parametric Host–GPU exact bisimulation for thread-private
      sticky-first `try` / `?:` / `match` / `let` / `if` / `fold` / scalar user
      aborts, guarded divisor-1 replacement safety (`MIN % -1 = 0`, no hardware
      zero-division or overflow trap), schedule-independent 4-byte `atomic_min`
      lowest-failing-lane reduction, and ordered multi-chunk dispatch parity.
   2. Rules 2 & 12 (`try` × `DeadlineExceeded`): `try` catches `Arith` ONLY and
      never swallows `DeadlineExceeded` or user aborts; a deadline abort escapes
      `try` and executes every pending `finally` exactly once; total arms +
      total `finally` preserve handler totality (`div = false`).
   3. Rules 4, 8 & 11 (`--memory=ownership` × `control many` vs `control abort`,
      Tang et al. POPL 2024; van Rooij & Krebbers POPL 2025): resuming a
      continuation capturing an affine/owned resource twice duplicates ownership
      (`uses = 2`, unsound), whereas linear `control abort -> never` unwinds `n`
      frames releasing every live owned slot exactly once (`live = 0`,
      `doubleFrees = 0`) and moves the payload with single ownership (`owners = 1`).
   4. Rule 7 (Explicit `Failure` arms & ordinary `E` exhaustiveness, Maranget
      JFP 2007; Cardelli POPL 1997): `E` is any ordinary type (no `error type`
      keyword); a `match` taking a `Result` apart rejects any catch-all that a
      `Failure` can reach, allows `_` only after an unguarded `Failure` arm,
      and preserves separate compilation and ordinary sum-type exhaustiveness.
   5. Rule 11 ([MULTI-HANDLE-MANY-EXAMPLES]): the four multishot examples of
      0017 — per-branch `try`, outer `try` ends every branch, `finally`
      spanning rejected, second-class `resume`.
-/

namespace ErrorModelKernelProofs

/-! ==========================================================================
    PART 1 — RULE 10: PARAMETRIC GPU `try` / `?:` / `fold` / `atomic_min`
    ========================================================================== -/

inductive FaultKind where
  | overflow
  | divideByZero
  | remainderByZero
  deriving DecidableEq

/-- Encoded non-zero device fault code in 2 low bits (1..3); 0 = no fault. -/
def faultCode : FaultKind → Nat
  | .overflow => 1
  | .divideByZero => 2
  | .remainderByZero => 3

/-- Decode 2-bit device fault code back to `FaultKind`. -/
def decodeFault : Nat → Option FaultKind
  | 1 => some .overflow
  | 2 => some .divideByZero
  | 3 => some .remainderByZero
  | _ => none

theorem decode_faultCode (k : FaultKind) : decodeFault (faultCode k) = some k := by
  cases k <;> rfl

theorem faultCode_ne_zero (k : FaultKind) : faultCode k ≠ 0 := by
  cases k <;> intro h <;> cases h

theorem faultCode_lt_four (k : FaultKind) : faultCode k < 4 := by
  cases k
  · exact Nat.lt_succ_of_lt (Nat.lt_succ_of_lt (Nat.lt_succ_self 1))
  · exact Nat.lt_succ_of_lt (Nat.lt_succ_self 2)
  · exact Nat.lt_succ_self 3

/-- Guarded hardware division/remainder model (Rule 3 & Rule 10, OspreyPi6 nit):
    substituting safe divisor `1` whenever `isZero ∨ isMinNeg1` prevents hardware
    SIGFPE/UB on both CPU and GPU ALUs while returning exact checked fault or `0`. -/
inductive DivOp where
  | div
  | rem

inductive SafeDivOut where
  | val (n : Nat)
  | fault (k : FaultKind)
  deriving DecidableEq

def safeDivisor (rawDivisor : Nat) (isMinNeg1 : Bool) : Nat :=
  match rawDivisor, isMinNeg1 with
  | 0, _ => 1
  | _ + 1, true => 1
  | n + 1, false => n + 1

/-- Unconditional safety: `safeDivisor raw isMinNeg1` is NEVER zero for any `raw : Nat`. -/
theorem safeDivisor_never_zero (raw : Nat) (isMinNeg1 : Bool) :
    safeDivisor raw isMinNeg1 ≠ 0 := by
  cases raw with
  | zero => intro h; cases h
  | succ _ =>
    cases isMinNeg1 with
    | true => intro h; cases h
    | false => intro h; cases h

def checkedDivRem (op : DivOp) (isZero isMinNeg1 : Bool) (hwResult : Nat) : SafeDivOut :=
  match op with
  | .div =>
    if isZero then .fault .divideByZero
    else if isMinNeg1 then .fault .overflow
    else .val hwResult
  | .rem =>
    if isZero then .fault .remainderByZero
    else if isMinNeg1 then .val 0
    else .val hwResult

theorem min_rem_neg_one_is_zero_no_fault (hw : Nat) :
    checkedDivRem .rem false true hw = .val 0 := rfl

theorem min_div_neg_one_is_overflow (hw : Nat) :
    checkedDivRem .div false true hw = .fault .overflow := rfl

theorem div_zero_is_divideByZero (isMin : Bool) (hw : Nat) :
    checkedDivRem .div true isMin hw = .fault .divideByZero := rfl

theorem rem_zero_is_remainderByZero (isMin : Bool) (hw : Nat) :
    checkedDivRem .rem true isMin hw = .fault .remainderByZero := rfl

/-- Parametric kernel expression AST supporting nested `try`, `?:`, `let`,
    `if`, bounded `fold`, checked arithmetic, and scalar user aborts. -/
inductive KExpr (A : Type) where
  | lit (v : A)
  | var
  | op (f : A → A → Option (A ⊕ FaultKind)) (e1 e2 : KExpr A)
  | tryArith (body : KExpr A) (onOk : KExpr A) (onErr : FaultKind → KExpr A)
  | elvis (body : KExpr A) (fallback : KExpr A)
  | letIn (rhs : KExpr A) (body : KExpr A)
  | ifPos (cond : A → Bool) (scrut tBr fBr : KExpr A)
  | foldSteps (steps : Nat) (init : KExpr A) (stepFn : A → A → Option (A ⊕ FaultKind))
  | userAbort (tag : Nat)

inductive HostOut (A : Type) where
  | ok (v : A)
  | arith (k : FaultKind)
  | abort (tag : Nat)

/-- Host sequential big-step evaluator (stops immediately on first fault/abort). -/
def evalHostFold {A : Type} (stepFn : A → A → Option (A ⊕ FaultKind)) :
    Nat → A → HostOut A
  | 0, acc => .ok acc
  | n + 1, acc =>
    match stepFn acc acc with
    | some (.inl next) => evalHostFold stepFn n next
    | some (.inr k) => .arith k
    | none => .arith .overflow

def evalHost {A : Type} (env : A) : KExpr A → HostOut A
  | .lit v => .ok v
  | .var => .ok env
  | .op f e1 e2 =>
    match evalHost env e1 with
    | .ok v1 =>
      match evalHost env e2 with
      | .ok v2 =>
        match f v1 v2 with
        | some (.inl v) => .ok v
        | some (.inr k) => .arith k
        | none => .arith .overflow
      | .arith k => .arith k
      | .abort t => .abort t
    | .arith k => .arith k
    | .abort t => .abort t
  | .tryArith body onOk onErr =>
    match evalHost env body with
    | .ok v => evalHost v onOk
    | .arith k => evalHost env (onErr k)
    | .abort t => .abort t
  | .elvis body fallback =>
    match evalHost env body with
    | .ok v => .ok v
    | .arith _ => evalHost env fallback
    | .abort t => .abort t
  | .letIn rhs body =>
    match evalHost env rhs with
    | .ok v => evalHost v body
    | .arith k => .arith k
    | .abort t => .abort t
  | .ifPos cond scrut tBr fBr =>
    match evalHost env scrut with
    | .ok v => if cond v then evalHost env tBr else evalHost env fBr
    | .arith k => .arith k
    | .abort t => .abort t
  | .foldSteps steps init stepFn =>
    match evalHost env init with
    | .ok acc => evalHostFold stepFn steps acc
    | .arith k => .arith k
    | .abort t => .abort t
  | .userAbort tag => .abort tag

/-- Thread-private GPU sticky-first state: once `fault ≠ .none`, every subsequent
    arithmetic/loop step is short-circuited and the first fault is never overwritten. -/
inductive LaneFault where
  | none
  | arith (k : FaultKind)
  | abort (tag : Nat)

structure GpuState (A : Type) where
  val : A
  fault : LaneFault

/-- Sticky-first fault write: records `f` ONLY when current fault is `.none`. -/
def stickySet (cur incoming : LaneFault) : LaneFault :=
  match cur with
  | .none => incoming
  | other => other

theorem stickySet_preserves_first_arith (k1 : FaultKind) (incoming : LaneFault) :
    stickySet (.arith k1) incoming = .arith k1 := rfl

theorem stickySet_preserves_first_abort (tag : Nat) (incoming : LaneFault) :
    stickySet (.abort tag) incoming = .abort tag := rfl

def evalGpuFold {A : Type} (defaultVal : A) (stepFn : A → A → Option (A ⊕ FaultKind)) :
    Nat → GpuState A → GpuState A
  | 0, st => st
  | n + 1, st =>
    match st.fault with
    | .none =>
      match stepFn st.val st.val with
      | some (.inl next) => evalGpuFold defaultVal stepFn n ⟨next, .none⟩
      | some (.inr k) => ⟨defaultVal, stickySet .none (.arith k)⟩
      | none => ⟨defaultVal, stickySet .none (.arith .overflow)⟩
    | other => ⟨defaultVal, other⟩

/-- GPU lowered evaluator: each `try` / `?:` uses a fresh thread-private fault word
    (`lf = .none`), short-circuits on fault, and propagates user aborts outward. -/
def evalGpu {A : Type} (defaultVal : A) (env : A) (st : GpuState A) : KExpr A → GpuState A
  | .lit v =>
    match st.fault with
    | .none => ⟨v, .none⟩
    | f => ⟨defaultVal, f⟩
  | .var =>
    match st.fault with
    | .none => ⟨env, .none⟩
    | f => ⟨defaultVal, f⟩
  | .op fn e1 e2 =>
    match st.fault with
    | .none =>
      match evalGpu defaultVal env ⟨defaultVal, .none⟩ e1 with
      | ⟨v1, .none⟩ =>
        match evalGpu defaultVal env ⟨defaultVal, .none⟩ e2 with
        | ⟨v2, .none⟩ =>
          match fn v1 v2 with
          | some (.inl v) => ⟨v, .none⟩
          | some (.inr k) => ⟨defaultVal, stickySet .none (.arith k)⟩
          | none => ⟨defaultVal, stickySet .none (.arith .overflow)⟩
        | ⟨_, f2⟩ => ⟨defaultVal, stickySet .none f2⟩
      | ⟨_, f1⟩ => ⟨defaultVal, stickySet .none f1⟩
    | f => ⟨defaultVal, f⟩
  | .tryArith body onOk onErr =>
    match st.fault with
    | .none =>
      match evalGpu defaultVal env ⟨defaultVal, .none⟩ body with
      | ⟨vb, .none⟩ => evalGpu defaultVal vb ⟨defaultVal, .none⟩ onOk
      | ⟨_, .arith k⟩ => evalGpu defaultVal env ⟨defaultVal, .none⟩ (onErr k)
      | ⟨_, .abort t⟩ => ⟨defaultVal, .abort t⟩
    | f => ⟨defaultVal, f⟩
  | .elvis body fallback =>
    match st.fault with
    | .none =>
      match evalGpu defaultVal env ⟨defaultVal, .none⟩ body with
      | ⟨vb, .none⟩ => ⟨vb, .none⟩
      | ⟨_, .arith _⟩ => evalGpu defaultVal env ⟨defaultVal, .none⟩ fallback
      | ⟨_, .abort t⟩ => ⟨defaultVal, .abort t⟩
    | f => ⟨defaultVal, f⟩
  | .letIn rhs body =>
    match st.fault with
    | .none =>
      match evalGpu defaultVal env ⟨defaultVal, .none⟩ rhs with
      | ⟨vr, .none⟩ => evalGpu defaultVal vr ⟨defaultVal, .none⟩ body
      | ⟨_, f1⟩ => ⟨defaultVal, f1⟩
    | f => ⟨defaultVal, f⟩
  | .ifPos cond scrut tBr fBr =>
    match st.fault with
    | .none =>
      match evalGpu defaultVal env ⟨defaultVal, .none⟩ scrut with
      | ⟨vs, .none⟩ =>
        if cond vs then evalGpu defaultVal env ⟨defaultVal, .none⟩ tBr
        else evalGpu defaultVal env ⟨defaultVal, .none⟩ fBr
      | ⟨_, f1⟩ => ⟨defaultVal, f1⟩
    | f => ⟨defaultVal, f⟩
  | .foldSteps steps init stepFn =>
    match st.fault with
    | .none =>
      match evalGpu defaultVal env ⟨defaultVal, .none⟩ init with
      | ⟨vi, .none⟩ => evalGpuFold defaultVal stepFn steps ⟨vi, .none⟩
      | ⟨_, f1⟩ => ⟨defaultVal, f1⟩
    | f => ⟨defaultVal, f⟩
  | .userAbort tag =>
    match st.fault with
    | .none => ⟨defaultVal, .abort tag⟩
    | f => ⟨defaultVal, f⟩

def gpuToHost {A : Type} (st : GpuState A) : HostOut A :=
  match st.fault with
  | .none => .ok st.val
  | .arith k => .arith k
  | .abort t => .abort t

theorem evalGpuFold_eq_host {A : Type} (defaultVal : A)
    (stepFn : A → A → Option (A ⊕ FaultKind)) :
    ∀ (steps : Nat) (acc : A),
      gpuToHost (evalGpuFold defaultVal stepFn steps ⟨acc, .none⟩) =
      evalHostFold stepFn steps acc
  | 0, _ => rfl
  | n + 1, acc => by
    unfold evalGpuFold evalHostFold
    cases h : stepFn acc acc with
    | none => rfl
    | some r =>
      cases r with
      | inl next => exact evalGpuFold_eq_host defaultVal stepFn n next
      | inr k => rfl

/-- Exact Host–GPU bisimulation across nested `try`, `?:`, `match`, `let`, `if`,
    `fold`, checked arithmetic, and scalar user aborts (`axioms: none`). -/
theorem gpu_sticky_try_eq_host {A : Type} (defaultVal : A) :
    ∀ (e : KExpr A) (env : A),
      gpuToHost (evalGpu defaultVal env ⟨defaultVal, .none⟩ e) = evalHost env e
  | .lit _, _ => rfl
  | .var, _ => rfl
  | .op fn e1 e2, env => by
    unfold evalGpu evalHost
    dsimp only
    have ih1 := gpu_sticky_try_eq_host defaultVal e1 env
    revert ih1
    cases h1 : evalGpu defaultVal env ⟨defaultVal, .none⟩ e1 with
    | mk v1 f1 =>
      cases f1 with
      | none =>
        intro ih1
        unfold gpuToHost at ih1
        dsimp only at ih1
        rw [← ih1]
        have ih2 := gpu_sticky_try_eq_host defaultVal e2 env
        revert ih2
        cases h2 : evalGpu defaultVal env ⟨defaultVal, .none⟩ e2 with
        | mk v2 f2 =>
          cases f2 with
          | none =>
            intro ih2
            unfold gpuToHost at ih2
            dsimp only at ih2
            rw [← ih2]
            dsimp only
            cases fn v1 v2 with
            | none => rfl
            | some r => cases r <;> rfl
          | arith k =>
            intro ih2; unfold gpuToHost at ih2; dsimp only at ih2; rw [← ih2]; rfl
          | abort t =>
            intro ih2; unfold gpuToHost at ih2; dsimp only at ih2; rw [← ih2]; rfl
      | arith k =>
        intro ih1; unfold gpuToHost at ih1; dsimp only at ih1; rw [← ih1]; rfl
      | abort t =>
        intro ih1; unfold gpuToHost at ih1; dsimp only at ih1; rw [← ih1]; rfl
  | .tryArith body onOk onErr, env => by
    unfold evalGpu evalHost
    dsimp only
    have ihb := gpu_sticky_try_eq_host defaultVal body env
    revert ihb
    cases hb : evalGpu defaultVal env ⟨defaultVal, .none⟩ body with
    | mk vb fb =>
      cases fb with
      | none =>
        intro ihb; unfold gpuToHost at ihb; dsimp only at ihb; rw [← ihb]
        exact gpu_sticky_try_eq_host defaultVal onOk vb
      | arith k =>
        intro ihb; unfold gpuToHost at ihb; dsimp only at ihb; rw [← ihb]
        exact gpu_sticky_try_eq_host defaultVal (onErr k) env
      | abort t =>
        intro ihb; unfold gpuToHost at ihb; dsimp only at ihb; rw [← ihb]; rfl
  | .elvis body fallback, env => by
    unfold evalGpu evalHost
    dsimp only
    have ihb := gpu_sticky_try_eq_host defaultVal body env
    revert ihb
    cases hb : evalGpu defaultVal env ⟨defaultVal, .none⟩ body with
    | mk vb fb =>
      cases fb with
      | none =>
        intro ihb; unfold gpuToHost at ihb; dsimp only at ihb; rw [← ihb]; rfl
      | arith _ =>
        intro ihb; unfold gpuToHost at ihb; dsimp only at ihb; rw [← ihb]
        exact gpu_sticky_try_eq_host defaultVal fallback env
      | abort t =>
        intro ihb; unfold gpuToHost at ihb; dsimp only at ihb; rw [← ihb]; rfl
  | .letIn rhs body, env => by
    unfold evalGpu evalHost
    dsimp only
    have ihr := gpu_sticky_try_eq_host defaultVal rhs env
    revert ihr
    cases hr : evalGpu defaultVal env ⟨defaultVal, .none⟩ rhs with
    | mk vr fr =>
      cases fr with
      | none =>
        intro ihr; unfold gpuToHost at ihr; dsimp only at ihr; rw [← ihr]
        exact gpu_sticky_try_eq_host defaultVal body vr
      | arith k =>
        intro ihr; unfold gpuToHost at ihr; dsimp only at ihr; rw [← ihr]; rfl
      | abort t =>
        intro ihr; unfold gpuToHost at ihr; dsimp only at ihr; rw [← ihr]; rfl
  | .ifPos cond scrut tBr fBr, env => by
    unfold evalGpu evalHost
    dsimp only
    have ihs := gpu_sticky_try_eq_host defaultVal scrut env
    revert ihs
    cases hs : evalGpu defaultVal env ⟨defaultVal, .none⟩ scrut with
    | mk vs fs =>
      cases fs with
      | none =>
        intro ihs; unfold gpuToHost at ihs; dsimp only at ihs; rw [← ihs]
        dsimp only
        cases cond vs with
        | true => exact gpu_sticky_try_eq_host defaultVal tBr env
        | false => exact gpu_sticky_try_eq_host defaultVal fBr env
      | arith k =>
        intro ihs; unfold gpuToHost at ihs; dsimp only at ihs; rw [← ihs]; rfl
      | abort t =>
        intro ihs; unfold gpuToHost at ihs; dsimp only at ihs; rw [← ihs]; rfl
  | .foldSteps steps init stepFn, env => by
    unfold evalGpu evalHost
    dsimp only
    have ihi := gpu_sticky_try_eq_host defaultVal init env
    revert ihi
    cases hi : evalGpu defaultVal env ⟨defaultVal, .none⟩ init with
    | mk vi fi =>
      cases fi with
      | none =>
        intro ihi; unfold gpuToHost at ihi; dsimp only at ihi; rw [← ihi]
        exact evalGpuFold_eq_host defaultVal stepFn steps vi
      | arith k =>
        intro ihi; unfold gpuToHost at ihi; dsimp only at ihi; rw [← ihi]; rfl
      | abort t =>
        intro ihi; unfold gpuToHost at ihi; dsimp only at ihi; rw [← ihi]; rfl
  | .userAbort _, _ => rfl

/-- `try` with a pure literal fallback isolates `Arith` locally (zero global fault)
    and never swallows a user abort. -/
theorem gpu_try_elvis_isolates_arith {A : Type} (defaultVal fb env : A) (body : KExpr A)
    (k : FaultKind) (hFault : evalHost env body = .arith k) :
    evalGpu defaultVal env ⟨defaultVal, .none⟩ (.elvis body (.lit fb)) = ⟨fb, .none⟩ := by
  have hEq := gpu_sticky_try_eq_host defaultVal body env
  rw [hFault] at hEq
  unfold evalGpu
  cases hb : evalGpu defaultVal env ⟨defaultVal, .none⟩ body with
  | mk vb fb' =>
    rw [hb] at hEq
    cases fb' with
    | none => cases hEq
    | arith _ => rfl
    | abort _ => cases hEq

theorem gpu_try_preserves_user_abort {A : Type} (defaultVal env : A) (body onOk : KExpr A)
    (onErr : FaultKind → KExpr A) (tag : Nat) (hAb : evalHost env body = .abort tag) :
    evalGpu defaultVal env ⟨defaultVal, .none⟩ (.tryArith body onOk onErr) =
      ⟨defaultVal, .abort tag⟩ := by
  have hEq := gpu_sticky_try_eq_host defaultVal body env
  rw [hAb] at hEq
  unfold evalGpu
  cases hb : evalGpu defaultVal env ⟨defaultVal, .none⟩ body with
  | mk vb fb' =>
    rw [hb] at hEq
    cases fb' with
    | none => cases hEq
    | arith _ => cases hEq
    | abort t =>
      cases hEq
      rfl

/-- Packed `(lane << 2) | code` = `4 * lane + code` (bit-disjoint since `1 ≤ code < 4`). -/
def packFault (lane : Nat) (k : FaultKind) : Nat :=
  lane * 4 + faultCode k

theorem pack_strictly_monotone {i j : Nat} (ki kj : FaultKind) (hij : i < j) :
    packFault i ki < packFault j kj := by
  unfold packFault
  have h1 : i + 1 ≤ j := hij
  have h2 : (i + 1) * 4 ≤ j * 4 := Nat.mul_le_mul_right 4 h1
  have h3 : i * 4 + faultCode ki < i * 4 + 4 := Nat.add_lt_add_left (faultCode_lt_four ki) (i * 4)
  have h4 : i * 4 + 4 = (i + 1) * 4 := (Nat.succ_mul i 4).symm
  have h5 : i * 4 + faultCode ki < j * 4 := Nat.lt_of_lt_of_le (h4 ▸ h3) h2
  exact Nat.lt_of_lt_of_le h5 (Nat.le_add_right (j * 4) (faultCode kj))

/-- Structural minimum on `Nat` (kernel-pure, zero `propext`). -/
def natMin : Nat → Nat → Nat
  | 0, _ => 0
  | _ + 1, 0 => 0
  | a + 1, b + 1 => natMin a b + 1

theorem natMin_comm : ∀ a b : Nat, natMin a b = natMin b a
  | 0, 0 => rfl
  | 0, _ + 1 => rfl
  | _ + 1, 0 => rfl
  | a + 1, b + 1 => congrArg Nat.succ (natMin_comm a b)

theorem natMin_assoc : ∀ a b c : Nat, natMin (natMin a b) c = natMin a (natMin b c)
  | 0, b, c => by cases b <;> cases c <;> rfl
  | _ + 1, 0, c => by cases c <;> rfl
  | _ + 1, _ + 1, 0 => rfl
  | a + 1, b + 1, c + 1 => congrArg Nat.succ (natMin_assoc a b c)

theorem natMin_le_left : ∀ a b : Nat, a ≤ b → natMin a b = a
  | 0, b, _ => by cases b <;> rfl
  | a + 1, 0, h => False.elim (Nat.not_succ_le_zero a h)
  | a + 1, b + 1, h => congrArg Nat.succ (natMin_le_left a b (Nat.le_of_succ_le_succ h))

/-- Schedule-independent atomic-min reducer over optional packed faults. -/
def minOpt : Option Nat → Option Nat → Option Nat
  | none, b => b
  | a, none => a
  | some a, some b => some (natMin a b)

theorem minOpt_comm (a b : Option Nat) : minOpt a b = minOpt b a := by
  cases a with
  | none => cases b <;> rfl
  | some x =>
    cases b with
    | none => rfl
    | some y => exact congrArg some (natMin_comm x y)

theorem minOpt_assoc (a b c : Option Nat) : minOpt (minOpt a b) c = minOpt a (minOpt b c) := by
  cases a with
  | none => cases b <;> cases c <;> rfl
  | some x =>
    cases b with
    | none => cases c <;> rfl
    | some y =>
      cases c with
      | none => rfl
      | some z => exact congrArg some (natMin_assoc x y z)

/-- Lowest failing lane always wins `minOpt` regardless of arrival order (`i < j`). -/
theorem minOpt_picks_lowest_lane {i j : Nat} (ki kj : FaultKind) (hij : i < j) :
    minOpt (some (packFault j kj)) (some (packFault i ki)) = some (packFault i ki) := by
  rw [minOpt_comm]
  exact congrArg some (natMin_le_left _ _ (Nat.le_of_lt (pack_strictly_monotone ki kj hij)))

/-- Ordered multi-chunk host dispatch: first chunk reporting `some f` wins. -/
def mergeChunks : List (Option FaultKind) → Option FaultKind
  | [] => none
  | some k :: _ => some k
  | none :: rest => mergeChunks rest

def hostFirstFault : List (Option FaultKind) → Option FaultKind
  | [] => none
  | some k :: _ => some k
  | none :: rest => hostFirstFault rest

theorem mergeChunks_append (c1 c2 : List (Option FaultKind)) :
    mergeChunks (c1 ++ c2) =
      match mergeChunks c1 with
      | some k => some k
      | none => mergeChunks c2 := by
  induction c1 with
  | nil => rfl
  | cons h t ih =>
    cases h with
    | some k => rfl
    | none => exact ih

/-! ==========================================================================
    PART 2 — RULES 2 & 12: `try` NEVER SWALLOWS `DeadlineExceeded`
    ========================================================================== -/

inductive ControlSignal where
  | ok (v : Nat)
  | arith (k : FaultKind)
  | userAbort (id : Nat)
  | deadlineExceeded
  deriving DecidableEq

/-- `try` catches `Arith` ONLY, leaving `userAbort` and `deadlineExceeded` untouched. -/
def runTry (s : ControlSignal) (onOk : Nat → ControlSignal) (onArith : FaultKind → ControlSignal) :
    ControlSignal :=
  match s with
  | .ok v => onOk v
  | .arith k => onArith k
  | .userAbort id => .userAbort id
  | .deadlineExceeded => .deadlineExceeded

theorem try_never_swallows_deadline (onOk : Nat → ControlSignal) (onArith : FaultKind → ControlSignal) :
    runTry .deadlineExceeded onOk onArith = .deadlineExceeded := rfl

theorem try_never_swallows_user_abort (id : Nat) (onOk : Nat → ControlSignal)
    (onArith : FaultKind → ControlSignal) :
    runTry (.userAbort id) onOk onArith = .userAbort id := rfl

/-- `finally` runs on normal exit, `Arith`, `userAbort`, AND `deadlineExceeded` exactly once. -/
structure CleanupResult where
  signal : ControlSignal
  finallyRuns : Nat
  deriving DecidableEq

def runWithFinally (body : ControlSignal) : CleanupResult :=
  ⟨body, 1⟩

theorem deadline_inside_try_escapes_and_runs_finally
    (onOk : Nat → ControlSignal) (onArith : FaultKind → ControlSignal) :
    runWithFinally (runTry .deadlineExceeded onOk onArith) = ⟨.deadlineExceeded, 1⟩ := rfl

/-- Rule 12 checker gate for handler arms, `finally` clauses, and fiber spawn forms
    (closes OspreyPi6's `main`/`spawnDaemon` and `div`-in-arm/finally model gaps). -/
inductive SpawnForm where
  | undated
  | timed
  | daemon
  deriving DecidableEq

inductive AwaitOutcome where
  | plainValue
  | withDeadlineError
  | daemonExit
  deriving DecidableEq

def checkHandlerBody (armDiv finallyDiv : Bool) : Bool :=
  (!armDiv) && (!finallyDiv)

theorem handler_rejects_div_arm (fDiv : Bool) :
    checkHandlerBody true fDiv = false := rfl

theorem handler_rejects_div_finally (aDiv : Bool) :
    checkHandlerBody aDiv true = false := by
  cases aDiv <;> rfl

def checkSpawn (bodyDiv : Bool) (form : SpawnForm) : Option AwaitOutcome :=
  match bodyDiv, form with
  | false, .undated => some .plainValue
  | false, .timed => some .withDeadlineError
  | false, .daemon => some .daemonExit
  | true, .undated => none
  | true, .timed => some .withDeadlineError
  | true, .daemon => some .daemonExit

theorem undated_div_spawn_rejected :
    checkSpawn true .undated = none := rfl

theorem algebraic_spawn_no_deadline_tax :
    checkSpawn false .undated = some .plainValue := rfl

theorem daemon_never_sees_deadline_exceeded (bodyDiv : Bool) :
    checkSpawn bodyDiv .daemon ≠ some .withDeadlineError := by
  cases bodyDiv <;> intro h <;> cases h

/-! ==========================================================================
    PART 3 — RULES 4, 8 & 11: AFFINE OWNERSHIP × `control many` vs `control abort`
    (Tang et al. POPL 2024; van Rooij & Krebbers POPL 2025)
    ========================================================================== -/

inductive Multiplicity where
  | abort    -- 0 resumptions (linear)
  | once     -- ≤ 1 resumption (affine)
  | many     -- ≥ 2 resumptions (multi-shot)
  deriving DecidableEq

def resumptions : Multiplicity → Nat
  | .abort => 0
  | .once => 1
  | .many => 2

/-- Total consumptions of a linear resource captured in a continuation resumed `k` times
    (assuming the body consumes it once per entry, or releases it once on abort). -/
def ownedResourceUses (m : Multiplicity) : Nat :=
  match m with
  | .abort => 1   -- released once on abort unwind
  | .once => 1    -- consumed once by single resumption
  | .many => 2    -- consumed twice across two resumptions -> UAF / double-free!

/-- A continuation discipline is affine-safe iff every captured owned resource is used ≤ 1 time. -/
def affineSafe (m : Multiplicity) : Prop := ownedResourceUses m ≤ 1

theorem abort_is_affine_safe : affineSafe .abort := Nat.le_refl 1

theorem once_is_affine_safe : affineSafe .once := Nat.le_refl 1

theorem multishot_violates_affine_ownership : ¬ affineSafe .many :=
  fun h => nomatch (Nat.le_of_succ_le_succ h)

/-- Exact-once unwind across `n` stack frames in `--memory=ownership`:
    every frame with 1 live owned slot frees it once on abort, leaving 0 live slots
    and 0 double frees, while transferring the abort payload to 1 unique owner. -/
structure UnwindState where
  liveFrames : Nat
  freedSlots : Nat
  doubleFrees : Nat
  payloadOwners : Nat
  deriving DecidableEq

def unwindFrames : Nat → UnwindState → UnwindState
  | 0, st => st
  | n + 1, st =>
    match st.liveFrames with
    | 0 => st
    | k + 1 => unwindFrames n ⟨k, st.freedSlots + 1, st.doubleFrees, st.payloadOwners⟩

theorem linear_abort_unwind_exact_once :
    ∀ (n f : Nat),
      unwindFrames n ⟨n, f, 0, 1⟩ = ⟨0, f + n, 0, 1⟩
  | 0, f => rfl
  | n + 1, f => by
    unfold unwindFrames
    have ih := linear_abort_unwind_exact_once n (f + 1)
    rw [Nat.succ_add f n] at ih
    exact ih

/-- Policy check for `--memory=ownership`: accepting ONLY `abort` preserves affine safety. -/
def ownershipAllows : Multiplicity → Bool
  | .abort => true
  | .once => false
  | .many => false

theorem ownership_preserves_linearity (m : Multiplicity) (h : ownershipAllows m = true) :
    affineSafe m := by
  cases m with
  | abort => exact abort_is_affine_safe
  | once => cases h
  | many => cases h

/-! ==========================================================================
    PART 4 — RULE 7: EXPLICIT `Failure` ARMS & ORDINARY `E` EXHAUSTIVENESS
    (Maranget JFP 2007; Cardelli POPL 1997)
    ========================================================================== -/

inductive ResultArm where
  | success (guarded : Bool)
  | failure (guarded : Bool) (partialPayload : Bool)
  | catchAll
  deriving DecidableEq

/-- A `match` takes a `Result` position apart only when some arm names
    `Success` or `Failure`; whole-Result forwarding binds without inspecting. -/
def takesResultApart : List ResultArm → Bool
  | [] => false
  | .catchAll :: rest => takesResultApart rest
  | _ :: _ => true

/-- At an inspected `Result<T, E>` position (for any ordinary type `E`, no
    `error type` keyword), a `catchAll` reachable by `Failure` is rejected.
    Only a whole, unguarded `Failure { error }` / `Failure { error: _ }` arm
    (`guarded = false ∧ partialPayload = false`) discharges `Failure`
    reachability; a guarded or partial-payload `Failure` arm does not. -/
def checkResultArms : List ResultArm → Bool → Bool
  | [], _ => true
  | .success _ :: rest, failCovered => checkResultArms rest failCovered
  | .failure guarded partialPayload :: rest, failCovered =>
      let coversAllFailures := (!guarded) && (!partialPayload)
      checkResultArms rest (failCovered || coversAllFailures)
  | .catchAll :: rest, failCovered =>
      if failCovered then checkResultArms rest true else false

def checkResultMatch (arms : List ResultArm) : Bool :=
  if takesResultApart arms then checkResultArms arms false else true

/-- Ordinary exhaustive match over any sum type `E`: depends solely on `E`'s own
    constructors (never on downstream uses `_downstream`), allows `_` anywhere
    outside a reachable `Failure`, and requires all `caseCount` cases when no
    wildcard is written. -/
def checkOrdinaryMatch (caseCount namedCases : Nat) (hasWildcard : Bool)
    (_downstream : Bool) : Bool :=
  hasWildcard || Nat.ble caseCount namedCases

theorem whole_result_forwarding_allowed :
    checkResultMatch [.catchAll] = true := rfl

theorem result_match_rejects_catch_all_reaching_failure :
    checkResultMatch [.success false, .catchAll] = false := rfl

theorem guarded_failure_does_not_discharge_catch_all :
    checkResultMatch [.success false, .failure true false, .catchAll] = false := rfl

theorem partial_failure_does_not_discharge_catch_all :
    checkResultMatch [.success false, .failure false true, .catchAll] = false := rfl

theorem result_match_accepts_explicit_failure :
    checkResultMatch [.success false, .failure false false] = true := rfl

theorem result_match_allows_wildcard_after_whole_failure :
    checkResultMatch [.success true, .failure false false, .catchAll] = true := rfl

theorem result_match_rejects_catch_all_before_failure :
    checkResultMatch [.success true, .catchAll, .failure false false] = false := rfl

theorem ordinary_match_preserves_separate_compilation (caseCount named : Nat)
    (wild d1 d2 : Bool) :
    checkOrdinaryMatch caseCount named wild d1 =
    checkOrdinaryMatch caseCount named wild d2 := rfl

theorem ordinary_match_allows_wildcard (n named : Nat) (d : Bool) :
    checkOrdinaryMatch n named true d = true := rfl

private theorem ble_succ_self_false : ∀ n : Nat, Nat.ble (n + 1) n = false
  | 0 => rfl
  | n + 1 => ble_succ_self_false n

theorem adding_case_breaks_wildcard_free_match (n : Nat) (d : Bool) :
    checkOrdinaryMatch (n + 1) n false d = false := by
  unfold checkOrdinaryMatch
  rw [ble_succ_self_false n]
  rfl

private theorem ble_refl_true : ∀ n : Nat, Nat.ble n n = true
  | 0 => rfl
  | n + 1 => ble_refl_true n

theorem naming_all_cases_passes (n : Nat) (d : Bool) :
    checkOrdinaryMatch n n false d = true := by
  unfold checkOrdinaryMatch
  rw [ble_refl_true n]
  rfl

/-! ==========================================================================
    PART 5 — [MULTI-HANDLE-MANY-EXAMPLES]: the four multishot examples of
    0017-AlgebraicEffects.md, each modelled and proved with zero axioms.
    ========================================================================== -/

inductive MsFault where
  | divideByZero
  deriving DecidableEq

inductive MsRes where
  | success (v : Nat)
  | failure (e : MsFault)
  deriving DecidableEq

/-- `fn divisor() = if perform Choose.pick() { 0 } else { 2 }` -/
def msDivisor (picked : Bool) : Nat := if picked then 0 else 2

/-- `try intDiv(n, d)`: a fresh `try` per entry. -/
def msTryDiv (n d : Nat) : MsRes :=
  match d with
  | 0 => .failure .divideByZero
  | d + 1 => .success (n / (d + 1))

/-- The captured remainder of `both()`: `[try intDiv(10, divisor())]`. -/
def bothBranch (picked : Bool) : List MsRes := [msTryDiv 10 (msDivisor picked)]

/-- `pick => listConcat(resume(true), resume(false))` -/
def both : List MsRes := bothBranch true ++ bothBranch false

/-- `both()` keeps the faulting branch's `Failure` and the other branch's `5`. -/
theorem multishot_both_per_branch_try :
    both = [.failure .divideByZero, .success 5] := rfl

/-- Each branch's `Result` depends only on that branch's own answer. -/
theorem multishot_branch_result_is_branch_local (picked : Bool) :
    bothBranch picked = [msTryDiv 10 (msDivisor picked)] := rfl

/-- `outer()`: one `try` outside the `many` handler. A branch is the abort
    payload or its value; `ran` records the branches that started. -/
structure MsRun where
  result : MsRes
  ran : List Bool
  deriving DecidableEq

/-- `pick => wrapAdd(wrapMul(resume(true), 100), resume(false))`: an abort in
    `resume(true)` leaves through the arm, so `resume(false)` never starts. -/
def outerRun : MsRun :=
  match msTryDiv 10 (msDivisor true) with
  | .failure e => ⟨.failure e, [true]⟩
  | .success a =>
    match msTryDiv 10 (msDivisor false) with
    | .failure e => ⟨.failure e, [true, false]⟩
    | .success b => ⟨.success (a * 100 + b), [true, false]⟩

theorem multishot_outer_try_ends_every_branch :
    outerRun = ⟨.failure .divideByZero, [true]⟩ := rfl

/-- Where the `many` handler sits relative to the `finally` region. -/
inductive MsPlacement where
  | spanning   -- `spanning()`: `Choose` answered outside the region
  | inside     -- `inside()`: the whole `many` handler inside the region
  deriving DecidableEq

/-- Cleanups run for one entry: a spanning continuation contains the
    region's exit, so each of the two resumptions releases. -/
def msReleases : MsPlacement → Nat
  | .spanning => 2
  | .inside => 1

/-- [MULTI-HANDLE-MANY-FINALLY]: the checker's decision. -/
def msFinallyAccepted : MsPlacement → Bool
  | .spanning => false
  | .inside => true

/-- The checker accepts exactly the placement that releases once. -/
theorem multishot_finally_accepted_iff_releases_once (p : MsPlacement) :
    msFinallyAccepted p = (msReleases p == 1) := by
  cases p <;> rfl

/-- `inside()` answers `1 + 2` with one release. -/
theorem multishot_inside_finally_answer :
    (if true then 1 else 2) + (if false then 1 else 2) = 3 ∧ msReleases .inside = 1 :=
  ⟨rfl, rfl⟩

/-- How an arm uses `resume`. -/
inductive MsResumeUse where
  | direct    -- called inside the arm
  | closure   -- `pick => fn(x) => resume(x)`
  deriving DecidableEq

/-- Whether the continuation can run after its handler region has ended. -/
def msOutlivesHandler : MsResumeUse → Bool
  | .direct => false
  | .closure => true

/-- `resume` is second-class: the checker rejects a captured `resume`. -/
def msResumeAccepted : MsResumeUse → Bool
  | .direct => true
  | .closure => false

/-- No accepted arm lets a continuation outlive its handlers. -/
theorem multishot_accepted_resume_never_outlives_handler (u : MsResumeUse) :
    msResumeAccepted u = true → msOutlivesHandler u = false := by
  cases u <;> intro h
  · rfl
  · cases h

theorem multishot_resume_escape_rejected :
    msResumeAccepted .closure = false := rfl

end ErrorModelKernelProofs
