import FiberDeadline

namespace FiberDeadlineService

open FiberDeadline

/-- An unfinished fiber completes one model step within each service
    interval. The bound includes scheduling, blocking, and step execution. -/
inductive ServiceRun (K C d quantum : Nat) : World → Nat → World → Prop
  | stop {w : World} : ServiceRun K C d quantum w 0 w
  | done {w : World} {n : Nat} {exit : Exit} :
      w.phase = .done exit → ServiceRun K C d quantum w n w
  | step {w ready next last : World} {n : Nat} :
      Tick w ready → ready.clock ≤ w.clock + quantum →
      FiberStep K C d ready next → ServiceRun K C d quantum next n last →
      ServiceRun K C d quantum w (n + 1) last

variable {K C d quantum : Nat}

theorem service_elapsed {w last : World} {n : Nat}
    (run : ServiceRun K C d quantum w n last) : last.clock ≤ w.clock + n * quantum := by
  induction run with
  | stop =>
    rw [Nat.zero_mul, Nat.add_zero]
    exact Nat.le_refl _
  | done => exact Nat.le_add_right _ _
  | @step w ready next last n tick within step _ ih =>
    have sameClock : next.clock = ready.clock := by cases step <;> rfl
    rw [Nat.succ_mul, Nat.add_left_comm _ (n * quantum), Nat.add_comm (n * quantum)]
    exact Nat.le_trans ih (Nat.add_le_add_right (sameClock ▸ within) _)

theorem service_finishes {w last : World} {n : Nat}
    (run : ServiceRun K C d quantum w n last) (expired : d ≤ w.clock)
    (path : DeadlinePath w.phase) (enough : fuel C w ≤ n) :
    last.phase = .done .deadlineExceeded := by
  induction run with
  | stop =>
    obtain ⟨exit, finished⟩ := no_fuel_is_done (Nat.le_zero.mp enough)
    rw [finished] at path
    exact path ▸ finished
  | done finished =>
    rw [finished] at path
    exact path ▸ finished
  | @step w ready next last n tick within step _ ih =>
    cases tick with
    | tick later =>
      have readyExpired := Nat.le_trans expired later
      have nextExpired : d ≤ next.clock := by cases step <;> exact readyExpired
      have spent := fiber_step_burns_fuel step (.inl readyExpired)
      exact ih nextExpired (expired_step_preserves_deadline_path step readyExpired path)
        (Nat.le_of_succ_le_succ (Nat.le_trans spent enough))

/-- Conditional wall-clock bound from the instant of expiry. -/
theorem expired_finishes_within_service_bound {left copies n : Nat} {last : World}
    (run : ServiceRun K C d quantum ⟨d, .running true left, copies⟩ n last)
    (enough : (C + 2) + copies + left + left ≤ n) :
    last.phase = .done .deadlineExceeded ∧ last.clock ≤ d + n * quantum :=
  ⟨service_finishes run (Nat.le_refl _) rfl enough, service_elapsed run⟩

/-- [ERR-DEADLINE] A pending single-resume continuation adds at most one
    release step to the service bound. `quantum` still bounds each step. -/
theorem single_resume_deadline_service_bound {left copies : Nat} {last : World}
    (single : copies ≤ 1)
    (run : ServiceRun K C d quantum ⟨d, .running true left, copies⟩
      ((C + 2) + 1 + left + left) last) :
    last.phase = .done .deadlineExceeded ∧
      last.clock ≤ d + ((C + 2) + 1 + left + left) * quantum :=
  expired_finishes_within_service_bound run
    (Nat.add_le_add_right (Nat.add_le_add_right (Nat.add_le_add_left single (C + 2)) left) left)

/-- Without a service assumption the clock can pass any proposed bound
    while an expired worker has taken zero steps. -/
theorem expired_can_starve (delay left copies : Nat) :
    Run K C d ⟨d, .running true left, copies⟩ 0
      ⟨d + delay + 1, .running true left, copies⟩ :=
  .tick (.tick (Nat.le_trans (Nat.le_add_right d delay) (Nat.le_succ _))) .stop

end FiberDeadlineService
