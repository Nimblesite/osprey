/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Would generate: src/toolchain/compiler/runtime/fiber_api.h#fiber_ms_left
   Why not yet: the C deadline helpers are handwritten; the generator does not emit them yet. Nothing in this folder is linked to shipped code, so nothing here counts.
   Restored from git 630e1f6b^:src/toolchain/benchmarks/proof/tools/FiberDeadlineService.lean in the same form. -/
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

/-! Runtime service quantum `Q` ([ERR-DEADLINE]):
    Maps `fiber_api.h` (`fiber_ms_left`), `fiber_deadline.h` (tick-to-ms ceil),
    `fiber_waits.h` (`fiber_sleep`), `fiber_channels.h` (`channel_wait`,
    `select_wait`), and `memory_parked_wait.h` (`osp_parked_wait_ms`, capped at
    `dayCap = 86400000` ms) to an explicit service quantum `Q = stepExec + schedSlack`
    and parked wakeup overhead `ceilSlop + schedSlack`.
    Opaque C calls that cannot be interrupted stay outside the wall-clock bound. -/

/-- Runtime latency parameters establishing the service quantum `Q`. -/
structure RuntimeQuantum where
  /-- Upper bound on one non-blocking fiber step (≤ `K` instructions before poll, or one cleanup step). -/
  stepExec : Nat
  /-- Upper bound on OS thread wakeup, timer overshoot, and scheduler dispatch per step. -/
  schedSlack : Nat
  /-- Sub-millisecond ceiling rounding in `fiber_deadline.h` (`1` ms on tick/ns clocks). -/
  ceilSlop : Nat
  /-- Single-wait safety cap in `osp_parked_wait_ms` (`86400000` ms). -/
  dayCap : Nat

/-- Service quantum `Q` per fiber step once running or unparked. -/
def RuntimeQuantum.stepQuantum (q : RuntimeQuantum) : Nat := q.stepExec + q.schedSlack

/-- Maximum overshoot when waking from a deadline-clamped parked wait. -/
def RuntimeQuantum.wakeOverhead (q : RuntimeQuantum) : Nat := q.ceilSlop + q.schedSlack

/-- Constructive minimum on `Nat` (zero axioms in the proof kernel). -/
def minNat : Nat → Nat → Nat
  | 0, _ => 0
  | _ + 1, 0 => 0
  | a + 1, b + 1 => minNat a b + 1

theorem minNat_zero_right : ∀ a, minNat a 0 = 0
  | 0 => rfl
  | _ + 1 => rfl

theorem minNat_le_left : ∀ a b, minNat a b ≤ a
  | 0, _ => Nat.le_refl 0
  | _ + 1, 0 => Nat.zero_le _
  | a + 1, b + 1 => Nat.succ_le_succ (minNat_le_left a b)

theorem minNat_le_right : ∀ a b, minNat a b ≤ b
  | 0, _ => Nat.zero_le _
  | _ + 1, 0 => Nat.le_refl 0
  | a + 1, b + 1 => Nat.succ_le_succ (minNat_le_right a b)

/-- Models `fiber_ms_left(now, d)` in `fiber_api.h`: saturated `d - now`. -/
def msLeft (now d : Nat) : Nat := d - now

/-- Models `osp_parked_wait_ms` / `fiber_sleep` clamping `requested` to `min(msLeft now d, cap)`. -/
def clampedWait (now d requested cap : Nat) : Nat :=
  minNat requested (minNat (msLeft now d) cap)

/-- Clock instant after a clamped parked wait completes with rounding and wakeup slack. -/
def clampedWakeClock (now d requested cap ceilSlop schedSlack : Nat) : Nat :=
  now + clampedWait now d requested cap + ceilSlop + schedSlack

/-- Active single-resume service run: clone-free transitions bounded by `quantum`. -/
inductive ActiveServiceRun (K C d quantum : Nat) : World → Nat → World → Prop
  | stop {w : World} : ActiveServiceRun K C d quantum w 0 w
  | done {w : World} {n : Nat} {exit : Exit} :
      w.phase = .done exit → ActiveServiceRun K C d quantum w n w
  | step {w ready next last : World} {n : Nat} :
      Tick w ready → ready.clock ≤ w.clock + quantum →
      ActiveStep K C d ready next →
      ActiveServiceRun K C d quantum next n last →
      ActiveServiceRun K C d quantum w (n + 1) last

theorem active_service_to_service {w last : World} {n : Nat}
    (run : ActiveServiceRun K C d quantum w n last) :
    ServiceRun K C d quantum w n last := by
  induction run with
  | stop => exact .stop
  | done h => exact .done h
  | step tick within step _ ih => exact .step tick within step.toFiberStep ih

theorem active_service_to_run {w last : World} {n : Nat}
    (run : ActiveServiceRun K C d quantum w n last) :
    ∃ m, m ≤ n ∧ ActiveRun K C d w m last := by
  induction run with
  | stop => exact ⟨0, Nat.le_refl _, .stop⟩
  | done _ => exact ⟨0, Nat.zero_le _, .stop⟩
  | step tick _ step _ ih =>
    obtain ⟨m, le, rest⟩ := ih
    exact ⟨m + 1, Nat.succ_le_succ le, .tick tick (.fiber step rest)⟩

theorem active_service_preserves_single_copy {w last : World} {n : Nat}
    (run : ActiveServiceRun K C d quantum w n last) (single : w.copies ≤ 1) :
    last.copies ≤ 1 := by
  obtain ⟨_, _, activeRun⟩ := active_service_to_run run
  exact active_run_preserves_single_copy activeRun single

theorem sub_eq_zero_of_le_pure : ∀ {a b : Nat}, a ≤ b → a - b = 0
  | 0, _, _ => Nat.zero_sub _
  | _ + 1, 0, h => nomatch h
  | _ + 1, _ + 1, h => by
    rw [Nat.succ_sub_succ]
    exact sub_eq_zero_of_le_pure (Nat.le_of_succ_le_succ h)

theorem add_sub_of_le_pure : ∀ {a b : Nat}, a ≤ b → a + (b - a) = b
  | 0, _, _ => by rw [Nat.zero_add, Nat.sub_zero]
  | _ + 1, 0, h => nomatch h
  | _ + 1, _ + 1, h => by
    rw [Nat.succ_sub_succ, Nat.succ_add]
    exact congrArg Nat.succ (add_sub_of_le_pure (Nat.le_of_succ_le_succ h))

/-- Once expired (`d ≤ now`), `msLeft` is `0` so no blocking primitive sleeps. -/
theorem expired_wait_is_zero (now d requested cap : Nat) (expired : d ≤ now) :
    clampedWait now d requested cap = 0 := by
  unfold clampedWait msLeft
  rw [sub_eq_zero_of_le_pure expired]
  exact minNat_zero_right requested

/-- Any clamped parked wait is bounded by the remaining time `d - now`. -/
theorem clamped_wait_within_remaining (now d requested cap : Nat) :
    clampedWait now d requested cap ≤ d - now :=
  Nat.le_trans (minNat_le_right _ _) (minNat_le_left _ _)

/-- A parked wait started at `now ≤ d` wakes at or before `d + wakeOverhead`,
    regardless of how large `requested` is (e.g. long `sleep` or unbounded `recv`). -/
theorem clamped_wake_bounded_by_deadline (q : RuntimeQuantum) (now d requested : Nat)
    (before : now ≤ d) :
    clampedWakeClock now d requested q.dayCap q.ceilSlop q.schedSlack ≤ d + q.wakeOverhead := by
  unfold clampedWakeClock RuntimeQuantum.wakeOverhead
  have hWait : now + clampedWait now d requested q.dayCap ≤ d := by
    have h1 := Nat.add_le_add_left (clamped_wait_within_remaining now d requested q.dayCap) now
    rw [add_sub_of_le_pure before] at h1
    exact h1
  rw [Nat.add_assoc (now + clampedWait now d requested q.dayCap)]
  exact Nat.add_le_add_right hWait (q.ceilSlop + q.schedSlack)

/-- Contrast: an unclamped wait of duration `requested` can wake arbitrarily far past `d`. -/
theorem unclamped_wait_exceeds_bound (now d overhead extra : Nat) (before : now ≤ d) :
    d + overhead < now + ((d - now) + overhead + extra + 1) := by
  have hEq : now + ((d - now) + overhead + extra + 1) = d + overhead + extra + 1 := by
    rw [← Nat.add_assoc, ← Nat.add_assoc, ← Nat.add_assoc, add_sub_of_le_pure before]
  rw [hEq]
  exact Nat.lt_of_le_of_lt (Nat.le_add_right (d + overhead) extra) (Nat.lt_succ_self _)

/-- End-to-end runtime wall-clock bound for an active single-resume timed fiber
    waking from a clamped wait (or already running at `tWake = d`): expires with
    `.done .deadlineExceeded`, keeps `copies ≤ 1`, and finishes within
    `d + q.wakeOverhead + ((C + 2) + 1 + K + K) * q.stepQuantum`. -/
theorem runtime_single_resume_service_bound (q : RuntimeQuantum)
    {tWake left copies : Nat} {last : World}
    (expired : d ≤ tWake) (woke : tWake ≤ d + q.wakeOverhead)
    (inBudget : left ≤ K) (single : copies ≤ 1)
    (run : ActiveServiceRun K C d q.stepQuantum ⟨tWake, .running true left, copies⟩
      ((C + 2) + 1 + K + K) last) :
    last.phase = .done .deadlineExceeded ∧
      last.copies ≤ 1 ∧
      last.clock ≤ d + q.wakeOverhead + ((C + 2) + 1 + K + K) * q.stepQuantum := by
  have baseRun := active_service_to_service run
  have enough : fuel C ⟨tWake, .running true left, copies⟩ ≤ (C + 2) + 1 + K + K :=
    Nat.le_trans (fuel_at_most inBudget)
      (Nat.add_le_add_right (Nat.add_le_add_right (Nat.add_le_add_left single (C + 2)) K) K)
  refine ⟨service_finishes baseRun expired rfl enough,
    active_service_preserves_single_copy run single, ?_⟩
  exact Nat.le_trans (service_elapsed baseRun)
    (Nat.add_le_add_right woke (((C + 2) + 1 + K + K) * q.stepQuantum))

/-- Once finished, a service run stays in the same `.done` exit. -/
theorem service_done_stays {w last : World} {n : Nat} {exit : Exit}
    (run : ServiceRun K C d quantum w n last) (done : w.phase = .done exit) :
    last.phase = .done exit := by
  induction run with
  | stop => exact done
  | done _ => exact done
  | step tick _ step _ _ =>
    cases tick
    cases step <;> exact nomatch done

/-- A single-resume timed fiber that commits `.ret` before `d` completes cleanup
    with `.done .returned` within `(C + 2) * q.stepQuantum`, even if `clock`
    crosses `d` while finalizers run. -/
theorem committed_return_service_bound (q : RuntimeQuantum)
    {tCommit c copies : Nat} {last : World}
    (bound : c ≤ C) (single : copies ≤ 1)
    (run : ActiveServiceRun K C d q.stepQuantum ⟨tCommit, .cleaning .returned c, copies⟩
      (C + 2) last) :
    last.phase = .done .returned ∧ last.clock ≤ tCommit + (C + 2) * q.stepQuantum := by
  have baseRun := active_service_to_service run
  have elapsed := service_elapsed baseRun
  have fin : ∀ {w u : World} {n : Nat},
      ServiceRun K C d q.stepQuantum w n u →
      ∀ c0, w.phase = .cleaning .returned c0 → fuel C w ≤ n → u.phase = .done .returned := by
    intro w u n r
    induction r with
    | stop =>
      intro c0 hp hf
      obtain ⟨_, done⟩ := no_fuel_is_done (Nat.le_zero.mp hf)
      rw [hp] at done
      exact nomatch done
    | done h =>
      intro c0 hp _
      rw [hp] at h
      exact nomatch h
    | @step w ready next u n tick _ step rest ih =>
      intro c0 hp hf
      cases tick
      cases step with
      | clean =>
        cases hp
        have hfuel : fuel C _ ≤ n :=
          Nat.le_of_succ_le_succ (Nat.le_trans (fiber_step_burns_fuel (K := K) (C := C) (d := d) .clean (.inr trivial)) hf)
        exact ih _ rfl hfuel
      | drop =>
        cases hp
        have hfuel : fuel C _ ≤ n :=
          Nat.le_of_succ_le_succ (Nat.le_trans (fiber_step_burns_fuel (K := K) (C := C) (d := d) .drop (.inr trivial)) hf)
        exact ih _ rfl hfuel
      | finish =>
        cases hp
        exact service_done_stays rest rfl
      | work | clone _ | resume _ | pollPass _ | cancel _ _ | ret _ _ => exact nomatch hp
  have enough : fuel C ⟨tCommit, .cleaning .returned c, copies⟩ ≤ C + 2 :=
    show (c + 1) + copies ≤ (C + 1) + 1 from Nat.add_le_add (Nat.succ_le_succ bound) single
  exact ⟨fin baseRun c rfl enough, elapsed⟩

end FiberDeadlineService
