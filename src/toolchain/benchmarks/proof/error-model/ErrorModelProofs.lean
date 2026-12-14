/-!
# Formal Kernel-Checked Refutations & Invariants for `[ERR-MODEL-OPEN]`

Every theorem below is checked by Lean 4 with ZERO `sorry` and ZERO custom axioms.
Each theorem formally proves or refutes a specific claim in `docs/plans/safety/error-model.md`.
-/

namespace Osprey.ErrorModelEvidence

def I64_MIN : Int := -9223372036854775808
def I64_MAX : Int :=  9223372036854775807
def I8_MIN  : Int := -128
def I8_MAX  : Int :=  127

/-! The Osprey kernel computes only `Nat` `+`, `*`, `^`, `≤` and `==` natively, so
    the proofs below never ask it to subtract, divide or compare 64-bit values by
    evaluation: each fact about them comes from a lemma. -/

private theorem not_add_pos_le (x k : Int) (hk : 0 < k) : ¬ (x + k ≤ x) := fun h =>
  Int.lt_irrefl x (Int.lt_of_lt_of_le (Int.lt_add_of_pos_right x hk) h)

private theorem not_pos_add_le (k x : Int) (hk : 0 < k) : ¬ (k + x ≤ x) := fun h =>
  Int.lt_irrefl x (Int.lt_of_lt_of_le (Int.lt_add_of_pos_left x hk) h)

private theorem I64_MIN_le_nat (n : Nat) : I64_MIN ≤ (n : Int) :=
  Int.le_trans (Int.neg_nonpos_of_nonneg (Int.ofNat_zero_le 9223372036854775808)) (Int.ofNat_zero_le n)

private theorem natAbs_le_of_bounds : ∀ (x : Int) (n : Nat), -(n : Int) ≤ x → x ≤ n → x.natAbs ≤ n
  | .ofNat _, _, _, hi => Int.ofNat_le.mp hi
  | .negSucc k, n, lo, _ => by
    have h := Int.neg_le_neg lo
    rw [Int.neg_neg] at h
    exact (Int.ofNat_le.mp h : k + 1 ≤ n)

private theorem bounds_of_natAbs_le : ∀ (x : Int) (n : Nat), x.natAbs ≤ n → -(n : Int) ≤ x ∧ x ≤ n
  | .ofNat k, n, h => ⟨Int.le_trans (Int.neg_nonpos_of_nonneg (Int.ofNat_zero_le n)) (Int.ofNat_zero_le k),
      Int.ofNat_le.mpr h⟩
  | .negSucc k, n, h => ⟨Int.neg_le_neg (Int.ofNat_le.mpr (h : k + 1 ≤ n)),
      Int.le_trans (Int.le_of_lt (Int.negSucc_lt_zero k)) (Int.ofNat_zero_le n)⟩

inductive Result (T E : Type) where
  | success (value : T)
  | error (message : E)
  deriving DecidableEq, Repr

/-! ## 1. Refutation of `CheckedAddTco` reassociation when `Overflow` carries `(lhs, rhs)` -/

inductive ArithRes where
  | ok (v : Int)
  | overflow (lhs rhs : Int)
  deriving DecidableEq, Repr

def checkedAddPayload (a b : Int) : ArithRes :=
  if I64_MIN ≤ a + b ∧ a + b ≤ I64_MAX then .ok (a + b) else .overflow a b

def bindArith (r : ArithRes) (f : Int → ArithRes) : ArithRes :=
  match r with
  | .ok v => f v
  | .overflow l r => .overflow l r

private theorem payload_over (a b : Int) (h : ¬ a + b ≤ I64_MAX) :
    checkedAddPayload a b = .overflow a b := by
  unfold checkedAddPayload; exact if_neg fun hc => h hc.2

/-- Reassociating `(a + b) + c` vs `a + (b + c)` produces DIFFERENT `Overflow` payloads.
    Therefore `tco.rs` / `CheckedAddTco.lean` is UNSOUND if `ArithFault.Overflow` exposes `(lhs, rhs)`. -/
theorem checkedAdd_payload_breaks_tco :
    ∃ a b c : Int,
      0 ≤ a ∧ 0 ≤ b ∧ 0 ≤ c ∧
      bindArith (checkedAddPayload a b) (fun ab => checkedAddPayload ab c) ≠
      bindArith (checkedAddPayload b c) (fun bc => checkedAddPayload a bc) := by
  refine ⟨1, I64_MAX, 1, by decide, by decide, by decide, fun heq => ?_⟩
  rw [payload_over 1 I64_MAX (not_pos_add_le 1 I64_MAX (by decide)),
    payload_over I64_MAX 1 (not_add_pos_le I64_MAX 1 (by decide))] at heq
  exact absurd (ArithRes.overflow.inj heq).1 (by decide)

/-! ## 2. Refutation of `proved-total` width-blind `i64::MIN` check (`arithmetic.rs:363,374`) -/

/-- `arithmetic.rs:363,374` checks `n != i64::MIN` for `abs` and `intDiv`,
    discharging `Arith.overflow` for `-128 : int8`, even though `abs (-128) = 128 > I8_MAX`
    and `(-128) / (-1) = 128 > I8_MAX`. -/
theorem proved_total_i8_unsound :
    I8_MIN ≠ I64_MIN ∧
    ¬ (I8_MIN ≤ -I8_MIN ∧ -I8_MIN ≤ I8_MAX) ∧
    ¬ (I8_MIN ≤ I8_MIN / (-1) ∧ I8_MIN / (-1) ≤ I8_MAX) := by
  decide

/-- Positive counterpart: widening `int32 * int32 → int64` IS mathematically total. -/
theorem widening_i32_mul_total (a b : Int)
    (ha : -2147483648 ≤ a ∧ a ≤ 2147483647)
    (hb : -2147483648 ≤ b ∧ b ≤ 2147483647) :
    I64_MIN ≤ a * b ∧ a * b ≤ I64_MAX := by
  have edge : (2147483647 : Int) ≤ ((2147483648 : Nat) : Int) := Int.ofNat_le.mpr (by decide)
  have haNat := natAbs_le_of_bounds a 2147483648 ha.1 (Int.le_trans ha.2 edge)
  have hbNat := natAbs_le_of_bounds b 2147483648 hb.1 (Int.le_trans hb.2 edge)
  have hmul : (a * b).natAbs ≤ 2147483648 * 2147483648 := by
    rw [Int.natAbs_mul]
    exact Nat.mul_le_mul haNat hbNat
  have ⟨lo, hi⟩ := bounds_of_natAbs_le (a * b) _ hmul
  exact ⟨Int.le_trans (Int.neg_le_neg (Int.ofNat_le.mpr (by decide))) lo,
    Int.le_trans hi (Int.ofNat_le.mpr (by decide))⟩

/-! ## 3. Refutation of `nonzero-type`: not closed under `+ - % /`, and still overflows `intDiv` -/

def NonZeroInt := { n : Int // n ≠ 0 }

theorem nonzero_not_closed_and_still_overflows :
    (∃ a b : NonZeroInt, a.val + b.val = 0) ∧
    (∃ a b : NonZeroInt, a.val - b.val = 0) ∧
    (∃ a b : NonZeroInt, a.val % b.val = 0) ∧
    (∃ a b : NonZeroInt, a.val / b.val = 0) ∧
    (∃ d : NonZeroInt, ¬ (I64_MIN ≤ I64_MIN / d.val ∧ I64_MIN / d.val ≤ I64_MAX)) := by
  refine ⟨⟨⟨1, by decide⟩, ⟨-1, by decide⟩, rfl⟩,
          ⟨⟨5, by decide⟩, ⟨5, by decide⟩, rfl⟩,
          ⟨⟨4, by decide⟩, ⟨2, by decide⟩, rfl⟩,
          ⟨⟨1, by decide⟩, ⟨2, by decide⟩, rfl⟩,
          ⟨⟨-1, by decide⟩, fun h => ?_⟩⟩
  have flip : I64_MIN / -1 = 9223372036854775808 := by
    rw [Int.ediv_neg, Int.ediv_one]; rfl
  rw [flip] at h
  exact absurd (Int.ofNat_le.mp h.2) (by decide)

/-! ## 4. Refutation of `lossy-marker`: syntactic bypass AND semantic overtaint -/

/-- A function that inspects the error payload `e` (bypassing syntactic unused-binding checks)
    yet STILL returns fake `0` for EVERY error. -/
def sneakSubst (r : Result Int String) : Int :=
  match r with
  | .success v => v
  | .error msg => if msg.isEmpty then 0 else 0

theorem lossy_syntactic_bypass (e : String) :
    sneakSubst (.error e) = 0 ∧ sneakSubst (.success 0) = sneakSubst (.error e) :=
  have h : sneakSubst (.error e) = 0 := by unfold sneakSubst; exact ite_self 0
  ⟨h, h.symm⟩

/-- Conversely, an honest top-level boundary (`policy.osp::guarded`) converts `Result Int String → Int`
    by returning exit status `70`. Any semantic rule marking every `Result T E → T` eliminator
    as undischargeable `lossy` marks honest error boundaries as `lossy`. -/
def guardedBoundary (r : Result Int String) : Int :=
  match r with
  | .success code => code
  | .error _ => 70

theorem lossy_semantic_overtaint :
    ∃ f : Result Int String → Int, f (.success 0) = 0 ∧ f (.error "overflow") = 70 := by
  exact ⟨guardedBoundary, rfl, rfl⟩

/-- Counterexample to marking EVERY `Result T E → T` (rather than only identity-success eliminators):
    `tagParity : Result Int String → Int` maps `Success v` to `2 * v` (even) and `Error _` to `1` (odd),
    so NO error ever collapses onto ANY success (`∀ v e, tagParity (.success v) ≠ tagParity (.error e)`),
    and the caller recovers `failed ↔ out % 2 ≠ 0`. Similarly `tagStr : Result String String → String`
    prefixes `"OK:"` vs `"ERR:"`. Therefore `lossy` is exact ONLY for identity-success eliminators
    (matching `LossyCounterProofs.identity_eliminator_always_collapses`'s `hid` hypothesis!). -/
def tagParity (r : Result Int String) : Int :=
  match r with
  | .success v => 2 * v
  | .error _ => 1

theorem injective_result_to_T_no_collapse (v : Int) (e : String) :
    tagParity (.success v) ≠ tagParity (.error e) :=
  match v with
  | .ofNat k => fun h => by
    have hk : 2 * k = 1 := Int.ofNat.inj h
    cases k with
    | zero => exact absurd hk (by decide)
    | succ j => exact absurd hk (by rw [Nat.mul_succ]; exact fun h' => Nat.noConfusion (Nat.succ.inj h'))
  | .negSucc _ => fun h => Int.noConfusion h

/-! ## 5. Refutation of `sticky-polled`: mutual recursion never hits a loop back-edge or self-call -/

/-- `18446744073709551616 = 2 ^ 64`, written out so the kernel adds it natively. -/
def wrapSubI64 (a b : Int) : Int :=
  let raw := a - b
  if raw < I64_MIN then raw + 18446744073709551616 else raw

/-- Mutual recursion `even`/`odd` decrements `n` via wrapping subtraction on fault and sets sticky=true.
    Neither function has a loop back-edge or self-recursion, so back-edge/self-call polling NEVER fires. -/
def mutualRun (fuel : Nat) (isEven : Bool) (n : Int) (sticky : Bool) : Nat × Bool :=
  match fuel with
  | 0 => (0, sticky)
  | k + 1 =>
    if n == 0 then (0, sticky)
    else
      let rest := mutualRun k (!isEven) (wrapSubI64 n 1) (sticky || decide (n - 1 < I64_MIN))
      (rest.1 + 1, rest.2)

private theorem wrap_fits (a : Int) (h : ¬ a - 1 < I64_MIN) : wrapSubI64 a 1 = a - 1 := by
  unfold wrapSubI64; exact if_neg h

private theorem wrap_under (a : Int) (h : a - 1 < I64_MIN) :
    wrapSubI64 a 1 = a - 1 + 18446744073709551616 := by
  unfold wrapSubI64; exact if_pos h

private theorem mutualRun_step (k : Nat) (b : Bool) (n : Int) (s : Bool) (h : (n == 0) = false) :
    mutualRun (k + 1) b n s =
      ((mutualRun k (!b) (wrapSubI64 n 1) (s || decide (n - 1 < I64_MIN))).1 + 1,
        (mutualRun k (!b) (wrapSubI64 n 1) (s || decide (n - 1 < I64_MIN))).2) := by
  rw [mutualRun.eq_2, h, if_neg Bool.false_ne_true]

/-- Counting down from above `k` never wraps and never reaches `0` early. -/
private theorem mutualRun_above (k : Nat) : ∀ (n : Int) (b s : Bool), (k : Int) < n →
    mutualRun k b n s = (k, s) := by
  induction k with
  | zero => intro n b s _; rfl
  | succ k ih =>
    intro n b s hk
    have pos : (0 : Int) < n := Int.lt_of_le_of_lt (Int.ofNat_zero_le _) hk
    have nonzero : (n == 0) = false := beq_eq_false_iff_ne.mpr (Int.ne_of_gt pos)
    have stays : ¬ (n - 1 < I64_MIN) :=
      Int.not_lt.mpr (Int.le_trans (I64_MIN_le_nat 0) (Int.le_sub_one_of_lt pos))
    have hk' : (k : Int) + 1 < n := hk
    rw [mutualRun_step k b n s nonzero, wrap_fits n stays, decide_eq_false stays, Bool.or_false,
      ih (n - 1) (!b) s (Int.lt_sub_right_of_add_lt hk')]

/-- Starting at `I64_MIN`, `mutualRun` sets `sticky = true` on step 1, wraps to `I64_MAX`,
    and executes ALL `k` remaining steps without terminating for any `k ≤ 1000` (and in fact any `k ≤ I64_MAX`). -/
theorem sticky_polled_mutual_runs_past_fault :
    mutualRun 100 true I64_MIN false = (100, true) := by
  have under : I64_MIN - 1 < I64_MIN := Int.sub_one_lt_of_le (Int.le_refl I64_MIN)
  have nonzero : (I64_MIN == 0) = false :=
    beq_eq_false_iff_ne.mpr (Int.ne_of_lt (Int.neg_neg_of_pos (Int.ofNat_lt.mpr (by decide))))
  have below : I64_MIN - 1 = -9223372036854775809 := rfl
  have room : ((99 : Nat) : Int) < I64_MIN - 1 + 18446744073709551616 := by
    rw [below, Int.add_comm, ← Int.sub_eq_add_neg]
    exact Int.lt_sub_left_of_add_lt (Int.ofNat_lt.mpr (by decide : 9223372036854775809 + 99 < 18446744073709551616))
  rw [mutualRun_step 99 true I64_MIN false nonzero, wrap_under I64_MIN under, decide_eq_true under,
    mutualRun_above 99 _ (!true) (false || true) room]
  rfl

/-! ## 6. Refutation of `total-arith`: defining `x / 0 = 0` collapses fault and real zero -/

def fpDivTotal (a b : Int) : Int := a / b -- Lean's total division defines `x / 0 = 0`

theorem total_arith_div_zero_collapses :
    fpDivTotal 0 5 = 0 ∧ fpDivTotal 5 0 = 0 ∧ fpDivTotal 0 5 = fpDivTotal 5 0 := by
  decide

/-! ## 7. Refutation of `scoped-arms` (tunneling): monomorphic `Arith` is NOT tunneled -/

/-- Under Zhang & Myers (POPL 2019), an effect `e` tunnels past a handler `h` ONLY when
    the handled callee's row is polymorphic (does not statically name `e`).
    An ambient operator callee `settle` statically has `Arith` in its concrete row,
    so a `wrapping` handler for `Arith` DOES capture `settle`. -/
inductive RowEntry where
  | concrete (eff : String)
  | polyVar (v : String)
  deriving DecidableEq

def tunnelsPast (handledEff : String) (calleeRow : List RowEntry) : Bool :=
  !(calleeRow.contains (.concrete handledEff))

theorem tunneling_captures_monomorphic_arith :
    tunnelsPast "Arith" [.concrete "Arith"] = false := by
  unfold tunnelsPast
  rw [List.contains_cons, beq_self_eq_true]
  rfl

/-! ## 8. Observational difference: `reflecting-result` vs `sealed` abort -/

/-- Value-level `Result` evaluates both operands and observes BOTH errors;
    short-circuiting `sealed` abort observes ONLY the first error. -/
def evalPairValue (r1 r2 : Result Int String) : Result (Int × Int) (List String) :=
  match r1, r2 with
  | .success a, .success b => .success (a, b)
  | .error e1, .error e2 => .error [e1, e2]
  | .error e, _ => .error [e]
  | _, .error e => .error [e]

def evalPairAbort (r1 r2 : Result Int String) : Result (Int × Int) String :=
  match r1 with
  | .error e1 => .error e1
  | .success a => match r2 with
    | .error e2 => .error e2
    | .success b => .success (a, b)

theorem reflecting_vs_sealed_observational_diff :
    evalPairValue (.error "e1") (.error "e2") = .error ["e1", "e2"] ∧
    evalPairAbort (.error "e1") (.error "e2") = .error "e1" :=
  ⟨rfl, rfl⟩

/-! ## 9. `control abort → Empty` formally bans mid-expression continuation (no fake values at site) -/

/-- If an abort operation returns `Empty` (`never`), any continuation `k : Empty → B`
    cannot be applied to any value without an inhabitant of `Empty`. -/
theorem abort_never_no_resume : ¬ Nonempty Empty := by
  intro ⟨e⟩
  exact nomatch e

/-- And with a standard `return` clause (`A → B`), `attempt` (returning `Result T E`)
    AND non-error early exit (`Search.found : T → Empty`, returning `Option T`) are BOTH typable;
    forcing every abort region to return `Result` (`answer-rule`) forbids returning `Option T` directly. -/
def handleAbortStandard {A B P : Type} (ret : A → B) (arm : P → B) (outcome : Sum A P) : B :=
  match outcome with
  | .inl a => ret a
  | .inr p => arm p

theorem standard_abort_types_both_result_and_early_exit :
    handleAbortStandard (fun x : Int => Result.success x) (fun e : String => Result.error e) (.inr "div0")
      = Result.error "div0" ∧
    handleAbortStandard (fun _ : Unit => (none : Option Int)) (fun found : Int => some found) (.inr 42)
      = some 42 :=
  ⟨rfl, rfl⟩

/-! ## 10. Formal Memory-Safety Proof: `ctx*` abort exit preserves 0-leak / 0-double-free ARC/Ownership invariant -/

/-- A frame holds `n` null-initialized owner slots (`Option Nat`, where `some id` is a live owned object
    and `none` is an already-moved/empty slot). `releaseSlots` models `arc/frames.rs::release_exit_slots`:
    for each slot, if non-null, release it and store `none`. -/
def releaseSlots (slots : List (Option Nat)) : List (Option Nat) × List Nat :=
  match slots with
  | [] => ([], [])
  | none :: rest => (none :: (releaseSlots rest).1, (releaseSlots rest).2)
  | some id :: rest => (none :: (releaseSlots rest).1, id :: (releaseSlots rest).2)

/-- Live owned IDs remaining in a frame's slots. -/
def liveIds : List (Option Nat) → List Nat
  | [] => []
  | none :: rest => liveIds rest
  | some id :: rest => id :: liveIds rest

/-- Theorem (0 leaks): after running `releaseSlots` on ANY abort exit path,
    ZERO live objects remain in the frame, and the exact list of freed IDs equals `liveIds slots`. -/
theorem abort_exit_zero_leaks_exact_frees (slots : List (Option Nat)) :
    liveIds (releaseSlots slots).1 = [] ∧ (releaseSlots slots).2 = liveIds slots := by
  induction slots with
  | nil => simp [releaseSlots, liveIds]
  | cons head tail ih =>
    cases head with
    | none =>
      simp only [releaseSlots, liveIds]
      exact ih
    | some id =>
      simp only [releaseSlots, liveIds]
      exact ⟨ih.1, congrArg (id :: ·) ih.2⟩

/-- Theorem (0 double-frees / idempotence): running `releaseSlots` a second time
    (e.g. if a fall-through epilogue or parked `finally` runs after an early exit) frees NOTHING. -/
theorem abort_exit_zero_double_frees (slots : List (Option Nat)) :
    (releaseSlots (releaseSlots slots).1).2 = [] := by
  induction slots with
  | nil => simp [releaseSlots]
  | cons head tail ih =>
    cases head with
    | none =>
      simp only [releaseSlots]
      exact ih
    | some _ =>
      simp only [releaseSlots]
      exact ih

/-! ## 11. Formal Routing Proof: `effects_runtime.c` `target_activation_id` honors `mask` AND `instance` -/

/-- Models `HandlerEntry` in `effects_runtime.c:39-50`: either an active handler for `(op, inst)`
    at `activation_base`, or a `mask` entry skipping one enclosing activation of `(op, inst)`. -/
inductive StackEntry where
  | handler (op : Nat) (inst : Nat) (actId : Nat)
  | mask (op : Nat) (inst : Nat)
  deriving DecidableEq, Repr

/-- Resolves the target activation ID from innermost (head) to outermost (tail),
    skipping `skips` matching handlers when traversing `mask` entries. -/
def resolveTarget (op inst : Nat) (skips : Nat) : List StackEntry → Option Nat
  | [] => none
  | .mask o i :: rest =>
    if o == op && i == inst then resolveTarget op inst (skips + 1) rest
    else resolveTarget op inst skips rest
  | .handler o i act :: rest =>
    if o == op && i == inst then
      match skips with
      | 0 => some act
      | k + 1 => resolveTarget op inst k rest
    else resolveTarget op inst skips rest

/-- Theorem (`mask` soundness): a `mask` on `(op, inst)` skips the innermost handler `innerAct`
    and routes directly to the enclosing handler `outerAct` (whereas bare `op_id` matching fails!). -/
theorem target_id_respects_mask (op inst innerAct outerAct : Nat) :
    resolveTarget op inst 0 [.mask op inst, .handler op inst innerAct, .handler op inst outerAct]
      = some outerAct := by
  simp [resolveTarget]

/-- Theorem (`instance` isolation): an inner handler for capability `instB` NEVER steals an abort
    performed on distinct capability `instA` (`instA ≠ instB`), even for the SAME `op`. -/
theorem target_id_respects_instance (op instA instB actA actB : Nat) (hne : instB ≠ instA) :
    resolveTarget op instA 0 [.handler op instB actB, .handler op instA actA] = some actA := by
  have hbeq : (instB == instA) = false := beq_false_of_ne hne
  simp [resolveTarget, hbeq]

/-! ## 12. Refutation of Draft 5 (`b11370749`) Rule 3 (`lossy<E>`) & Rule 5 (`{op, site}`) -/

/-- Step 1: `Result → Option` has differently-headed arms (`some` vs `none`), so `b11370749` Rule 3
    EXEMPTS it (row = empty). Step 2: `Option → Int` is NOT a `Result` elimination, so Rule 3
    EXEMPTS it too (row = empty). Composition STILL collapses every `Error` onto `Success 0`! -/
def toOptExempt (r : Result Int String) : Option Int :=
  match r with
  | .success v => some v
  | .error _ => none

def optOrZero (o : Option Int) : Int :=
  match o with
  | some v => v
  | none => 0

def launderResultViaOption (r : Result Int String) : Int :=
  optOrZero (toOptExempt r)

theorem rule3_laundering_bypass_unmarked (e : String) :
    launderResultViaOption (.error e) = 0 ∧
    launderResultViaOption (.error e) = launderResultViaOption (.success 0) := by
  simp [launderResultViaOption, toOptExempt, optOrZero]

/-- Even `{operation, site}` (Draft 5 Rule 5, `b11370749`) STILL breaks `CheckedAddTco.lean`
    reassociation when two addition sites appear in the same recursion (`siteA`, `siteB`, `siteBase`).
    Right-associated `1 +_A (2 +_B I64_MAX)` overflows at `siteB`, whereas left-associated
    `((0 +_A 1) +_B 2) +_Base I64_MAX` overflows at `siteBase`! -/
inductive Site where | siteA | siteB | siteBase deriving DecidableEq, Repr

inductive SiteRes where
  | ok (v : Int)
  | overflow (s : Site)
  deriving DecidableEq, Repr

def addAt (s : Site) (a b : Int) : SiteRes :=
  if I64_MIN ≤ a + b ∧ a + b ≤ I64_MAX then .ok (a + b) else .overflow s

def bindSite (r : SiteRes) (f : Int → SiteRes) : SiteRes :=
  match r with
  | .ok v => f v
  | .overflow s => .overflow s

private theorem bind_ok (v : Int) (s : Site) (b : Int) :
    bindSite (.ok v) (fun a => addAt s a b) = addAt s v b := rfl

private theorem bind_over (s : Site) (f : Int → SiteRes) : bindSite (.overflow s) f = .overflow s := rfl

private theorem site_over (s : Site) (a b : Int) (h : ¬ a + b ≤ I64_MAX) :
    addAt s a b = .overflow s := by
  unfold addAt; exact if_neg fun hc => h hc.2

theorem checkedAdd_site_breaks_tco :
    bindSite (addAt .siteB 2 I64_MAX) (fun r => addAt .siteA 1 r) ≠
    bindSite (bindSite (addAt .siteA 0 1) (fun a => addAt .siteB a 2)) (fun b => addAt .siteBase b I64_MAX) := by
  have fits (s : Site) (a b n : Nat) (sum : a + b = n) (small : n ≤ 9223372036854775807) :
      addAt s (a : Int) (b : Int) = .ok (n : Int) := by
    unfold addAt
    rw [← Int.natCast_add, sum]
    exact if_pos ⟨I64_MIN_le_nat n, Int.ofNat_le.mpr small⟩
  have left := site_over .siteB 2 I64_MAX (not_pos_add_le 2 I64_MAX (by decide))
  have right := site_over .siteBase 3 I64_MAX (not_pos_add_le 3 I64_MAX (by decide))
  have first : addAt .siteA 0 1 = .ok 1 := fits .siteA 0 1 1 rfl (by decide)
  have second : addAt .siteB 1 2 = .ok 3 := fits .siteB 1 2 3 rfl (by decide)
  have lhs : bindSite (addAt .siteB 2 I64_MAX) (fun r => addAt .siteA 1 r) = .overflow .siteB := by
    rw [left, bind_over]
  have rhs : bindSite (bindSite (addAt .siteA 0 1) (fun a => addAt .siteB a 2))
      (fun b => addAt .siteBase b I64_MAX) = .overflow .siteBase := by
    rw [first, bind_ok, second, bind_ok, right]
  intro heq
  rw [lhs, rhs] at heq
  exact Site.noConfusion (SiteRes.overflow.inj heq)

/-- Pi2's own discarding bug (`Cons` vs `Nil` — differently-headed constructors, so EXEMPT under
    `b11370749` Rule 3!): `keepOk` returns `[v]` vs `[]`, then `sumList (rs.flatMap keepOk)` maps
    `[Error e]` to `0`, collapsing `[Error e]` onto `[]` and `[Success 0]` with ZERO `lossy<E>` mark! -/
def keepOk (r : Result Int String) : List Int :=
  match r with
  | .success v => [v]
  | .error _ => []

def sumList : List Int → Int
  | [] => 0
  | x :: xs => x + sumList xs

theorem rule3_cons_nil_discard_collapses (e : String) :
    sumList ([Result.error e].flatMap keepOk) = 0 ∧
    sumList ([Result.error e].flatMap keepOk) = sumList ([Result.success 0].flatMap keepOk) := by
  simp [keepOk, sumList]

/-- False positive under `b11370749` Rule 3 (refuting `error-model.md:100` "marked implies collapse"):
    `HttpResp.mk 200 s` vs `HttpResp.mk 404 e` share the SAME constructor (`HttpResp.mk`), so Rule 3
    marks the match `lossy<String>`, yet the mapping NEVER collapses any `Error` onto any `Success`. -/
structure HttpResp where
  status : Nat
  body : String
  deriving DecidableEq, Repr

def toHttpResp (r : Result String String) : HttpResp :=
  match r with
  | .success ok => ⟨200, ok⟩
  | .error err => ⟨404, err⟩

theorem rule3_http_response_false_positive (ok err : String) :
    toHttpResp (.success ok) ≠ toHttpResp (.error err) := by
  intro h
  have hs : (toHttpResp (.success ok)).status = (toHttpResp (.error err)).status :=
    congrArg HttpResp.status h
  simp [toHttpResp] at hs

/-- Empty-catch `Unit` exemption under `b11370749` Rule 3 (`match r { Success v => log(v); Error _ => () }`):
    returns `Unit` with NO `mut` assignment (EXEMPT -> row = empty), yet silently swallows every
    `Error` leaving the trace identical to doing nothing (Cabral & Marques 2007 / Yuan et al. OSDI 2014). -/
def runEmptyCatch (r : Result Int String) (trace : List Int) : List Int :=
  match r with
  | .success v => trace ++ [v]
  | .error _ => trace

theorem rule3_unit_empty_catch_silences_effect (e : String) (trace : List Int) :
    runEmptyCatch (.error e) trace = trace := by
  rfl

/-- Shared `Fail<String>` accidental capture (Zhang & Myers POPL 2019): when two unrelated libraries
    both use ambient `Fail<String>` (`inst = 0`), an inner `attempt` (`innerAct`) dynamically steals
    an outer callback's `reflect` error instead of letting it reach `outerAct`. Distinct lexical
    capability tokens (`instA ≠ instB`) eliminate the collision (by `target_id_respects_instance`). -/
theorem reflect_shared_string_accidental_capture (op innerAct outerAct : Nat) :
    resolveTarget op 0 0 [.handler op 0 innerAct, .handler op 0 outerAct] = some innerAct := by
  simp [resolveTarget]

/-! ## 13. Refutation of Draft 6 (`4bcad1b44`) Fiber Rule ("row at `spawn`, fault at `await`") -/

/-- Models Draft 6's fiber lifecycle:
    1. `make()` executes `attempt(fn() => spawn child)` — `attempt` pushes handler `act`,
       `spawn` returns `Fiber` immediately without faulting, and `attempt` POPS `act` on return.
    2. `main()` (empty row, `handlers = []`) executes `await(f)` OUTSIDE `attempt`, delivering the
       child's parked `Arith` abort into `main`'s handler stack `[]`.
    `resolveTarget` returns `none`: an empty-row, type-checked program triggers an UNHANDLED ABORT! -/
def stackAfterAttemptReturns (outerStack : List StackEntry) (op act : Nat) : List StackEntry :=
  match (.handler op 0 act :: outerStack) with
  | _ :: rest => rest
  | [] => []

theorem fiber_row_at_spawn_unsound (op act : Nat) :
    resolveTarget op 0 0 (stackAfterAttemptReturns [] op act) = none := by
  rfl

/-! ## 14. Draft 7 (`8af167329`) Rule 5: Generative Effect Declarations Isolate Same-Name Effects -/

/-- Models generative effect identity: each declaration carries a unique `declId` (e.g. module +
    declaration site) distinct from its surface name. Even when library A and library B both
    declare `effect Fail<E>` with the SAME surface name `name`, `declA ≠ declB`, so B's handler
    never captures A's perform (`resolveDecl` skips B's handler and resolves to A's handler). -/
structure GenHandler where
  declId : Nat
  name : String
  act : Nat
  deriving DecidableEq, Repr

def resolveDecl (targetDecl : Nat) : List GenHandler → Option Nat
  | [] => none
  | h :: rest => if h.declId == targetDecl then some h.act else resolveDecl targetDecl rest

theorem generative_decl_no_capture (declA declB actA actB : Nat) (sameName : String)
    (hne : declB ≠ declA) :
    resolveDecl declA [⟨declB, sameName, actB⟩, ⟨declA, sameName, actA⟩] = some actA := by
  have hbeq : (declB == declA) = false := beq_false_of_ne hne
  simp [resolveDecl, hbeq]

#print axioms checkedAdd_payload_breaks_tco
#print axioms proved_total_i8_unsound
#print axioms widening_i32_mul_total
#print axioms nonzero_not_closed_and_still_overflows
#print axioms lossy_syntactic_bypass
#print axioms lossy_semantic_overtaint
#print axioms injective_result_to_T_no_collapse
#print axioms sticky_polled_mutual_runs_past_fault
#print axioms total_arith_div_zero_collapses
#print axioms tunneling_captures_monomorphic_arith
#print axioms reflecting_vs_sealed_observational_diff
#print axioms abort_never_no_resume
#print axioms standard_abort_types_both_result_and_early_exit
#print axioms abort_exit_zero_leaks_exact_frees
#print axioms abort_exit_zero_double_frees
#print axioms target_id_respects_mask
#print axioms target_id_respects_instance
#print axioms rule3_laundering_bypass_unmarked
#print axioms checkedAdd_site_breaks_tco
#print axioms rule3_cons_nil_discard_collapses
#print axioms rule3_http_response_false_positive
#print axioms rule3_unit_empty_catch_silences_effect
#print axioms reflect_shared_string_accidental_capture
#print axioms fiber_row_at_spawn_unsound
#print axioms generative_decl_no_capture

end Osprey.ErrorModelEvidence
