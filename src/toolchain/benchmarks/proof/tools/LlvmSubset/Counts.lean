/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-ARC] Running compiled code on a 32-bit count that a theorem leaves open. Such a run stops
   where it compares, adds to or stores the count, because whether the count fits its word is not decided
   there. `run_to_word` runs up to that point and shows the word the run waits for; the facts below say
   what that word is for every count under `2 ^ 31`. The proof then goes on from there, and Lean's kernel
   checks the whole. The library does not import this file: only gates that use it build it. -/
import LlvmSubset.Compute
import LlvmSubset.Tactic
namespace LlvmSubset

section Tactic
open Lean Meta Elab Tactic

/-- Head-normal form, looked at from the inside: where a run waits for a word, the word it waits for. -/
private partial def waiting (e : Expr) : MetaM Expr := do
  let ran ← whnf e
  if let some app ← matchMatcherApp? ran then
    return { app with discrs := ← app.discrs.mapM waiting }.toExpr
  let .const name _ := ran.getAppFn | return ran
  let some (.recInfo info) := (← getEnv).find? name | return ran
  let some major := ran.getAppArgs[info.getMajorIdx]? | return ran
  return mkAppN ran.getAppFn (ran.getAppArgs.set! info.getMajorIdx (← waiting major))

/-- Runs the left side of an equation until it waits for a word that is marked irreducible. -/
elab "run_to_word" : tactic => do
  let goal ← getMainGoal
  goal.withContext do
    let some (_, lhs, rhs) := (← instantiateMVars (← goal.getType)).consumeMData.eq?
      | throwError "run_to_word: the goal is not an equality"
    replaceMainGoal [← goal.replaceTargetDefEq (← mkEq (← waiting lhs) rhs)]
end Tactic

private theorem below {n limit : Nat} (fits : n < limit) : Nat.ble limit n = false := by
  cases big : Nat.ble limit n
  · rfl
  · exact absurd (Nat.le_of_ble_eq_true big) (Nat.not_le_of_gt fits)

private theorem in_half {n : Nat} (fits : n < 2 ^ 31) :
    (intLe (Int.negOfNat (2 ^ 31)) (.ofNat n) && intLt (.ofNat n) (.ofNat (2 ^ 31))) = true := by
  change (true && !(Nat.ble (2 ^ 31) n)) = true
  rw [below fits]; rfl

theorem count_wraps {n : Nat} (fits : n < 2 ^ 31) : wrap (Ty.int 32).bits (.ofNat n) = .ofNat n := by
  rw [wrap, if_neg (by decide), forceNat_eq]; exact if_pos (in_half fits)

theorem count_read {n : Nat} (fits : n < 2 ^ 31) : asSigned (Ty.int 32).bits (.ofNat n) = .ofNat n := by
  rw [asSigned, if_neg (by decide)]; exact count_wraps fits

theorem count_unsigned {n : Nat} (fits : n < 2 ^ 31) : unsigned (Ty.int 32).bits (.ofNat n) = .ofNat n := by
  rw [unsigned, if_neg (by decide)]
  exact congrArg Int.ofNat (Nat.mod_eq_of_lt (Nat.lt_trans fits (by decide)))

/-! The words every count is compared with or added to. -/

theorem zero_read : asSigned (Ty.int 32).bits 0 = 0 := by kernel_rfl
theorem one_read : asSigned (Ty.int 32).bits 1 = 1 := by kernel_rfl
theorem one_unsigned : unsigned (Ty.int 32).bits 1 = 1 := by kernel_rfl
theorem less_read : asSigned (Ty.int 32).bits (-1) = -1 := by kernel_rfl

/-- One less than two or more. -/
theorem one_less (n : Nat) : signedAddFast ((Ty.int 32).bits + 1) (.ofNat (n + 2)) (-1) = .ofNat (n + 1) := by
  rw [signedAddFast_eq_add]; exact Int.subNatNat_of_le (Nat.le_add_left 1 (n + 1))

theorem one_less_fits {n : Nat} (fits : n + 2 < 2 ^ 31) :
    keeps .add (Ty.int 32).bits fitsSigned (.ofNat (n + 2)) (-1) = true := by
  rw [keeps, one_less, fitsSigned, forceNat_eq]; exact in_half (Nat.lt_of_succ_lt fits)

theorem one_less_wraps {n : Nat} (fits : n + 2 < 2 ^ 31) :
    wrap (Ty.int 32).bits (signedAddFast ((Ty.int 32).bits + 1) (.ofNat (n + 2)) (-1)) = .ofNat (n + 1) := by
  rw [one_less]; exact count_wraps (Nat.lt_of_succ_lt fits)

/-- One more than one or more. -/
theorem one_more (n : Nat) : signedAddFast ((Ty.int 32).bits + 1) (.ofNat (n + 1)) 1 = .ofNat (n + 2) := by
  rw [signedAddFast_eq_add]; rfl

theorem one_more_fits {n : Nat} (fits : n + 2 < 2 ^ 31) :
    keeps .add (Ty.int 32).bits fitsSigned (.ofNat (n + 1)) 1 = true := by
  rw [keeps, one_more, fitsSigned, forceNat_eq]; exact in_half fits

theorem one_more_fits_unsigned {n : Nat} (fits : n + 2 < 2 ^ 31) :
    keeps .add (Ty.int 32).bits fitsUnsigned (.ofNat (n + 1)) 1 = true := by
  rw [keeps, one_more]
  change (true && !(Nat.ble (2 ^ 32) (n + 2))) = true
  rw [below (Nat.lt_trans fits (by decide))]; rfl

theorem one_more_wraps {n : Nat} (fits : n + 2 < 2 ^ 31) :
    wrap (Ty.int 32).bits (signedAddFast ((Ty.int 32).bits + 1) (.ofNat (n + 1)) 1) = .ofNat (n + 2) := by
  rw [one_more]; exact count_wraps fits

/-- A count that can still grow is not the largest one. -/
theorem not_largest {n : Nat} (fits : n + 2 < 2 ^ 31) :
    intEq (.ofNat (n + 1)) (asSigned (Ty.int 32).bits 2147483647) = false := by
  rw [show asSigned (Ty.int 32).bits 2147483647 = .ofNat 2147483647 by kernel_rfl]
  change Nat.beq (n + 1) 2147483647 = false
  cases same : Nat.beq (n + 1) 2147483647
  · rfl
  · exact absurd (Nat.eq_of_beq_eq_true same) (Nat.ne_of_lt (Nat.lt_of_succ_lt_succ fits))

end LlvmSubset
