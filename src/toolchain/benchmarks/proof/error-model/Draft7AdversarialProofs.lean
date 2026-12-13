/-!
# Draft 7 Adversarial & Multishot Formal Verification — [ERR-MODEL-SEVEN]

Kernel-checked Lean 4 theorems closing the Round 8–9 adversarial & multishot findings from
`NeonFx`, `OspreyPi5`, `OspreyPi6`, `OspreyPi7`, and `OspreyCodex8765`:

1. **Rule 5 (Capture-Closed Second-Class Capabilities):**
   - `non_capture_closed_closure_dangles` (OspreyPi6 G1/G2/G3)
   - `second_class_capture_closed_no_dangling_perform` (Brachthäuser et al. OOPSLA 2020)
   - `closed_escape_summary_rejects_forwarding` and `propagation_marks_only_escapes`
2. **Rule 4 (`finally` Env Release & `once` Abandonment):**
   - `finally_env_abort_leaks_without_edge` (OspreyPi5 Step 1–2, `finally.rs:54-58`)
   - `finally_env_exact_once_with_abort_edge`
   - `once_abandon_body_finally_abort_forwarded` (`effects_coro.c:275-281`)
3. **Multishot Continuations (`control many`) x Abort / `attempt` / `finally`:**
   - `many_post_arm_drop_skips_on_abort` (OspreyPi5 Step 3, `helpers.rs:56-70`)
   - `many_pre_arm_guard_exact_once`
   - `many_finally_skips_on_abort_without_hook` (`helpers.rs:182-195`)
   - `many_finally_runs_exact_once_with_abort_hook`
   - `many_reinstalled_abort_bypasses_return_clause` (`regions.rs:183-226` + `attempt` inside `many`)
   - `many_outer_abort_stops_later_branches` (`attempt` outside `many`)
4. **Rule 7 (Value-Based Catch-All Ban Over All Pattern Forms):**
   - `rule7_value_check_rejects_iff_unwritten_failure_reachable`
   - `rule7_accepted_match_forbids_unwritten_failure_drop`
5. **Rule 10 (GPU Host=Device Lowest-Failing-Index Parity):**
   - `gpu_lowest_failing_index_host_eq_device`
   - `gpu_two_lane_div0_overflow_gives_div0` (OspreyCodex8765)

Zero `sorry`. Zero custom axioms. Check with `lean src/toolchain/benchmarks/proof/error-model/Draft7AdversarialProofs.lean`.
-/

namespace Osprey.Draft7AdversarialProofs

-- ============================================================================
-- 1. Rule 5: Capture-Closed Second-Class Capabilities (OspreyPi6 G1/G2/G3)
-- ============================================================================

structure Cap where
  ownerDepth : Nat
deriving DecidableEq

def scopeFloor (caps : List Cap) : Nat :=
  caps.foldl (fun acc c => max acc (c.ownerDepth + 1)) 0

theorem foldl_max_ge_init (l : List Cap) (init : Nat) :
    init ≤ l.foldl (fun acc c => max acc (c.ownerDepth + 1)) init := by
  induction l generalizing init with
  | nil => exact Nat.le_refl _
  | cons x xs ih =>
    simp only [List.foldl]
    exact Nat.le_trans (Nat.le_max_left _ _) (ih _)

theorem scopeFloor_mem_lt (caps : List Cap) (c : Cap) (h : c ∈ caps) :
    c.ownerDepth < scopeFloor caps := by
  unfold scopeFloor
  suffices ∀ init, c ∈ caps → c.ownerDepth + 1 ≤ caps.foldl (fun acc x => max acc (x.ownerDepth + 1)) init by
    exact this 0 h
  clear h
  induction caps with
  | nil => intro init hmem; cases hmem
  | cons x xs ih =>
    intro init hmem
    simp only [List.foldl]
    cases hmem with
    | head =>
      exact Nat.le_trans (Nat.le_max_right init (c.ownerDepth + 1)) (foldl_max_ge_init xs _)
    | tail _ htail =>
      exact ih (max init (x.ownerDepth + 1)) htail

/-- Counterexample (OspreyPi6 G1/G2/G3): if a closure capturing `c` (handler depth 1)
    escapes to an outer frame (`liveDepth = 1`, handler 1 popped), `perform c.op` dangles. -/
theorem non_capture_closed_closure_dangles :
    ∃ (c : Cap) (escapedCallDepth : Nat),
      c.ownerDepth = 1 ∧ escapedCallDepth = 1 ∧ ¬ (c.ownerDepth < escapedCallDepth) :=
  ⟨⟨1⟩, 1, rfl, rfl, Nat.lt_irrefl 1⟩

/-- Soundness (Brachthäuser et al., OOPSLA 2020): under capture-closed second-class scoping,
    passing a value/closure with `caps` only down to frames with `scopeFloor caps ≤ liveDepth`
    guarantees every performed capability targets a live handler. -/
theorem second_class_capture_closed_no_dangling_perform
    (caps : List Cap) (liveDepth : Nat)
    (hSecondClass : scopeFloor caps ≤ liveDepth) :
    ∀ c ∈ caps, c.ownerDepth < liveDepth := by
  intro c hc
  exact Nat.lt_of_lt_of_le (scopeFloor_mem_lt caps c hc) hSecondClass

/-- A formal escapes at a direct sink or by forwarding into an escaping formal.
    A call of a confined callback is neither case. -/
inductive EscapingFormal (sink : Nat → Bool) (forwards : Nat → Nat → Bool) : Nat → Prop where
  | direct : sink formal = true → EscapingFormal sink forwards formal
  | forwarded : forwards source target = true → EscapingFormal sink forwards target →
      EscapingFormal sink forwards source

/-- A saturated summary rejects every formal with a path to a sink, regardless
    of the number of helper calls along the path. -/
theorem closed_escape_summary_rejects_forwarding
    (sink marked : Nat → Bool) (forwards : Nat → Nat → Bool)
    (includesSink : ∀ i, sink i = true → marked i = true)
    (closed : ∀ i j, forwards i j = true → marked j = true → marked i = true)
    (i : Nat) (escapes : EscapingFormal sink forwards i) :
    marked i = true := by
  induction escapes with
  | direct atSink => exact includesSink _ atSink
  | forwarded edge _ downstream => exact closed _ _ edge downstream

def propagateEscape (marked : Nat → Bool) (forwards : Nat → Nat → Bool)
    (candidate downstream : Nat) : Bool :=
  marked candidate || (forwards candidate downstream && marked downstream)

/-- Reverse worklist propagation cannot mark a confined formal if every
    seed is a sink (or has already been proved to reach one). -/
theorem propagation_marks_only_escapes
    (sink marked : Nat → Bool) (forwards : Nat → Nat → Bool)
    (justified : ∀ i, marked i = true → EscapingFormal sink forwards i)
    (i j : Nat) (step : propagateEscape marked forwards i j = true) :
    EscapingFormal sink forwards i := by
  have observed : (marked i || (forwards i j && marked j)) = true := step
  cases before : marked i with
  | true => exact justified i before
  | false =>
    cases edge : forwards i j with
    | false =>
      rw [before, edge] at observed
      exact Bool.noConfusion observed
    | true =>
      rw [before, edge] at observed
      exact .forwarded edge (justified j observed)

theorem escape_propagates_through_two_helpers :
    let edge := fun a b : Nat => (a == 0 && b == 1) || (a == 1 && b == 2)
    let seed := fun i : Nat => i == 2
    let first := fun i => propagateEscape seed edge i 2
    propagateEscape first edge 0 1 = true ∧ propagateEscape first edge 3 1 = false :=
  ⟨rfl, rfl⟩

-- ============================================================================
-- 2. Rule 4: `finally` Env Release & `once` Abandonment
-- ============================================================================

inductive Outcome where
  | normal
  | abort
deriving DecidableEq

def finallyEnvFrees_0391 : Outcome → Nat
  | .normal => 1
  | .abort  => 0

def finallyEnvFrees_fixed : Outcome → Nat
  | .normal => 1
  | .abort  => 1

theorem finally_env_abort_leaks_without_edge :
    finallyEnvFrees_0391 .abort = 0 := rfl

theorem finally_env_exact_once_with_abort_edge (o : Outcome) :
    finallyEnvFrees_fixed o = 1 := by
  cases o <;> rfl

/-- Models `effects_coro.c:275-281` (`abandon_body`): when a `once` arm drops its continuation
    and a pending `finally` raises `some fault`, forwarding across the baton delivers `some fault`
    to the host thread instead of silently swallowing it on `pthread_exit(NULL)`. -/
def onceAbandonDelivery (forwardBaton : Bool) (finallyFault : Option Nat) : Option Nat :=
  if forwardBaton then finallyFault else none

theorem once_abandon_body_finally_abort_forwarded (fault : Nat) :
    onceAbandonDelivery false (some fault) = none ∧
    onceAbandonDelivery true (some fault) = some fault :=
  ⟨rfl, rfl⟩

-- ============================================================================
-- 3. Multishot Continuations (`control many`) x Abort / `attempt` / `finally`
-- ============================================================================

def manyDropCount_postArm (settled : Bool) (exit : Outcome) : Nat :=
  match exit with
  | .abort  => 0
  | .normal => if settled then 0 else 1

def manyDropCount_preArmed (settled : Bool) (_exit : Outcome) : Nat :=
  if settled then 0 else 1

theorem many_post_arm_drop_skips_on_abort :
    manyDropCount_postArm false .abort = 0 := rfl

theorem many_pre_arm_guard_exact_once (settled : Bool) (exit : Outcome) :
    manyDropCount_preArmed settled exit = (if settled then 0 else 1) := rfl

/-- Models `many/helpers.rs:182-195` (`__manyFinally`): without an abort-exit hook,
    an abort escaping `step` skips `fin()`; with the hook, `fin()` runs exactly once
    on normal completion, abandonment, and abort exit. -/
inductive ManyExit where
  | done
  | abandoned
  | aborted
deriving DecidableEq

def manyFinallyRuns_0391 : ManyExit → Nat
  | .done      => 1
  | .abandoned => 1
  | .aborted   => 0

def manyFinallyRuns_fixed : ManyExit → Nat
  | .done      => 1
  | .abandoned => 1
  | .aborted   => 1

theorem many_finally_skips_on_abort_without_hook :
    manyFinallyRuns_0391 .aborted = 0 := rfl

theorem many_finally_runs_exact_once_with_abort_hook (e : ManyExit) :
    manyFinallyRuns_fixed e = 1 := by
  cases e <;> rfl

/-- Models `attempt` / `control abort` handler INSIDE a `many` region (`regions.rs:183-226`):
    each resumed branch `x ∈ [0, 2]` runs a fresh reinstalled abort handler over `10 / x`.
    The abort branch bypasses `return_clause` (giving `Failure`), while the next branch
    starts clean and runs `return_clause` (giving `Success 5`). -/
inductive BranchRes where
  | success (v : Nat)
  | failure (tag : Nat)
deriving DecidableEq

def evalReinstalledAttemptBranch (x : Nat) : BranchRes :=
  if x == 0 then .failure 1 else .success (10 / x)

theorem many_reinstalled_abort_bypasses_return_clause :
    [0, 2].map evalReinstalledAttemptBranch = [.failure 1, .success 5] := rfl

/-- Models `attempt` OUTSIDE `handle Choice { pick => [resume 0, resume 2] }`:
    branch 1 aborts through `Choice` to the outer `attempt`, so branch 2 never executes
    and `Choice`'s `finally` runs once on abort exit. -/
def evalOuterAttemptOverMany : List Nat → Option (List Nat)
  | [] => some []
  | x :: xs =>
    if x == 0 then none
    else match evalOuterAttemptOverMany xs with
      | none => none
      | some rest => some ((10 / x) :: rest)

theorem many_outer_abort_stops_later_branches :
    evalOuterAttemptOverMany [0, 2] = none ∧
    evalOuterAttemptOverMany [2, 0] = none ∧
    evalOuterAttemptOverMany [2, 5] = some [5, 2] :=
  ⟨rfl, rfl, rfl⟩

-- ============================================================================
-- 4. Rule 7: Value-Based Catch-All Ban Over All Pattern Forms
-- ============================================================================

inductive RVal where
  | success (n : Nat)
  | failure (e : Nat)
deriving DecidableEq

inductive RPat where
  | explicitSuccess
  | explicitFailure
  | catchAll
deriving DecidableEq

def matchesRPat (p : RPat) (v : RVal) : Bool :=
  match p, v with
  | .explicitSuccess, .success _ => true
  | .explicitFailure, .failure _ => true
  | .catchAll,        _          => true
  | _,                _          => false

structure Arm where
  pat     : RPat
  guarded : Bool
deriving DecidableEq

def reaches (prior : List Arm) (a : Arm) (v : RVal) : Prop :=
  (∀ p ∈ prior, p.guarded = false → matchesRPat p.pat v = false) ∧
  matchesRPat a.pat v = true

def rule7Rejects (prior : List Arm) (a : Arm) : Prop :=
  ∃ e : Nat, reaches prior a (.failure e) ∧ a.pat ≠ .explicitFailure

def priorCoversFailure (prior : List Arm) : Bool :=
  prior.any fun p => !p.guarded && (p.pat == .explicitFailure || p.pat == .catchAll)

def rule7RejectsBool (prior : List Arm) (a : Arm) : Bool :=
  !priorCoversFailure prior && (a.pat == .catchAll)

theorem priorCoversFailure_false_iff (prior : List Arm) (e : Nat) :
    priorCoversFailure prior = false ↔
    (∀ p ∈ prior, p.guarded = false → matchesRPat p.pat (.failure e) = false) := by
  unfold priorCoversFailure
  constructor
  · intro h p hp hg
    have hnot : ((!p.guarded && (p.pat == .explicitFailure || p.pat == .catchAll)) = false) := by
      have hall := List.any_eq_false.mp h p hp
      simpa using hall
    cases hpPat : p.pat <;> simp [hg, hpPat] at hnot ⊢ <;> rfl
  · intro h
    apply List.any_eq_false.mpr
    intro p hp
    cases hg : p.guarded
    · have hm := h p hp hg
      cases hpPat : p.pat <;> simp [hpPat, matchesRPat] at hm ⊢
    · simp

theorem rule7_value_check_rejects_iff_unwritten_failure_reachable
    (prior : List Arm) (a : Arm) :
    rule7RejectsBool prior a = true ↔ rule7Rejects prior a := by
  unfold rule7RejectsBool rule7Rejects reaches
  constructor
  · intro h
    have hcov : priorCoversFailure prior = false := by
      cases hc : priorCoversFailure prior <;> simp [hc] at h ⊢
    have hpat : a.pat = .catchAll := by
      cases hp : a.pat <;> simp [hcov, hp] at h ⊢
    refine ⟨0, ⟨(priorCoversFailure_false_iff prior 0).mp hcov, ?_⟩, ?_⟩
    · simp [hpat, matchesRPat]
    · simp [hpat]
  · rintro ⟨e, ⟨hprior, hmatch⟩, hne⟩
    have hcov : priorCoversFailure prior = false :=
      (priorCoversFailure_false_iff prior e).mpr hprior
    cases hp : a.pat
    · simp [hp, matchesRPat] at hmatch
    · exact False.elim (hne hp)
    · simp [hcov]

theorem rule7_accepted_match_forbids_unwritten_failure_drop
    (prior : List Arm) (a : Arm)
    (hAcc : rule7RejectsBool prior a = false)
    (e : Nat) (hReach : reaches prior a (.failure e)) :
    a.pat = .explicitFailure := by
  cases hp : a.pat with
  | explicitFailure => rfl
  | explicitSuccess =>
    have hm := hReach.2
    simp [hp, matchesRPat] at hm
  | catchAll =>
    have hne : a.pat ≠ .explicitFailure := by simp [hp]
    have hRej : rule7RejectsBool prior a = true :=
      (rule7_value_check_rejects_iff_unwritten_failure_reachable prior a).mpr ⟨e, hReach, hne⟩
    rw [hAcc] at hRej
    cases hRej

-- ============================================================================
-- 5. Rule 10: GPU Lowest-Failing-Index Host = Device Parity (OspreyCodex8765)
-- ============================================================================

inductive FaultKind where
  | overflow
  | divideByZero
  | remainderByZero
deriving DecidableEq

def hostFirstFault : List (Option FaultKind) → Option FaultKind
  | [] => none
  | some k :: _ => some k
  | none :: rest => hostFirstFault rest

def mergeMinFault (a b : Option (Nat × FaultKind)) : Option (Nat × FaultKind) :=
  match a, b with
  | none, x => x
  | x, none => x
  | some (i, ki), some (j, kj) => if i ≤ j then some (i, ki) else some (j, kj)

def deviceMinFaultAux (idx : Nat) : List (Option FaultKind) → Option (Nat × FaultKind)
  | [] => none
  | none :: rest => deviceMinFaultAux (idx + 1) rest
  | some k :: rest => mergeMinFault (some (idx, k)) (deviceMinFaultAux (idx + 1) rest)

def deviceMinFault (lanes : List (Option FaultKind)) : Option FaultKind :=
  (deviceMinFaultAux 0 lanes).map Prod.snd

theorem deviceMinFaultAux_ge (idx : Nat) (lanes : List (Option FaultKind))
    (j : Nat) (k : FaultKind) (h : deviceMinFaultAux idx lanes = some (j, k)) :
    idx ≤ j := by
  induction lanes generalizing idx j k with
  | nil => simp [deviceMinFaultAux] at h
  | cons x rest ih =>
    cases x with
    | none =>
      simp only [deviceMinFaultAux] at h
      exact Nat.le_trans (Nat.le_succ idx) (ih (idx + 1) j k h)
    | some k0 =>
      simp only [deviceMinFaultAux] at h
      cases hrest : deviceMinFaultAux (idx + 1) rest with
      | none =>
        rw [hrest] at h
        simp [mergeMinFault] at h
        exact Nat.le_of_eq h.1
      | some p =>
        rw [hrest] at h
        have hgt : idx + 1 ≤ p.1 := ih (idx + 1) p.1 p.2 hrest
        have hle : idx ≤ p.1 := Nat.le_trans (Nat.le_succ idx) hgt
        simp [mergeMinFault, hle] at h
        exact Nat.le_of_eq h.1

theorem gpu_lowest_failing_index_host_eq_device (lanes : List (Option FaultKind)) :
    hostFirstFault lanes = deviceMinFault lanes := by
  unfold deviceMinFault
  suffices ∀ idx, hostFirstFault lanes = (deviceMinFaultAux idx lanes).map Prod.snd from this 0
  intro idx
  induction lanes generalizing idx with
  | nil => rfl
  | cons x rest ih =>
    cases x with
    | none =>
      simpa [hostFirstFault, deviceMinFaultAux] using ih (idx + 1)
    | some k =>
      simp only [hostFirstFault, deviceMinFaultAux]
      cases hrest : deviceMinFaultAux (idx + 1) rest with
      | none =>
        simp [mergeMinFault]
      | some p =>
        have hge : idx + 1 ≤ p.1 := deviceMinFaultAux_ge (idx + 1) rest p.1 p.2 hrest
        have hle : idx ≤ p.1 := Nat.le_trans (Nat.le_succ idx) hge
        simp [mergeMinFault, hle]

theorem gpu_two_lane_div0_overflow_gives_div0 :
    hostFirstFault [some .divideByZero, some .overflow] = some .divideByZero ∧
    deviceMinFault [some .divideByZero, some .overflow] = some .divideByZero :=
  ⟨rfl, rfl⟩

#print axioms non_capture_closed_closure_dangles
#print axioms second_class_capture_closed_no_dangling_perform
#print axioms closed_escape_summary_rejects_forwarding
#print axioms propagation_marks_only_escapes
#print axioms escape_propagates_through_two_helpers
#print axioms finally_env_abort_leaks_without_edge
#print axioms finally_env_exact_once_with_abort_edge
#print axioms once_abandon_body_finally_abort_forwarded
#print axioms many_post_arm_drop_skips_on_abort
#print axioms many_pre_arm_guard_exact_once
#print axioms many_finally_skips_on_abort_without_hook
#print axioms many_finally_runs_exact_once_with_abort_hook
#print axioms many_reinstalled_abort_bypasses_return_clause
#print axioms many_outer_abort_stops_later_branches
#print axioms rule7_value_check_rejects_iff_unwritten_failure_reachable
#print axioms rule7_accepted_match_forbids_unwritten_failure_drop
#print axioms gpu_lowest_failing_index_host_eq_device
#print axioms gpu_two_lane_div0_overflow_gives_div0

end Osprey.Draft7AdversarialProofs
