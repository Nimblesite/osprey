/- [ERR-MODEL-SEVEN] Proofs for the Draft 7 spec-consistency audit (`axioms: none`).
   Replayed on `check-batch.{gc,arc,wasm}` via `verify_osprey_kernel.sh` (`rfl`/`cases`/`injection`/induction only).
   1. [ERR-RESULT-FORMAT]/[TESTING-EQUALITY]: injective `Result` rendering; bare `T` promotes to `Success`.
   2. [BOOL-COMPARE-OPERANDS]/[BUILTIN-STRUCTURAL-EQUALS]: `==` rejects `Result`; `structuralEquals` sound.
   3. [BUILTIN-WEBSOCKET]/[HTTP-SERVER]: sentinel-free handle table; dead handle fails; close idempotent.
   4. [BUILTIN-INPUT]: `input()` returns `Some` per line, `None` only at EOF.
   5. [MULTI-COST]/[TARGET-CAPS]/[STAGE-WASM]: abort needs no continuation capture on any target.
   6. [FLAVOR-DART-THROW]: an abort handler never intercepts another effect's abort.
   7. [ERR-DEADLINE]: dead waits diverge without deadline and hit `DeadlineExceeded` with one.
   8. [ERR-LINT-UNUSED]: discarding a `Result` warns by default.
   9. [CANCEL-JOIN]: cancellation unwinds every awaiter to `main`, running each finalizer once.
  10. [ERR-RESULT]/[BUILTIN-STRING-REPEAT]: `Option<out T>` variance; `repeat(s, 0)` is `Success ""`.
  11. [ARITH-EFFECT]/[BUILTIN-INTDIV]: int `/` answers `float` (never overflows); `intDiv` overflows at `MIN / -1`.
  12. [ERR-RESULT]: the compiler's `Error { message }` and the model's `failure` are a match-preserving bijection. -/

namespace SpecConsistency

/-! ## Shared `Result` / `Option` model -/

inductive Res (T E : Type) where
  | success : T → Res T E
  | failure : E → Res T E

inductive Opt (T : Type) where
  | some : T → Opt T
  | none : Opt T

/-! ## 1. Rendering is injective — [ERR-RESULT-FORMAT], [TESTING-EQUALITY] -/

/-- Rendered text as tokens: `0` = `Success(`, `1` = `Error(`, `2` = `)`. -/
def tokSuccess : Nat := 0
def tokFailure : Nat := 1
def tokClose : Nat := 2

/-- `Success(<value>)` / `Error(<error>)`, each payload at its own type. -/
def render {T E : Type} (rt : T → List Nat) (re : E → List Nat) : Res T E → List Nat
  | .success v => tokSuccess :: (rt v ++ [tokClose])
  | .failure e => tokFailure :: (re e ++ [tokClose])

theorem append_single_cancel (c : Nat) :
    ∀ (a b : List Nat), a ++ [c] = b ++ [c] → a = b
  | [], [], _ => rfl
  | [], _ :: [], h => by injection h with _ h2; injection h2
  | [], _ :: _ :: _, h => by injection h with _ h2; injection h2
  | _ :: [], [], h => by injection h with _ h2; injection h2
  | _ :: _ :: _, [], h => by injection h with _ h2; injection h2
  | x :: xs, y :: ys, h => by
      injection h with hxy hrest
      rw [hxy, append_single_cancel c xs ys hrest]

/-- Two `Result`s render alike only when they are the same value, so an
    assertion that compares renderings compares values ([TESTING-EQUALITY]). -/
theorem render_injective {T E : Type} (rt : T → List Nat) (re : E → List Nat)
    (hT : ∀ a b, rt a = rt b → a = b) (hE : ∀ a b, re a = re b → a = b) :
    ∀ (x y : Res T E), render rt re x = render rt re y → x = y
  | .success a, .success b, h => by
      injection h with _ h2
      rw [hT a b (append_single_cancel tokClose _ _ h2)]
  | .failure a, .failure b, h => by
      injection h with _ h2
      rw [hE a b (append_single_cancel tokClose _ _ h2)]
  | .success _, .failure _, h => by injection h with h1; injection h1
  | .failure _, .success _, h => by injection h with h1; injection h1

/-- [TESTING-BUILTIN-EXPECT]: beside a `Result<T, E>`, a bare `T` is its `Success`. -/
def promote {T E : Type} (v : T) : Res T E := .success v

theorem expect_bare_is_success {T E : Type} (rt : T → List Nat) (re : E → List Nat) (v : T) :
    render rt re (promote (E := E) v) = render rt re (.success v) := rfl

/-! ## 2. Comparing `Result`s — [BOOL-COMPARE-OPERANDS], [BUILTIN-STRUCTURAL-EQUALS] -/

/-- Operand types the checker sees for `==` ([BOOL-EQUALITY]). -/
inductive OperandTy where
  | int | float | string | bool | payloadFreeUnion
  | record | list | result
  deriving DecidableEq

def eqAccepted : OperandTy → Bool
  | .int | .float | .string | .bool | .payloadFreeUnion => true
  | .record | .list | .result => false

/-- `try a + b == r` cannot compare two `Result`s with `==` (0009, 0003, 0037). -/
theorem eq_rejects_result : eqAccepted .result = false := rfl

/-- `structuralEquals` on `Result`: same variant and equal payloads. -/
def seqRes {T E : Type} (eqT : T → T → Bool) (eqE : E → E → Bool) : Res T E → Res T E → Bool
  | .success a, .success b => eqT a b
  | .failure a, .failure b => eqE a b
  | _, _ => false

/-- Given sound and complete payload equalities, `structuralEquals` on a
    `Result` is `true` exactly when the two values are equal. -/
theorem seqRes_sound {T E : Type} (eqT : T → T → Bool) (eqE : E → E → Bool)
    (sT : ∀ a b, eqT a b = true → a = b) (sE : ∀ a b, eqE a b = true → a = b) :
    ∀ (x y : Res T E), seqRes eqT eqE x y = true → x = y
  | .success a, .success b, h => by rw [sT a b h]
  | .failure a, .failure b, h => by rw [sE a b h]
  | .success _, .failure _, h => Bool.noConfusion h
  | .failure _, .success _, h => Bool.noConfusion h

theorem seqRes_refl {T E : Type} (eqT : T → T → Bool) (eqE : E → E → Bool)
    (rT : ∀ a, eqT a a = true) (rE : ∀ a, eqE a a = true) :
    ∀ (x : Res T E), seqRes eqT eqE x x = true
  | .success a => rT a
  | .failure e => rE e

/-- A success never equals a failure, whatever the payloads. -/
theorem seqRes_success_failure {T E : Type} (eqT : T → T → Bool) (eqE : E → E → Bool)
    (a : T) (e : E) : seqRes eqT eqE (.success a) (.failure e) = false := rfl

inductive ArithKind where
  | overflow | divideByZero | remainderByZero
  deriving DecidableEq

/-- `type ArithFault = { kind: ArithKind }`: the fault carries no site. -/
structure ArithFault where
  kind : ArithKind

/-- One `try` over a sequence of arithmetic sites: each site either succeeds
    (`none`) or faults with a kind; the first fault ends the `try`. -/
def tryFirst : List (Opt ArithKind) → Res Unit ArithFault
  | [] => .success ()
  | .none :: rest => tryFirst rest
  | .some k :: _ => .failure { kind := k }

def clean : Nat → List (Opt ArithKind)
  | 0 => []
  | n + 1 => .none :: clean n

/-- The fault records its kind and nothing else: whichever site faults, the
    `try` answers the same value, so two same-kind faults are equal (0037). -/
theorem try_fault_forgets_site (k : ArithKind) (rest : List (Opt ArithKind)) :
    ∀ n : Nat, tryFirst (clean n ++ .some k :: rest) = .failure { kind := k }
  | 0 => rfl
  | n + 1 => try_fault_forgets_site k rest n

theorem same_kind_faults_equal (k : ArithKind) (m n : Nat) (r1 r2 : List (Opt ArithKind)) :
    tryFirst (clean m ++ .some k :: r1) = tryFirst (clean n ++ .some k :: r2) := by
  rw [try_fault_forgets_site k r1 m, try_fault_forgets_site k r2 n]

/-! ## 3. Handles never use sentinels — [BUILTIN-WEBSOCKET], [HTTP-SERVER] -/

/-- A handle table: `live h` says whether handle `h` names an open resource. -/
structure Handles where
  live : Nat → Bool
  next : Nat

inductive HandleFault where
  | invalidHandle

def openH (s : Handles) : Handles × Nat :=
  ({ live := fun h => if Nat.beq h s.next then true else s.live h, next := s.next + 1 }, s.next)

/-- `websocketSend` / `httpListen`: `Success 0` on a live handle, else `Error`. -/
def useH (s : Handles) (h : Nat) : Res Nat HandleFault :=
  if s.live h then .success 0 else .failure .invalidHandle

/-- `websocketClose`: releases the handle; closing a closed handle is `Success 0`. -/
def closeH (s : Handles) (h : Nat) : Handles × Res Nat HandleFault :=
  ({ s with live := fun k => if Nat.beq k h then false else s.live k }, .success 0)

theorem nat_beq_refl : ∀ n : Nat, Nat.beq n n = true
  | 0 => rfl
  | n + 1 => nat_beq_refl n

theorem open_then_use_succeeds (s : Handles) :
    useH (openH s).1 (openH s).2 = .success 0 := by
  show (if (if Nat.beq s.next s.next then true else s.live s.next) then _ else _) = _
  rw [nat_beq_refl]
  rfl

theorem use_after_close_fails (s : Handles) (h : Nat) :
    useH (closeH s h).1 h = .failure .invalidHandle := by
  show (if (if Nat.beq h h then false else s.live h) then _ else _) = _
  rw [nat_beq_refl]
  rfl

theorem close_is_idempotent (s : Handles) (h : Nat) :
    (closeH (closeH s h).1 h).2 = .success 0 ∧
    useH (closeH (closeH s h).1 h).1 h = .failure .invalidHandle :=
  ⟨rfl, use_after_close_fails _ h⟩

/-- No `Success` value can be confused with a failure: the old `-1` sentinel
    is gone because a `Error` is a different constructor, not an integer. -/
theorem failure_is_no_integer (n : Nat) :
    (Res.success n : Res Nat HandleFault) ≠ .failure .invalidHandle :=
  fun h => Res.noConfusion h

/-! ## 4. `input()` returns `Option<string>` — [BUILTIN-INPUT] -/

/-- Standard input as its remaining lines. -/
def input {L : Type} : List L → Opt L × List L
  | [] => (.none, [])
  | l :: rest => (.some l, rest)

/-- Read `n` lines, collecting each answer. -/
def readN {L : Type} : Nat → List L → List (Opt L)
  | 0, _ => []
  | n + 1, s => (input s).1 :: readN n (input s).2

def allSome {L : Type} : List L → List (Opt L)
  | [] => []
  | l :: rest => .some l :: allSome rest

/-- Reading one more line than the stream holds yields every line, then `None`. -/
theorem input_lines_then_none {L : Type} :
    ∀ (s : List L), readN (s.length + 1) s = allSome s ++ [.none]
  | [] => rfl
  | l :: rest => by
      show (Opt.some l) :: readN (rest.length + 1) rest = (Opt.some l) :: (allSome rest ++ [.none])
      rw [input_lines_then_none rest]

/-- `None` means end of input, never a failure. -/
theorem input_none_only_at_eof {L : Type} (s : List L) :
    (input s).1 = .none → s = [] := by
  cases s with
  | nil => intro _; rfl
  | cons l rest => intro h; exact Opt.noConfusion h

/-! ## 5. Abort needs no continuation — [MULTI-COST], [TARGET-CAPS], [STAGE-WASM] -/

/-- Expressions over `Nat` with tagged aborts and abort-only handlers. -/
inductive Ex where
  | lit : Nat → Ex
  | add : Ex → Ex → Ex
  | abort : Nat → Nat → Ex           -- effect tag, payload
  | handle : Nat → Ex → (Nat → Nat) → Ex  -- tag, body, arm answering the payload

def bindD (r : Except (Nat × Nat) Nat) (k : Nat → Except (Nat × Nat) Nat) :
    Except (Nat × Nat) Nat :=
  match r with
  | .error x => .error x
  | .ok v => k v

/-- A handler for effect `t`: answers its own abort with `arm`, forwards others. -/
def handleD (t : Nat) (arm : Nat → Nat) : Except (Nat × Nat) Nat → Except (Nat × Nat) Nat
  | .ok v => .ok v
  | .error (u, p) => if Nat.beq u t then .ok (arm p) else .error (u, p)

/-- Direct early exit: an abort is an `Except` value carrying (tag, payload). -/
def evalD : Ex → Except (Nat × Nat) Nat
  | .lit n => .ok n
  | .add a b => bindD (evalD a) (fun va => bindD (evalD b) (fun vb => .ok (va + vb)))
  | .abort t p => .error (t, p)
  | .handle t body arm => handleD t arm (evalD body)

/-- Continuation-capturing semantics: `perform` receives the rest of the
    computation `k` up to its handler, and an abort drops `k` unresumed. -/
def evalK : Ex → (Nat → Except (Nat × Nat) Nat) → Except (Nat × Nat) Nat
  | .lit n, k => k n
  | .add a b, k => evalK a (fun va => evalK b (fun vb => k (va + vb)))
  | .abort t p, _ => .error (t, p)
  | .handle t body arm, k => bindD (handleD t arm (evalK body .ok)) k

/-- The captured continuation is only ever applied to a normal answer: the
    capturing semantics is direct evaluation followed by `k`. -/
theorem evalK_eq_bind : ∀ (e : Ex) (k : Nat → Except (Nat × Nat) Nat),
    evalK e k = bindD (evalD e) k
  | .lit _, _ => rfl
  | .abort _ _, _ => rfl
  | .add a b, k => by
      show evalK a (fun va => evalK b (fun vb => k (va + vb))) =
        bindD (bindD (evalD a) (fun va => bindD (evalD b) (fun vb => .ok (va + vb)))) k
      rw [evalK_eq_bind a]
      cases evalD a with
      | error x => rfl
      | ok va =>
        show evalK b (fun vb => k (va + vb)) =
          bindD (bindD (evalD b) (fun vb => .ok (va + vb))) k
        rw [evalK_eq_bind b]
        cases evalD b <;> rfl
  | .handle t body arm, k => by
      show bindD (handleD t arm (evalK body .ok)) k = bindD (handleD t arm (evalD body)) k
      rw [evalK_eq_bind body]
      cases evalD body <;> rfl

/-- Whole programs agree: lowering `control abort` and `try` as early exit
    without capturing a continuation computes the same answer on every target. -/
theorem abort_needs_no_continuation (e : Ex) : evalK e .ok = evalD e := by
  rw [evalK_eq_bind]
  cases evalD e <;> rfl

/-! ## 6. Handlers catch only their own effect — [FLAVOR-DART-THROW] -/

theorem nat_beq_false_of_ne : ∀ (u t : Nat), (u = t → False) → Nat.beq u t = false
  | 0, 0, h => (h rfl).elim
  | 0, _ + 1, _ => rfl
  | _ + 1, 0, _ => rfl
  | u + 1, t + 1, h => nat_beq_false_of_ne u t (fun e => h (congrArg (· + 1) e))

/-- `try { throw x } on C catch` lowers to a handler for `C`'s abort effect; an
    abort of another effect passes through it unchanged. -/
theorem handler_passes_other_abort (t u p : Nat) (arm : Nat → Nat) (hne : u = t → False) :
    evalD (.handle t (.abort u p) arm) = .error (u, p) := by
  show handleD t arm (.error (u, p)) = _
  show (if Nat.beq u t then Except.ok (arm p) else .error (u, p)) = _
  rw [nat_beq_false_of_ne u t hne]
  rfl

theorem handler_catches_own_abort (t p : Nat) (arm : Nat → Nat) :
    evalD (.handle t (.abort t p) arm) = .ok (arm p) := by
  show handleD t arm (.error (t, p)) = _
  show (if Nat.beq t t then Except.ok (arm p) else .error (t, p)) = _
  rw [nat_beq_refl]
  rfl

/-! ## 7. Dead waits diverge; deadlines answer — [ERR-DEADLINE] -/

inductive DeadlineFault where
  | deadlineExceeded

/-- One scheduler step per unit of fuel; `ready` says whether a queued fiber
    satisfies the wait; `left` is the ticks remaining before the deadline
    (`none` = no deadline). The outer `none` means "still waiting". -/
def waitFor (ready : Nat → Bool) : Opt Nat → Nat → Nat → Opt (Res Unit DeadlineFault)
  | _, 0, _ => .none
  | left, fuel + 1, t =>
      if ready t then .some (.success ())
      else match left with
        | .some 0 => .some (.failure .deadlineExceeded)
        | .some (n + 1) => waitFor ready (.some n) fuel (t + 1)
        | .none => waitFor ready .none fuel (t + 1)

/-- With no fiber able to wake it and no deadline, the wait never completes,
    however long the scheduler runs: it diverges like `div` code. -/
theorem dead_wait_diverges : ∀ (fuel t : Nat), waitFor (fun _ => false) .none fuel t = .none
  | 0, _ => rfl
  | fuel + 1, t => dead_wait_diverges fuel (t + 1)

/-- Under `spawn(deadline: d)` the same wait is
    `Error { message: DeadlineExceeded }` exactly when the deadline arrives. -/
theorem dead_wait_reaches_deadline : ∀ (k t : Nat),
    waitFor (fun _ => false) (.some k) (k + 1) t = .some (.failure .deadlineExceeded)
  | 0, _ => rfl
  | k + 1, t => dead_wait_reaches_deadline k (t + 1)

/-- Before the deadline it is still waiting, never a premature failure. -/
theorem dead_wait_not_early : ∀ (k t : Nat),
    waitFor (fun _ => false) (.some k) k t = .none
  | 0, _ => rfl
  | k + 1, t => dead_wait_not_early k (t + 1)

/-! ## 8. Discarded `Result` is rejected — [ERROR-RESULT-DISCARD], [ERR-LINT-UNUSED] -/

/-- [LINT-LEVELS] (0026): the one level vocabulary every lint uses. -/
inductive Severity where
  | allow | info | warn | deny
  deriving DecidableEq

inductive DiscardedTy where
  | unit | result | other

/-- The outcome of discarding a value, bare or through `let _ =` (`explicit`),
shared by every flavor. `deny` is a compile error. -/
def discardSeverity (explicit : Bool) : DiscardedTy → Severity
  | .result => .deny
  | .unit => .allow
  | .other => if explicit then .allow else .deny

theorem discarded_result_rejected (explicit : Bool) :
    discardSeverity explicit .result = .deny := rfl

/-- [ERR-LINT-UNUSED]: the default level for an unused `Result` binding or parameter. -/
def unusedResultSeverity : Severity := .warn

theorem unused_result_binding_warns : unusedResultSeverity = .warn := rfl

/-! ## 9. Cancellation crosses await edges up to `main` — [CANCEL-JOIN] -/

inductive Outcome (T : Type) where
  | done : T → Outcome T
  | cancelled : Outcome T

/-- An await chain from the cancelled fiber up to `main`: each awaiter is the
    finalizer it holds. Unwinding returns the finalizers run, in order, and
    `main`'s outcome. -/
def unwindChain {T : Type} : List Nat → Outcome T → List Nat × Outcome T
  | [], o => ([], o)
  | fin :: up, .cancelled =>
      let r := unwindChain up .cancelled
      (fin :: r.1, r.2)
  | _ :: up, .done v => unwindChain up (.done v)

/-- A cancelled fiber cancels every awaiter up to `main`: each finalizer runs
    once, in await order, and the program ends as cancelled. -/
theorem cancel_reaches_main {T : Type} :
    ∀ (chain : List Nat), unwindChain chain (Outcome.cancelled : Outcome T) = (chain, .cancelled)
  | [] => rfl
  | fin :: up => by
      show (fin :: (unwindChain up .cancelled).1, (unwindChain up (Outcome.cancelled : Outcome T)).2) = _
      rw [cancel_reaches_main up]

/-- A completed fiber runs no finalizer early and delivers its value to `main`. -/
theorem done_reaches_main {T : Type} (v : T) :
    ∀ (chain : List Nat), unwindChain chain (Outcome.done v) = ([], .done v)
  | [] => rfl
  | _ :: up => done_reaches_main v up

/-! ## 10. `Option<out T>` and `repeat` — [ERR-RESULT], [BUILTIN-STRING-REPEAT] -/

def optMap {A B : Type} (f : A → B) : Opt A → Opt B
  | .some a => .some (f a)
  | .none => .none

/-- `Option<out T>`: the coercion from `Option<A>` to `Option<B>` keeps the
    variant and coerces the payload, and the identity coercion changes nothing. -/
theorem option_covariant_keeps_variant {A B : Type} (f : A → B) (a : A) :
    optMap f (.some a) = .some (f a) ∧ optMap f (Opt.none : Opt A) = .none := ⟨rfl, rfl⟩

theorem option_coerce_id {A : Type} : ∀ (o : Opt A), optMap (fun a => a) o = o
  | .some _ => rfl
  | .none => rfl

/-- `repeat(s, n)`: `Error` when `n < 0`, else `s` concatenated `n` times. -/
def repeatPos {C : Type} (s : List C) : Nat → List C
  | 0 => []
  | n + 1 => s ++ repeatPos s n

def repeatStr {C : Type} (s : List C) : Int → Res (List C) Unit
  | .ofNat n => .success (repeatPos s n)
  | .negSucc _ => .failure ()

theorem repeat_zero_is_empty {C : Type} (s : List C) : repeatStr s 0 = .success [] := rfl

theorem repeat_negative_fails {C : Type} (s : List C) (k : Nat) :
    repeatStr s (.negSucc k) = .failure () := rfl

/-! ## 11. Integer `/` answers `float` — [ARITH-EFFECT], [BUILTIN-INTDIV] -/

/-- The faults `a / b` can raise on two `int`s: the operands promote to
    `float`, so only a zero divisor faults. -/
def slashFault : Int → Opt ArithKind
  | 0 => .some .divideByZero
  | _ => .none

def intBeq : Int → Int → Bool
  | .ofNat a, .ofNat b => Nat.beq a b
  | .negSucc a, .negSucc b => Nat.beq a b
  | _, _ => false

/-- `intDiv` at a width whose most negative value is `-min`: `MIN / -1` overflows. -/
def intDivFault (min : Nat) (a b : Int) : Opt ArithKind :=
  match b with
  | 0 => .some .divideByZero
  | -1 => if intBeq a (Int.negSucc (min - 1)) then .some .overflow else .none
  | _ => .none

theorem slash_never_overflows (b : Int) : slashFault b = .some .overflow → False := by
  intro h
  match b, h with
  | 0, h => exact Opt.noConfusion h (fun h2 => ArithKind.noConfusion h2)
  | .ofNat (_ + 1), h => exact Opt.noConfusion h
  | .negSucc _, h => exact Opt.noConfusion h

theorem intDiv_min_neg_one_overflows (min : Nat) :
    intDivFault (min + 1) (Int.negSucc min) (-1) = .some .overflow := by
  show (if intBeq (Int.negSucc min) (Int.negSucc min) then _ else _) = _
  rw [show intBeq (Int.negSucc min) (Int.negSucc min) = true from nat_beq_refl min]
  rfl

/-! ## 12. The compiler's `Error` and the model agree — [ERR-RESULT] -/

/-- The shipped compiler's result: `Success { value } | Error { message }`. -/
inductive ShippedRes (T E : Type) where
  | success : T → ShippedRes T E
  | error : E → ShippedRes T E

/-- The port maps the compiler's `Error { message }` onto the model's `failure`; the source syntax is unchanged. -/
def port {T E : Type} : ShippedRes T E → Res T E
  | .success v => .success v
  | .error m => .failure m

def unport {T E : Type} : Res T E → ShippedRes T E
  | .success v => .success v
  | .failure e => .error e

theorem port_unport {T E : Type} : ∀ (r : Res T E), port (unport r) = r
  | .success _ => rfl
  | .failure _ => rfl

theorem unport_port {T E : Type} : ∀ (r : ShippedRes T E), unport (port r) = r
  | .success _ => rfl
  | .error _ => rfl

def matchShipped {T E A : Type} (ok : T → A) (err : E → A) : ShippedRes T E → A
  | .success v => ok v
  | .error m => err m

def matchTarget {T E A : Type} (ok : T → A) (err : E → A) : Res T E → A
  | .success v => ok v
  | .failure e => err e

/-- Every book and website example keeps its meaning under the port: a
    `match` with the same arms computes the same answer. -/
theorem port_preserves_match {T E A : Type} (ok : T → A) (err : E → A) :
    ∀ (r : ShippedRes T E), matchTarget ok err (port r) = matchShipped ok err r
  | .success _ => rfl
  | .error _ => rfl

/-! [EFFECTS-FIBER-PERFORM] A queued worker restores the caller's three stacks. -/

structure FiberEvidence where
  handlers : List Nat
  finalizers : List Nat
  owners : List Nat

def runInSnapshot {T : Type} (caller : FiberEvidence) (snapshot : List Nat)
    (worker : FiberEvidence → T × FiberEvidence) : T × FiberEvidence :=
  ((worker ⟨snapshot, [], []⟩).1, caller)

theorem queued_worker_cannot_access_caller_cleanup_stacks
    (caller : FiberEvidence) (snapshot : List Nat) :
    (runInSnapshot caller snapshot (fun observed => (observed, observed))).1 =
      ⟨snapshot, [], []⟩ := rfl

theorem queued_worker_restores_caller_evidence {T : Type}
    (caller : FiberEvidence) (snapshot : List Nat)
    (worker : FiberEvidence → T × FiberEvidence) :
    (runInSnapshot caller snapshot worker).2 = caller := rfl

/-! [MEM-FIBER-ISOLATION] Each copied ARC handler entry keeps one reference. -/

def retainEntries : Nat → Nat → Nat
  | 0, references => references
  | count + 1, references => Nat.succ (retainEntries count references)

def releaseEntries : Nat → Nat → Nat
  | 0, references => references
  | count + 1, references => releaseEntries count (Nat.pred references)

theorem snapshot_holds_environment_after_activation_exits :
    Nat.pred (retainEntries 1 1) = 1 := rfl

theorem snapshot_release_balances_all_copied_references :
    ∀ count references, releaseEntries count (retainEntries count references) = references
  | 0, _ => rfl
  | count + 1, references => snapshot_release_balances_all_copied_references count references

/-! [MULTI-DECL-ABORT-RESULT] Joining an unreachable arm contributes no value. -/

def joinNeverLeft {T : Type} : Sum Empty T → T
  | .inl impossible => nomatch impossible
  | .inr value => value

def joinNeverRight {T : Type} : Sum T Empty → T
  | .inl value => value
  | .inr impossible => nomatch impossible

theorem never_has_no_value : ¬ Nonempty Empty
  | ⟨impossible⟩ => nomatch impossible

theorem either_reachable_arm_supplies_value {T : Type} (value : T) :
    joinNeverLeft (.inr value) = value ∧ joinNeverRight (.inl value) = value :=
  ⟨rfl, rfl⟩

theorem joining_two_never_arms_is_uninhabited : ¬ Nonempty (Sum Empty Empty)
  | ⟨.inl impossible⟩ => nomatch impossible
  | ⟨.inr impossible⟩ => nomatch impossible

/-! ## 12. Prelude `Option`, `Result` helpers, `input()` empty line, and Python `None` — [ERR-RESULT] [BUILTIN-INPUT] [FLAVOR-PYTHON-FUNCTIONS] -/

def orDefault {T E : Type} (r : Res T E) (fallback : T) : T :=
  match r with
  | .success v => v
  | .failure _ => fallback

def discardError {T E : Type} (r : Res T E) : Opt T :=
  match r with
  | .success v => .some v
  | .failure _ => .none

def mapError {T E F : Type} (f : E → F) (r : Res T E) : Res T F :=
  match r with
  | .success v => .success v
  | .failure e => .failure (f e)

/-- [BUILTIN-INPUT]: An empty line (`""`) arrives as `Some ""`, never collapsing to EOF (`None`). -/
theorem input_empty_line_distinct_from_eof :
    (input [""]).1 = .some "" ∧ ((input [""]).1 = (input ([] : List String)).1 → False) :=
  ⟨rfl, fun h => Opt.noConfusion h⟩

theorem orDefault_success {T E : Type} (v d : T) : orDefault (.success v : Res T E) d = v := rfl
theorem orDefault_failure {T E : Type} (e : E) (d : T) : orDefault (.failure e : Res T E) d = d := rfl
theorem discardError_success {T E : Type} (v : T) : discardError (.success v : Res T E) = .some v := rfl
theorem discardError_failure {T E : Type} (e : E) : discardError (.failure e : Res T E) = .none := rfl

theorem mapError_id {T E : Type} : ∀ (r : Res T E), mapError (fun e => e) r = r
  | .success _ => rfl
  | .failure _ => rfl

theorem mapError_comp {T E F G : Type} (f : F → G) (g : E → F) :
    ∀ (r : Res T E), mapError f (mapError g r) = mapError (fun e => f (g e)) r
  | .success _ => rfl
  | .failure _ => rfl

theorem discardError_mapError {T E F : Type} (f : E → F) :
    ∀ (r : Res T E), discardError (mapError f r) = discardError r
  | .success _ => rfl
  | .failure _ => rfl

/-- Canonical expression/pattern/type forms lowered by both Default and Python frontends. -/
inductive CanonExpr where | identNone | unitBlock deriving DecidableEq
inductive CanonPat where | bindNone | wildcard deriving DecidableEq
inductive CanonTy where | unitTy | optionIntTy deriving DecidableEq

inductive PyExprForm where | noneLit | emptyTuple | bareReturn | returnNoneUnderNoneAnn
inductive PyPatForm where | caseNone | caseWild
inductive PyTyForm where | annNone | annOptionInt

def lowerPyExpr : PyExprForm → CanonExpr
  | .noneLit => .identNone
  | .emptyTuple | .bareReturn | .returnNoneUnderNoneAnn => .unitBlock

def lowerPyPat : PyPatForm → CanonPat
  | .caseNone => .bindNone
  | .caseWild => .wildcard

def lowerPyTy : PyTyForm → CanonTy
  | .annNone => .unitTy
  | .annOptionInt => .optionIntTy

/-- [FLAVOR-PYTHON-FUNCTIONS]: `None` in expression and pattern position lowers to
    `Option<T>.None` (matching Default); `()`, bare `return`, and `-> None` lower to `Unit`. -/
theorem python_none_and_unit_match_default :
    lowerPyExpr .noneLit = .identNone ∧
    lowerPyPat .caseNone = .bindNone ∧
    lowerPyExpr .emptyTuple = .unitBlock ∧
    lowerPyExpr .bareReturn = .unitBlock ∧
    lowerPyTy .annNone = .unitTy :=
  ⟨rfl, rfl, rfl, rfl, rfl⟩

/-- Python `None` value is strictly distinct from Python `Unit` (`()`). -/
theorem python_none_expr_distinct_from_unit :
    lowerPyExpr .noneLit = lowerPyExpr .emptyTuple → False :=
  fun h => CanonExpr.noConfusion h

/-- [FLAVOR-PYTHON-FUNCTIONS]: under PEP 484's `-> None` the type's one value is
    `None`, so `return None` there lowers to the same `Unit` as bare `return`
    (as in v0.40.2), while a `None` anywhere else stays `Option.None`. -/
theorem python_return_none_under_none_is_unit :
    lowerPyExpr .returnNoneUnderNoneAnn = lowerPyExpr .bareReturn ∧
    lowerPyTy .annNone = .unitTy ∧
    (lowerPyExpr .returnNoneUnderNoneAnn = lowerPyExpr .noneLit → False) :=
  ⟨rfl, rfl, fun h => CanonExpr.noConfusion h⟩

end SpecConsistency
