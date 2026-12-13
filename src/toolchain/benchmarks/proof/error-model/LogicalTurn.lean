/- [EFFECTS-FIBER-PERFORM] Model the owner and lease depth shared between
   effects_turn.h and the continuation mailbox. Physical thread switches
   carry the same logical token. -/
namespace LogicalTurn

-- A held turn carries the continuation's logical token and its nesting.
abbrev Held := Nat × Nat
abbrev Turn := Option Held

def acquire (caller : Nat) (turn : Turn) : Turn :=
  match turn with
  | none => some (caller, 0)
  | some (owner, depth) =>
    if caller = owner then some (owner, depth + 1) else none

def leave (caller : Nat) (turn : Turn) : Turn :=
  match turn with
  | none => none
  | some (owner, depth) =>
    if caller = owner then
      match depth with
      | 0 => none
      | n + 1 => some (owner, n)
    else some (owner, depth)

theorem independent_waits (caller owner depth : Nat) (distinct : caller ≠ owner) :
    acquire caller (some (owner, depth)) = none := by
  rw [acquire, if_neg distinct]

theorem nested_reentry_balances (owner depth : Nat) :
    leave owner (acquire owner (some (owner, depth))) = some (owner, depth) := by
  rw [acquire, if_pos (Eq.refl owner), leave, if_pos (Eq.refl owner)]

theorem independent_cannot_release (caller owner depth : Nat) (distinct : caller ≠ owner) :
    leave caller (some (owner, depth)) = some (owner, depth) := by
  rw [leave.eq_def]
  dsimp only
  rw [if_neg distinct]

theorem last_leave_admits_waiter (caller waiter : Nat) :
    acquire waiter (leave caller (acquire caller none)) = some (waiter, 0) := by
  change acquire waiter (leave caller (some (caller, 0))) = _
  rw [leave, if_pos (Eq.refl caller)]
  rfl

def handoff (current incoming : Option Nat) : Option Nat :=
  match incoming with
  | some owner => some owner
  | none => current

theorem resume_carries_driver_owner (current : Option Nat) (owner depth : Nat) :
    (handoff current (some owner)).map (fun caller => acquire caller (some (owner, depth))) =
      some (some (owner, depth + 1)) := by
  change some (acquire owner (some (owner, depth))) = _
  rw [acquire, if_pos (Eq.refl owner)]

theorem unowned_resume_preserves_body_owner (owner : Nat) :
    handoff (some owner) none = some owner := rfl

-- The local arithmetic ABI uses tags 1–3 for faults and 4 for a timed turn miss.
def localArithFault (tag : Nat) : Option Nat :=
  if tag = 4 then none else some (tag - 1)

theorem turn_deadline_bypasses_local_arith : localArithFault 4 = none := rfl

theorem local_arith_fault_tags_preserved :
    localArithFault 1 = some 0 ∧ localArithFault 2 = some 1 ∧ localArithFault 3 = some 2 :=
  ⟨rfl, rfl, rfl⟩

end LogicalTurn
