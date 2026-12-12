/- [ERR-MODEL-GAPS-PATTERN] [ERR-MATCH] Osprey-kernel proofs for the single-match closed-union
   check inside `Failure { error: … }` and for when the check activates
   (`docs/research/error-model-evidence/gap-resolution.md`). Every theorem is `axioms: none`,
   replayed on `check-batch.{gc,arc,wasm}` via `verify_osprey_kernel.sh`, using only `rfl`,
   `cases`, `rw` and structural induction. Moved out of `GapResolutionProofs.lean` unchanged.
-/

namespace FailurePattern

/-! ## Failure cases within a single match — [ERR-MODEL-GAPS-PATTERN] -/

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


end FailurePattern
