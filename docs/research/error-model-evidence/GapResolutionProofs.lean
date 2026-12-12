/- [ERR-MODEL-GAPS] Osprey-kernel proofs for all six signed Draft 7 gap resolutions
   (`docs/research/error-model-evidence/gap-resolution.md`, blob `6ff52b6ada6b`).
   Every theorem is `axioms: none`, replayed on `check-batch.{gc,arc,wasm}` via
   `verify_osprey_kernel.sh`, using only `rfl`, `cases`, `injection` and structural
   induction.

   1. [ERR-MODEL-GAPS-EXTERN]  Foreign totality (`![]` / `@requires()` vs omitted `div`)
   2. [ERR-MODEL-GAPS-CLOCK]   Relative `d: int` ms budget, `satAdd(now, d)`, nonpositive expiry
   3. [ERR-MODEL-GAPS-DAEMON]  Unforgeable `main`-issued `DaemonToken` and `DeadlineExceeded`
   4. [ERR-MODEL-GAPS-FINALLY] Default/ML `try … finally` desugaring parity (with `TryFinallyProofs.lean`)
   5. [ERR-MODEL-GAPS-PATTERN] Single-match closed-union check inside `Failure { error: … }`
   6. [ERR-MODEL-GAPS-GPU]     Rule 10 `ArithFault` result + `GpuBackend` abort separation
-/

namespace GapResolution

inductive Res (T E : Type) where
  | success : T → Res T E
  | failure : E → Res T E

inductive Opt (T : Type) where
  | some : T → Opt T
  | none : Opt T

/-! ## 1. Foreign totality — [ERR-MODEL-GAPS-EXTERN] -/

inductive ExternRow where
  | omitted
  | closedEmpty
  | otherEffect

inductive ExternFlavor where
  | defaultTypedTotal
  | defaultUnitTotal
  | mlTypedTotal
  | mlUnitTotal
  | pythonExternRequiresEmpty
  | defaultOmitted
  | mlOmitted
  | pythonExternOnly

def lowerExternFlavor : ExternFlavor → ExternRow
  | .defaultTypedTotal | .defaultUnitTotal | .mlTypedTotal | .mlUnitTotal
  | .pythonExternRequiresEmpty => .closedEmpty
  | .defaultOmitted | .mlOmitted | .pythonExternOnly => .omitted

def externRowAdmissible : ExternRow → Bool
  | .omitted | .closedEmpty => true
  | .otherEffect => false

def externCarriesDiv : ExternRow → Bool
  | .omitted => true
  | .closedEmpty => false
  | .otherEffect => true

def wrapperCarriesDiv (r : ExternRow) (bodyDiv : Bool) : Bool :=
  externCarriesDiv r || bodyDiv

def admissibleInTotalContext (hasDiv : Bool) : Bool := !hasDiv

theorem omitted_extern_carries_div : externCarriesDiv .omitted = true := rfl

theorem total_extern_has_no_div : externCarriesDiv .closedEmpty = false := rfl

theorem extern_rejects_other_effects : externRowAdmissible .otherEffect = false := rfl

theorem wrapper_propagates_omitted_extern_div (bodyDiv : Bool) :
    admissibleInTotalContext (wrapperCarriesDiv .omitted bodyDiv) = false := by
  cases bodyDiv <;> rfl

theorem total_extern_admissible_in_total_context :
    admissibleInTotalContext (wrapperCarriesDiv .closedEmpty false) = true := rfl

theorem total_flavors_lower_to_closed_empty :
    lowerExternFlavor .defaultTypedTotal = .closedEmpty ∧
    lowerExternFlavor .defaultUnitTotal = .closedEmpty ∧
    lowerExternFlavor .mlTypedTotal = .closedEmpty ∧
    lowerExternFlavor .mlUnitTotal = .closedEmpty ∧
    lowerExternFlavor .pythonExternRequiresEmpty = .closedEmpty :=
  ⟨rfl, rfl, rfl, rfl, rfl⟩

theorem omitted_flavors_carry_div :
    externCarriesDiv (lowerExternFlavor .defaultOmitted) = true ∧
    externCarriesDiv (lowerExternFlavor .mlOmitted) = true ∧
    externCarriesDiv (lowerExternFlavor .pythonExternOnly) = true :=
  ⟨rfl, rfl, rfl⟩

/-! ## 2. Deadline operand — [ERR-MODEL-GAPS-CLOCK] -/

inductive DeadlineExceeded where
  | deadlineExceeded

inductive Budget where
  | nonpos : Nat → Budget
  | pos : Nat → Budget

def natLt : Nat → Nat → Bool
  | 0, 0 => false
  | 0, _ + 1 => true
  | _ + 1, 0 => false
  | a + 1, b + 1 => natLt a b

def natLe : Nat → Nat → Bool
  | 0, _ => true
  | _ + 1, 0 => false
  | a + 1, b + 1 => natLe a b

def satAddCap (cap now d : Nat) : Nat :=
  match natLt cap (now + d) with
  | true => cap
  | false => now + d

def computeDeadline (cap now : Nat) : Budget → Nat
  | .nonpos _ => now
  | .pos d => satAddCap cap now d

def pollContinues (tick deadline : Nat) : Bool := natLt tick deadline

def commitTimed (tick deadline value : Nat) : Res Nat DeadlineExceeded :=
  match pollContinues tick deadline with
  | true => .success value
  | false => .failure .deadlineExceeded

theorem natLt_irrefl : ∀ n, natLt n n = false
  | 0 => rfl
  | n + 1 => natLt_irrefl n

theorem natLe_refl : ∀ n, natLe n n = true
  | 0 => rfl
  | n + 1 => natLe_refl n

theorem natLe_succ_right : ∀ a b, natLe a b = true → natLe a (b + 1) = true
  | 0, _, _ => rfl
  | _ + 1, 0, h => Bool.noConfusion h
  | a + 1, b + 1, h => natLe_succ_right a b h

theorem natLe_add_right (a : Nat) : ∀ b, natLe a (a + b) = true
  | 0 => natLe_refl a
  | b + 1 => natLe_succ_right a (a + b) (natLe_add_right a b)

theorem natLt_succ_self : ∀ n, natLt n (n + 1) = true
  | 0 => rfl
  | n + 1 => natLt_succ_self n

theorem natLt_succ_right : ∀ a b, natLt a b = true → natLt a (b + 1) = true
  | 0, _, _ => rfl
  | _ + 1, 0, h => Bool.noConfusion h
  | a + 1, b + 1, h => natLt_succ_right a b h

theorem natLt_add_pos (a : Nat) : ∀ d, natLt a (a + (d + 1)) = true
  | 0 => natLt_succ_self a
  | d + 1 => natLt_succ_right a (a + (d + 1)) (natLt_add_pos a d)

theorem nonpos_budget_expires_at_first_poll (cap now k : Nat) :
    pollContinues now (computeDeadline cap now (.nonpos k)) = false :=
  natLt_irrefl now

theorem pos_budget_never_wraps_below_now (cap now d : Nat) (h : natLe now cap = true) :
    natLe now (computeDeadline cap now (.pos d)) = true := by
  show natLe now (match natLt cap (now + d) with | true => cap | false => now + d) = true
  cases natLt cap (now + d)
  · exact natLe_add_right now d
  · exact h

theorem pos_budget_under_cap_allows_initial_poll (cap now d : Nat)
    (h : natLt now cap = true) :
    pollContinues now (computeDeadline cap now (.pos (d + 1))) = true := by
  show natLt now (match natLt cap (now + (d + 1)) with | true => cap | false => now + (d + 1)) = true
  cases natLt cap (now + (d + 1))
  · exact natLt_add_pos now d
  · exact h

theorem deadline_equality_expires_on_commit (d v : Nat) :
    commitTimed d d v = .failure .deadlineExceeded := by
  unfold commitTimed pollContinues
  rw [natLt_irrefl]

theorem before_deadline_commit_succeeds (t v : Nat) :
    commitTimed t (t + 1) v = .success v := by
  unfold commitTimed pollContinues
  rw [natLt_succ_self]

theorem wrapping_add_counterexample : natLt 8 ((8 + 5) % 10) = false := rfl

def remainingTime : Nat → Nat → Nat
  | _, 0 => 0
  | 0, cutoff + 1 => cutoff + 1
  | tick + 1, cutoff + 1 => remainingTime tick cutoff

theorem no_time_remains_at_or_after_cutoff :
    ∀ cutoff tick : Nat, cutoff ≤ tick → remainingTime tick cutoff = 0
  | 0, 0, _ => rfl
  | 0, _ + 1, _ => rfl
  | cutoff + 1, 0, expired => False.elim (Nat.not_succ_le_zero cutoff expired)
  | cutoff + 1, tick + 1, expired =>
    no_time_remains_at_or_after_cutoff cutoff tick (Nat.le_of_succ_le_succ expired)

theorem remaining_time_is_positive_before_cutoff :
    ∀ cutoff tick : Nat, tick < cutoff → 0 < remainingTime tick cutoff
  | 0, tick, before => False.elim (Nat.not_succ_le_zero tick before)
  | cutoff + 1, 0, _ => Nat.zero_lt_succ cutoff
  | cutoff + 1, tick + 1, before =>
    remaining_time_is_positive_before_cutoff cutoff tick (Nat.lt_of_succ_lt_succ before)

/-! ## 3. Daemon token and expiry value — [ERR-MODEL-GAPS-DAEMON] -/

inductive TokenOrigin where
  | fromMain
  | forged
  | omitted

inductive SpawnKind where
  | undated
  | timed
  | daemon : TokenOrigin → SpawnKind

inductive FiberType where
  | plainT
  | timedResult
  | timedTryResult

def tokenValid : TokenOrigin → Bool
  | .fromMain => true
  | .forged | .omitted => false

def checkSpawn (hasDiv bodyHasTry : Bool) : SpawnKind → Opt FiberType
  | .undated => if hasDiv then .none else .some .plainT
  | .timed => if bodyHasTry then .some .timedTryResult else .some .timedResult
  | .daemon tok => if tokenValid tok then .some .plainT else .none

def canExpire : SpawnKind → Bool
  | .timed => true
  | .undated | .daemon _ => false

inductive FiberExit where
  | value : Nat → FiberExit
  | arithFault : FiberExit
  | deadlineExceeded : FiberExit

def innerTry : FiberExit → FiberExit
  | .value v => .value v
  | .arithFault => .value 0
  | .deadlineExceeded => .deadlineExceeded

theorem forged_daemon_token_rejected (hasDiv bodyTry : Bool) :
    checkSpawn hasDiv bodyTry (.daemon .forged) = .none := rfl

theorem omitted_daemon_token_rejected (hasDiv bodyTry : Bool) :
    checkSpawn hasDiv bodyTry (.daemon .omitted) = .none := rfl

theorem main_daemon_token_accepted_awaits_plain (bodyTry : Bool) :
    checkSpawn true bodyTry (.daemon .fromMain) = .some .plainT := rfl

theorem undated_div_rejected (bodyTry : Bool) :
    checkSpawn true bodyTry .undated = .none := rfl

theorem timed_try_worker_exact_type :
    checkSpawn true true .timed = .some .timedTryResult := rfl

theorem daemon_cannot_expire (tok : TokenOrigin) :
    canExpire (.daemon tok) = false := rfl

theorem deadline_bypasses_inner_try :
    innerTry .deadlineExceeded = .deadlineExceeded := rfl

/-! ## 4. Cleanup spelling — [ERR-MODEL-GAPS-FINALLY] -/

inductive TryFinallySurface where
  | defaultBraced
  | mlIndented

inductive LoweredHandler where
  | sealedArithWithFinally

def lowerTryFinally : TryFinallySurface → LoweredHandler
  | .defaultBraced | .mlIndented => .sealedArithWithFinally

theorem default_and_ml_try_finally_lower_identically :
    lowerTryFinally .defaultBraced = lowerTryFinally .mlIndented := rfl

/-! ## 5. Failure cases within a single match — [ERR-MODEL-GAPS-PATTERN] -/

inductive LoadCase where
  | notFound
  | parse
  | timeout

def loadCaseBeq : LoadCase → LoadCase → Bool
  | .notFound, .notFound => true
  | .parse, .parse => true
  | .timeout, .timeout => true
  | _, _ => false

inductive ErrPat where
  | wholeWild
  | named : LoadCase → ErrPat

inductive ResArm where
  | successArm
  | failureArm : ErrPat → ResArm
  | topWild

def hasNamedCase : List ResArm → Bool
  | [] => false
  | .failureArm (.named _) :: _ => true
  | _ :: rest => hasNamedCase rest

def coversCase (c : LoadCase) : List ResArm → Bool
  | [] => false
  | .failureArm (.named d) :: rest => loadCaseBeq c d || coversCase c rest
  | .failureArm .wholeWild :: _ => true
  | .topWild :: _ => true
  | .successArm :: rest => coversCase c rest

def allCasesCovered (arms : List ResArm) : Bool :=
  coversCase .notFound arms && coversCase .parse arms && coversCase .timeout arms

def checkGap5Arms (inspected : Bool) (prior : List ResArm) : List ResArm → Bool
  | [] => allCasesCovered prior
  | .successArm :: rest => checkGap5Arms inspected (prior ++ [.successArm]) rest
  | .topWild :: rest =>
      if allCasesCovered prior then checkGap5Arms inspected (prior ++ [.topWild]) rest else false
  | .failureArm (.named c) :: rest =>
      checkGap5Arms inspected (prior ++ [.failureArm (.named c)]) rest
  | .failureArm .wholeWild :: rest =>
      if inspected then
        if allCasesCovered prior then checkGap5Arms inspected (prior ++ [.failureArm .wholeWild]) rest
        else false
      else
        checkGap5Arms inspected (prior ++ [.failureArm .wholeWild]) rest

def checkGap5Match (arms : List ResArm) : Bool :=
  checkGap5Arms (hasNamedCase arms) [] arms

def checkOrdinarySeparateMatch : List ErrPat → Bool
  | [] => false
  | .wholeWild :: _ => true
  | .named _ :: rest => checkOrdinarySeparateMatch rest

theorem whole_failure_discard_accepted :
    checkGap5Match [.successArm, .failureArm .wholeWild] = true := rfl

theorem partial_failure_wildcard_rejected :
    checkGap5Match [.successArm, .failureArm (.named .notFound), .failureArm .wholeWild] = false := rfl

theorem explicit_exhaustive_failure_accepted :
    checkGap5Match [
      .successArm,
      .failureArm (.named .notFound),
      .failureArm (.named .parse),
      .failureArm (.named .timeout)
    ] = true := rfl

theorem adding_timeout_breaks_missing_arm :
    checkGap5Match [
      .successArm,
      .failureArm (.named .notFound),
      .failureArm (.named .parse)
    ] = false := rfl

theorem top_level_wildcard_reaching_failure_rejected :
    checkGap5Match [.successArm, .topWild] = false := rfl

theorem separate_ordinary_match_allows_wildcard :
    checkOrdinarySeparateMatch [.named .notFound, .wholeWild] = true := rfl

/-! [ERR-MATCH] activation: the check runs only where an arm names a `Result` constructor.
   A match whose arms are all wildcards or bindings forwards the whole `Result`. -/

def namesResultCtor : List ResArm → Bool
  | [] => false
  | .topWild :: rest => namesResultCtor rest
  | _ :: _ => true

def checkResultMatch (arms : List ResArm) : Bool :=
  if namesResultCtor arms then checkGap5Match arms else true

theorem wildcard_only_match_is_inactive :
    ∀ n, checkResultMatch (List.replicate (n + 1) .topWild) = true := by
  intro n
  have h : ∀ k, namesResultCtor (List.replicate k .topWild) = false := by
    intro k
    induction k with
    | zero => rfl
    | succ k ih => exact ih
  unfold checkResultMatch
  rw [h]
  rfl

theorem whole_result_forwarding_accepted : checkResultMatch [.topWild] = true := rfl

theorem success_arm_activates_failure_check :
    checkResultMatch [.successArm, .topWild] = false := rfl

theorem failure_arm_activates_failure_check :
    checkResultMatch [.failureArm (.named .notFound), .topWild] = false := rfl

theorem every_named_case_activates_sibling_wildcard_rejection (c : LoadCase) :
    checkResultMatch [.successArm, .failureArm (.named c), .failureArm .wholeWild] = false := by
  cases c <;> rfl

theorem every_unnamed_case_rejects_missing_arm (c : LoadCase) :
    checkResultMatch [.successArm, .failureArm (.named c)] = false := by
  cases c <;> rfl

/-! ## 6. GPU kernel fault and `GpuBackend` abort — [ERR-MODEL-GAPS-GPU] -/

inductive ArithKind where
  | overflow
  | divideByZero
  | remainderByZero

inductive GpuBackendFault where
  | outOfMemory
  | noAdapter
  | kernelDeclined
  | compileFailed
  | dispatchFailed
  | readbackFailed

inductive GpuMode where
  | host
  | forcedDevice

inductive GpuStepResult where
  | ok : Nat → GpuStepResult
  | arithFail : ArithKind → GpuStepResult
  | backendAbort : GpuBackendFault → GpuStepResult

inductive OuterTrySeen where
  | successOfOk : Nat → OuterTrySeen
  | successOfArithFail : ArithKind → OuterTrySeen
  | backendAbort : GpuBackendFault → OuterTrySeen

def outerTryGpu : GpuStepResult → OuterTrySeen
  | .ok v => .successOfOk v
  | .arithFail k => .successOfArithFail k
  | .backendAbort f => .backendAbort f

def launchGpu (mode : GpuMode) (oom declined : Bool) (kernelRes : Res Nat ArithKind) :
    Nat × GpuStepResult :=
  if oom then (0, .backendAbort .outOfMemory)
  else match mode with
    | .forcedDevice =>
        if declined then (0, .backendAbort .kernelDeclined)
        else match kernelRes with
          | .success v => (0, .ok v)
          | .failure k => (0, .arithFail k)
    | .host =>
        match kernelRes with
        | .success v => (1, .ok v)
        | .failure k => (1, .arithFail k)

def runSelector (step : GpuStepResult) : Nat × Res (Res Nat ArithKind) GpuBackendFault :=
  match step with
  | .ok v => (1, .success (.success v))
  | .arithFail k => (1, .success (.failure k))
  | .backendAbort f => (1, .failure f)

theorem gpu_arith_fault_stays_bare_result (mode : GpuMode) (k : ArithKind) :
    (launchGpu mode false false (.failure k)).2 = .arithFail k := by
  cases mode <;> rfl

theorem outer_try_yields_success_of_arith_failure (k : ArithKind) :
    outerTryGpu (.arithFail k) = .successOfArithFail k := rfl

theorem backend_abort_crosses_try_untouched (f : GpuBackendFault) :
    outerTryGpu (.backendAbort f) = .backendAbort f := rfl

theorem backend_abort_runs_cleanup_and_reaches_selector (f : GpuBackendFault) :
    runSelector (.backendAbort f) = (1, .failure f) := rfl

theorem forced_device_decline_never_retries_host (kr : Res Nat ArithKind) :
    launchGpu .forcedDevice false true kr = (0, .backendAbort .kernelDeclined) := rfl

theorem gpu_oom_never_fabricates_empty_or_arith (mode : GpuMode) (decl : Bool)
    (kr : Res Nat ArithKind) :
    launchGpu mode true decl kr = (0, .backendAbort .outOfMemory) := rfl

/-! ## 7. Recursion termination — [ERR-DEADLINE] structural descent

   A recursive function is total when every self-call passes a strict part of
   its parameter that a `match` took apart (Abel and Altenkirch, JFP 2002;
   Koka's `div` inference, Leijen, MSFP 2014). `Tree` stands for any finite
   data a `match` destructures (a list's `[_, ...rest]` is `node _ rest`). The
   node arm may call itself on the left or right part, or on the whole
   parameter; `descends` is the check. `run` evaluates with fuel, `none` meaning
   the fuel ran out. -/

inductive Tree where
  | leaf : Tree
  | node : Tree → Tree → Tree

def size : Tree → Nat
  | .leaf => 0
  | .node l r => size l + size r + 1

inductive Arm where
  | lit : Nat → Arm
  | onLeft : Arm
  | onRight : Arm
  | onWhole : Arm
  | plus : Arm → Arm → Arm

def descends : Arm → Bool
  | .onWhole => false
  | .plus a b => descends a && descends b
  | _ => true

def both : Option Nat → Option Nat → Option Nat
  | some x, some y => some (x + y)
  | _, _ => none

def arm (call : Tree → Option Nat) (l r whole : Tree) : Arm → Option Nat
  | .lit n => some n
  | .onLeft => call l
  | .onRight => call r
  | .onWhole => call whole
  | .plus a b => both (arm call l r whole a) (arm call l r whole b)

def run (z : Nat) (body : Arm) : Nat → Tree → Option Nat
  | 0, _ => none
  | _ + 1, .leaf => some z
  | k + 1, .node l r => arm (run z body k) l r (.node l r) body

def Done (o : Option Nat) : Prop := ∃ n, o = some n

theorem descending_arm_finishes (call : Tree → Option Nat) (l r w : Tree)
    (hl : Done (call l)) (hr : Done (call r)) :
    ∀ b, descends b = true → Done (arm call l r w b)
  | .lit n, _ => ⟨n, rfl⟩
  | .onLeft, _ => hl
  | .onRight, _ => hr
  | .onWhole, h => Bool.noConfusion h
  | .plus a b, h => by
    cases ha : descends a with
    | false =>
      have h' : (descends a && descends b) = true := h
      rw [ha] at h'
      exact Bool.noConfusion h'
    | true =>
      have h' : (descends a && descends b) = true := h
      rw [ha] at h'
      have ⟨x, hx⟩ := descending_arm_finishes call l r w hl hr a ha
      have ⟨y, hy⟩ := descending_arm_finishes call l r w hl hr b h'
      exact ⟨x + y, by show both (arm call l r w a) (arm call l r w b) = some (x + y); rw [hx, hy]; rfl⟩

theorem descending_recursion_terminates (z : Nat) (b : Arm) (hb : descends b = true) :
    ∀ t k, size t < k → Done (run z b k t)
  | .leaf, 0, h => absurd h (Nat.not_lt_zero _)
  | .leaf, _ + 1, _ => ⟨z, rfl⟩
  | .node _ _, 0, h => absurd h (Nat.not_lt_zero _)
  | .node l r, k + 1, h =>
    have hm : size l + size r < k := Nat.lt_of_succ_lt_succ h
    descending_arm_finishes (run z b k) l r (.node l r)
      (descending_recursion_terminates z b hb l k (Nat.lt_of_le_of_lt (Nat.le_add_right _ _) hm))
      (descending_recursion_terminates z b hb r k (Nat.lt_of_le_of_lt (Nat.le_add_left _ _) hm))
      b hb

theorem whole_parameter_call_is_rejected : descends .onWhole = false := rfl

theorem tail_descent_is_accepted : descends (.plus (.lit 1) .onRight) = true := rfl

theorem whole_parameter_call_never_returns (z : Nat) (l r : Tree) :
    ∀ k, run z .onWhole k (.node l r) = none
  | 0 => rfl
  | k + 1 => whole_parameter_call_never_returns z l r k

/-! ### Fixed decreasing parameter

   `calls a b` lists the argument pairs a two-parameter body calls itself
   with. When the first parameter shrinks on every call the recursion ends;
   letting each call pick its own shrinking parameter does not: `ping` shrinks
   `a` on one call and `b` on the next, and loops. -/

def sumAll (z : Nat) : List (Option Nat) → Option Nat
  | [] => some z
  | o :: rest => both o (sumAll z rest)

def runPair (z : Nat) (calls : Tree → Tree → List (Tree × Tree)) :
    Nat → Tree → Tree → Option Nat
  | 0, _, _ => none
  | k + 1, a, b => sumAll z ((calls a b).map (fun c => runPair z calls k c.1 c.2))

theorem every_result_done (z : Nat) (f : Tree × Tree → Option Nat) :
    ∀ l : List (Tree × Tree), (∀ c, List.Mem c l → Done (f c)) → Done (sumAll z (l.map f))
  | [], _ => ⟨z, rfl⟩
  | c :: rest, h =>
    have ⟨x, hx⟩ := h c (List.Mem.head rest)
    have ⟨y, hy⟩ := every_result_done z f rest (fun d hd => h d (List.Mem.tail c hd))
    ⟨x + y, by show both (f c) (sumAll z (rest.map f)) = some (x + y); rw [hx, hy]; rfl⟩

theorem fixed_parameter_descent_terminates (z : Nat) (calls : Tree → Tree → List (Tree × Tree))
    (shrinks : ∀ a b c, List.Mem c (calls a b) → size c.1 < size a) :
    ∀ k a b, size a < k → Done (runPair z calls k a b)
  | 0, _, _, h => absurd h (Nat.not_lt_zero _)
  | k + 1, a, b, h =>
    every_result_done z (fun c => runPair z calls k c.1 c.2) (calls a b) (fun c hc =>
      fixed_parameter_descent_terminates z calls shrinks k c.1 c.2
        (Nat.lt_of_lt_of_le (shrinks a b c hc) (Nat.le_of_lt_succ h)))

def ping : Tree → Tree → List (Tree × Tree)
  | .node al _, b => [(al, .node b b)]
  | .leaf, .node bl _ => [(.node .leaf .leaf, bl)]
  | .leaf, .leaf => []

def pair1 : Tree := .node .leaf .leaf

theorem ping_first_call_shrinks_a : size (.leaf : Tree) < size pair1 := Nat.lt_succ_self 0

theorem ping_second_call_shrinks_b : size pair1 < size (.node pair1 pair1 : Tree) :=
  Nat.lt_succ_of_le (Nat.le_add_left 1 1)

theorem per_call_parameter_choice_loops (z : Nat) :
    ∀ k, runPair z ping k pair1 pair1 = none ∧ runPair z ping k .leaf (.node pair1 pair1) = none
  | 0 => ⟨rfl, rfl⟩
  | k + 1 =>
    have ih := per_call_parameter_choice_loops z k
    ⟨by show both (runPair z ping k .leaf (.node pair1 pair1)) (some z) = none; rw [ih.2]; rfl,
     by show both (runPair z ping k pair1 pair1) (some z) = none; rw [ih.1]; rfl⟩

/-! ### Bounded integer descent

   A row walk `rowDot(…, c + 1)` terminates when the same parameter advances
   by one only under a dominating strict comparison against a bound passed
   unchanged. The distance `b - p` shrinks on every call, and `p < b ≤ max`
   keeps `p + 1` inside the signed width. An equality-only guard does not
   bound a walk that starts past `b`, and a bound that moves with `p` never
   closes the gap. -/

def ascend (b z : Nat) : Nat → Nat → Option Nat
  | 0, _ => none
  | k + 1, p => match Nat.blt p b with
    | true => ascend b z k (p + 1)
    | false => some z

theorem strict_bounded_ascent_terminates (b z : Nat) :
    ∀ k p d, b = p + d → d < k → Done (ascend b z k p)
  | 0, _, _, _, h => absurd h (Nat.not_lt_zero _)
  | k + 1, p, d, hb, h => by
    show Done (match Nat.blt p b with | true => ascend b z k (p + 1) | false => some z)
    cases hl : Nat.blt p b with
    | false => exact ⟨z, rfl⟩
    | true =>
      cases d with
      | zero =>
        have hle : p + 1 ≤ b := Nat.le_of_ble_eq_true hl
        rw [hb] at hle
        exact absurd hle (Nat.not_succ_le_self p)
      | succ d =>
        exact strict_bounded_ascent_terminates b z k (p + 1) d
          (hb.trans (Nat.succ_add p d).symm) (Nat.lt_of_succ_lt_succ h)

def descend (b z : Nat) : Nat → Nat → Option Nat
  | 0, _ => none
  | k + 1, p => match p with
    | 0 => some z
    | q + 1 => match Nat.blt b (q + 1) with
      | true => descend b z k q
      | false => some z

theorem strict_bounded_descent_terminates (b z : Nat) :
    ∀ k p, p < k → Done (descend b z k p)
  | 0, _, h => absurd h (Nat.not_lt_zero _)
  | _ + 1, 0, _ => ⟨z, rfl⟩
  | k + 1, q + 1, h => by
    show Done (match Nat.blt b (q + 1) with | true => descend b z k q | false => some z)
    cases Nat.blt b (q + 1) with
    | false => exact ⟨z, rfl⟩
    | true => exact strict_bounded_descent_terminates b z k q (Nat.lt_of_succ_lt_succ h)

theorem strict_step_fits_width (p b max : Nat) (hp : p < b) (hb : b ≤ max) : p + 1 ≤ max :=
  Nat.le_trans hp hb

/-- A signed `w`-bit integer in two's complement, held biased by `2^(w-1)`:
    `biased = value + 2^(w-1)`, so the minimum is `0`, order is `Nat` order and
    `+ 1` is `Nat` successor. Negative values and the minimum are covered. -/
structure Signed (w : Nat) where
  biased : Nat

def Signed.lt {w : Nat} (a b : Signed w) : Bool := Nat.blt a.biased b.biased

def Signed.succ {w : Nat} (a : Signed w) : Signed w := ⟨a.biased + 1⟩

def ascendSigned {w : Nat} (b : Signed w) (z : Nat) : Nat → Signed w → Option Nat
  | 0, _ => none
  | k + 1, p => match p.lt b with
    | true => ascendSigned b z k p.succ
    | false => some z

theorem signed_bounded_ascent_terminates {w : Nat} (b : Signed w) (z : Nat) :
    ∀ k (p : Signed w) d, b.biased = p.biased + d → d < k → Done (ascendSigned b z k p)
  | 0, _, _, _, h => absurd h (Nat.not_lt_zero _)
  | k + 1, p, d, hb, h => by
    show Done (match Nat.blt p.biased b.biased with
      | true => ascendSigned b z k p.succ | false => some z)
    cases hl : Nat.blt p.biased b.biased with
    | false => exact ⟨z, rfl⟩
    | true =>
      cases d with
      | zero =>
        have hle : p.biased + 1 ≤ b.biased := Nat.le_of_ble_eq_true hl
        rw [hb] at hle
        exact absurd hle (Nat.not_succ_le_self p.biased)
      | succ d =>
        exact signed_bounded_ascent_terminates b z k p.succ d
          (hb.trans (Nat.succ_add p.biased d).symm) (Nat.lt_of_succ_lt_succ h)

def Signed.pred {w : Nat} (a : Signed w) : Signed w := ⟨a.biased - 1⟩

def descendSigned {w : Nat} (b : Signed w) (z : Nat) : Nat → Signed w → Option Nat
  | 0, _ => none
  | k + 1, p => match b.lt p with
    | true => descendSigned b z k p.pred
    | false => some z

theorem signed_bounded_descent_terminates {w : Nat} (b : Signed w) (z : Nat) :
    ∀ k (p : Signed w), p.biased < k → Done (descendSigned b z k p)
  | 0, _, h => absurd h (Nat.not_lt_zero _)
  | k + 1, p, h => by
    show Done (match Nat.blt b.biased p.biased with
      | true => descendSigned b z k p.pred | false => some z)
    cases hl : Nat.blt b.biased p.biased with
    | false => exact ⟨z, rfl⟩
    | true =>
      cases hp : p.biased with
      | zero =>
        have hle : b.biased + 1 ≤ p.biased := Nat.le_of_ble_eq_true hl
        rw [hp] at hle
        exact absurd hle (Nat.not_succ_le_zero _)
      | succ q =>
        have hq : p.pred.biased = q := by show p.biased - 1 = q; rw [hp]; rfl
        apply signed_bounded_descent_terminates b z k p.pred
        rw [hq]
        rw [hp] at h
        exact Nat.lt_of_succ_lt_succ h

/-- `b < p` keeps `p - 1` at or above the minimum: the biased value stays a
    natural number, so the step never leaves the width from below. -/
theorem signed_descent_step_fits_width {w : Nat} (p b : Signed w)
    (hp : b.biased < p.biased) : p.pred.biased + 1 = p.biased :=
  Nat.succ_pred_eq_of_pos (Nat.lt_of_le_of_lt (Nat.zero_le _) hp)

/-- `p < b` and `b ≤ max` keep `p + 1` within the width, from the minimum up. -/
theorem signed_step_fits_width {w : Nat} (p b : Signed w) (hp : p.biased < b.biased)
    (hb : b.biased ≤ 2 ^ w - 1) : p.succ.biased ≤ 2 ^ w - 1 :=
  Nat.le_trans hp hb

/-- Floats are excluded: past `2^53`, `x + 1.0` rounds back to `x`, so a
    walk under `x < 1e20` stops moving. `roundedWalk` takes that rounded step. -/
def roundedWalk (b z : Nat) : Nat → Nat → Option Nat
  | 0, _ => none
  | k + 1, x => match Nat.blt x b with
    | true => roundedWalk b z k x
    | false => some z

theorem rounded_float_step_never_returns (b z x : Nat) (hx : x < b) :
    ∀ k, roundedWalk b z k x = none
  | 0 => rfl
  | k + 1 => by
    show (match Nat.blt x b with | true => roundedWalk b z k x | false => some z) = none
    have hl : Nat.blt x b = true := Nat.ble_eq_true_of_le hx
    rw [hl]
    exact rounded_float_step_never_returns b z x hx k

def equalityWalk (b z : Nat) : Nat → Nat → Option Nat
  | 0, _ => none
  | k + 1, p => match Nat.beq p b with
    | true => some z
    | false => equalityWalk b z k (p + 1)

theorem equality_guard_past_bound_never_returns (b z : Nat) :
    ∀ k d, equalityWalk b z k (b + d + 1) = none
  | 0, _ => rfl
  | k + 1, d => by
    show (match Nat.beq (b + d + 1) b with
      | true => some z | false => equalityWalk b z k (b + d + 1 + 1)) = none
    cases hq : Nat.beq (b + d + 1) b with
    | true =>
      have e : b + d + 1 = b := Nat.eq_of_beq_eq_true hq
      have hle : b + d + 1 ≤ b + d := Nat.le_trans (Nat.le_of_eq e) (Nat.le_add_right b d)
      exact absurd hle (Nat.not_succ_le_self (b + d))
    | false => exact equality_guard_past_bound_never_returns b z k (d + 1)

def movingBound (z : Nat) : Nat → Nat → Nat → Option Nat
  | 0, _, _ => none
  | k + 1, p, b => match Nat.blt p b with
    | true => movingBound z k (p + 1) (b + 1)
    | false => some z

theorem moving_bound_never_closes (z : Nat) :
    ∀ k p d, movingBound z k p (p + d + 1) = none
  | 0, _, _ => rfl
  | k + 1, p, d => by
    show (match Nat.blt p (p + d + 1) with
      | true => movingBound z k (p + 1) (p + d + 1 + 1) | false => some z) = none
    have hlt : Nat.blt p (p + d + 1) = true :=
      Nat.ble_eq_true_of_le (Nat.succ_le_succ (Nat.le_add_right p d))
    rw [hlt]
    have e : p + d + 1 + 1 = (p + 1) + d + 1 := by rw [Nat.succ_add p d]
    rw [e]
    exact moving_bound_never_closes z k (p + 1) d

end GapResolution
