/- [RESILIENCE-BREAKER] Model the serialized probe transitions after cooldown,
   including cancellation that discards the committed admission answer.
   [RESILIENCE-RETRY] Model the decision made after a failed request.
   These are model proofs. The implementation must prove its emitted IR. -/

namespace Workflow

inductive Circuit where
  | closed (generation : Nat)
  | open (generation : Nat)
  | halfOpen (generation ticket : Nat)
  | exhausted

def advance (cap previous : Nat) (build : Nat → Circuit) : Circuit :=
  if previous < cap then build (previous + 1) else .exhausted

def issueTicket (cap previous : Nat) : Option Nat :=
  if previous < cap then some (previous + 1) else none

def admitAfterCooldown (cap ticket : Nat) : Circuit → Circuit
  | .open generation => advance cap generation (fun next => .halfOpen next ticket)
  | other => other

def probePermit (ticket : Nat) : Circuit → Bool
  | .halfOpen _ owner => if ticket = owner then true else false
  | _ => false

inductive Report where
  | abandoned
  | finished (generation : Nat) (healthy : Bool)

def settleProbe (cap ticket : Nat) (report : Report) : Circuit → Circuit
  | .halfOpen generation owner =>
    if ticket = owner then
      match report with
      | .abandoned => advance cap generation .open
      | .finished reported healthy =>
        if reported = generation then
          match healthy with
          | true => advance cap generation .closed
          | false => advance cap generation .open
        else .halfOpen generation owner
    else .halfOpen generation owner
  | other => other

theorem first_ticket_owns_probe (cap gen ticket : Nat) (fresh : gen < cap) :
    admitAfterCooldown cap ticket (.open gen) = .halfOpen (gen + 1) ticket := by
  simp only [admitAfterCooldown, advance, if_pos fresh]

theorem second_ticket_cannot_take_probe (cap gen owner second : Nat)
    (distinct : second ≠ owner) :
    probePermit second (admitAfterCooldown cap second (.halfOpen gen owner)) = false := by
  simp only [admitAfterCooldown, probePermit, if_neg distinct]

theorem foreign_ticket_cannot_settle_probe (cap gen ticket owner : Nat)
    (distinct : ticket ≠ owner) (report : Report) :
    settleProbe cap ticket report (.halfOpen gen owner) = .halfOpen gen owner := by
  simp only [settleProbe, if_neg distinct]

theorem stale_generation_cannot_settle_probe (cap gen reportGen owner : Nat)
    (stale : reportGen ≠ gen) (healthy : Bool) :
    settleProbe cap owner (.finished reportGen healthy) (.halfOpen gen owner) =
      .halfOpen gen owner := by
  simp only [settleProbe, if_true, if_neg stale]

theorem discarded_grant_still_reopens (cap gen ticket : Nat)
    (admissible : gen < cap) (nextAdmissible : gen + 1 < cap) :
    settleProbe cap ticket .abandoned (admitAfterCooldown cap ticket (.open gen)) =
      .open (gen + 1 + 1) := by
  rw [first_ticket_owns_probe cap gen ticket admissible]
  simp only [settleProbe, advance, if_true, if_pos nextAdmissible]

theorem healthy_probe_survives_finalization (cap gen ticket : Nat) (fresh : gen < cap) :
    settleProbe cap ticket .abandoned
      (settleProbe cap ticket (.finished gen true) (.halfOpen gen ticket)) =
      .closed (gen + 1) := by
  have closed : settleProbe cap ticket (.finished gen true) (.halfOpen gen ticket) =
      .closed (gen + 1) := by
    simp only [settleProbe, advance, if_true, if_pos fresh]
  rw [closed]
  rfl

theorem exhausted_generation_fails_closed (cap ticket : Nat) :
    admitAfterCooldown cap ticket (.open cap) = .exhausted := by
  simp only [admitAfterCooldown, advance, if_neg (Nat.lt_irrefl cap)]

theorem exhausted_ticket_is_not_reused (cap : Nat) :
    issueTicket cap cap = none := by
  unfold issueTicket
  rw [if_neg (Nat.lt_irrefl cap)]

inductive Decision where
  | retryable
  | terminal
  | rejected

inductive Retry where
  | timeout
  | stop
  | retry

def afterFailure (decision : Decision) (now deadline completed limit delay : Nat) : Retry :=
  if deadline ≤ now then .timeout else
    match decision with
    | .retryable => if completed < limit ∧ delay < deadline - now then .retry else .stop
    | .terminal | .rejected => .stop

theorem failure_at_deadline_times_out (decision : Decision) (deadline n limit delay : Nat) :
    afterFailure decision deadline deadline n limit delay = .timeout := by
  unfold afterFailure
  rw [if_pos (Nat.le_refl deadline)]

theorem attempt_limit_stops_retry (now deadline limit delay : Nat)
    (before : ¬ deadline ≤ now) :
    afterFailure .retryable now deadline limit limit delay = .stop := by
  unfold afterFailure
  rw [if_neg before]
  exact if_neg (fun allowed => Nat.lt_irrefl limit allowed.left)

theorem backoff_at_deadline_stops_retry (now deadline n limit : Nat)
    (before : ¬ deadline ≤ now) :
    afterFailure .retryable now deadline n limit (deadline - now) = .stop := by
  unfold afterFailure
  rw [if_neg before]
  exact if_neg (fun allowed => Nat.lt_irrefl (deadline - now) allowed.right)

theorem terminal_and_rejected_do_not_retry (now deadline n limit delay : Nat)
    (before : ¬ deadline ≤ now) :
    afterFailure .terminal now deadline n limit delay = .stop ∧
    afterFailure .rejected now deadline n limit delay = .stop := by
  unfold afterFailure
  rw [if_neg before]
  exact ⟨rfl, rfl⟩

end Workflow
