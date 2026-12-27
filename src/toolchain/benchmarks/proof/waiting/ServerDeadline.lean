/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Would generate: src/toolchain/compiler/runtime/http_server_response.c#write_time_left
   Why not yet: the C write path is handwritten; the generator does not emit it yet. Nothing in this folder is linked to shipped code, so nothing here counts.
   Restored from git 630e1f6b^:src/toolchain/benchmarks/proof/error-model/ServerDeadline.lean in the same form. -/
import FiberDeadlineService

/-! [ERR-FIBER-SERVER-DEADLINE] Each `httpListen` request runs its callback as a
   timed worker, exactly as `spawn(deadline: ms)`, and the server answers the
   request only after that worker is done.

   The worker is `FiberDeadline`'s fiber with the request's own deadline `d`;
   nothing here changes its steps. The request adds a connection that is `live`
   until the server releases it with a response, and the server may release it
   only once the worker is `done`. The worker keeps running on its own schedule
   (`ServerStep.worker` has no condition on the connection), so the lifetime
   invariant is a theorem, not a side condition:

   * `released_worker_frozen`: once the connection is released, the worker can
     take no step, so an expired worker never touches a freed connection or its
     buffers (`serve_keeps_safe` holds it along every run);
   * `expired_request_answers_unavailable`: a `div` handler past its deadline is
     done within `fuel` of its own steps, cancelled, and its response is 503;
   * `total_handler_never_unavailable`: a handler with no `div` in its row never
     reaches the deadline exit, so a total handler needs no budget and never
     answers 503 (`algebraic_needs_no_deadline` bounds it);
   * `awaited_timed_worker_bounded`: `await(spawn(deadline: e) body)` waits a
     bounded time, so a direct await of a timed spawn carries no `div`: once
     the deadline has passed, the worker is done by the deadline exit within
     `(C + 2 + copies + 2K) * quantum` under the scheduler's service bound
     (`FiberDeadlineService`); before it, the wait is the time left to `e`;
   * `response_follows_exit`: the response names the worker's exit, the
     handler's own answer on return and 503 on the deadline abort.

   Sources: Go `net/http` (`Server.WriteTimeout`, request `Context`
   cancellation) and Erlang/OTP `gen_server:call/3` timeouts. -/
namespace ServerDeadline

open FiberDeadline FiberDeadlineService

/-- What the server sends: the callback's own response, or 503. -/
inductive Response where
  | handler
  | unavailable

/-- The response for each way the worker can finish. -/
def answer : Exit → Response
  | .returned => .handler
  | .deadlineExceeded => .unavailable

/-- The request's connection: live while the worker may use it, then released. -/
inductive Conn where
  | live
  | released (response : Response)

structure Request where
  worker : World
  conn : Conn

/-- One step of one request: its worker, the rest of the world, or the release. -/
inductive ServerStep (K C d : Nat) : Request → Request → Prop
  | worker {w w' : World} {c : Conn} : FiberStep K C d w w' → ServerStep K C d ⟨w, c⟩ ⟨w', c⟩
  | tick {w w' : World} {c : Conn} : Tick w w' → ServerStep K C d ⟨w, c⟩ ⟨w', c⟩
  | release {w : World} {exit : Exit} :
      w.phase = .done exit → ServerStep K C d ⟨w, .live⟩ ⟨w, .released (answer exit)⟩

inductive Serve (K C d : Nat) : Request → Request → Prop
  | stop {r : Request} : Serve K C d r r
  | step {r mid r' : Request} : ServerStep K C d r mid → Serve K C d mid r' → Serve K C d r r'

/-- A released connection belongs to a finished worker, and says how it finished. -/
def Safe (r : Request) : Prop :=
  match r.conn with
  | .live => True
  | .released response => ∃ exit, r.worker.phase = .done exit ∧ response = answer exit

variable {K C d : Nat}

theorem released_worker_frozen {r : Request} {response : Response} {w' : World}
    (safe : Safe r) (gone : r.conn = .released response) : ¬ FiberStep K C d r.worker w' := by
  cases r with
  | mk w c =>
    cases gone
    match safe with
    | ⟨exit, finished, _⟩ =>
      cases w with
      | mk t p m =>
        cases finished
        exact done_is_final

theorem server_step_keeps_safe {r r' : Request} (step : ServerStep K C d r r')
    (safe : Safe r) : Safe r' := by
  cases step with
  | @worker w w' c fiber =>
    cases c with
    | live => trivial
    | released response => exact absurd fiber (released_worker_frozen (r := ⟨w, .released response⟩) safe rfl)
  | @tick w w' c later =>
    cases c with
    | live => trivial
    | released response =>
      match safe with
      | ⟨exit, finished, named⟩ =>
        cases later with
        | tick _ => exact ⟨exit, finished, named⟩
  | @release w exit finished => exact ⟨exit, finished, rfl⟩

theorem serve_keeps_safe {r r' : Request} (run : Serve K C d r r') (safe : Safe r) : Safe r' := by
  induction run with
  | stop => exact safe
  | step step _ ih => exact ih (server_step_keeps_safe step safe)

/-- A fresh request is safe, so every state the server reaches is. -/
theorem fresh_request_safe (w : World) : Safe ⟨w, .live⟩ := trivial

theorem response_follows_exit {r r' : Request} {response : Response}
    (run : Serve K C d r r') (safe : Safe r) (sent : r'.conn = .released response) :
    ∃ exit, r'.worker.phase = .done exit ∧ response = answer exit := by
  have kept := serve_keeps_safe run safe
  cases r' with
  | mk w c =>
    cases sent
    exact kept

/-- A `div` handler past its deadline is done within `fuel` of its own steps,
    by the deadline exit, so the server answers 503. -/
theorem expired_request_answers_unavailable {w w' : World} {n left : Nat}
    (run : Run K C d w n w') (expired : d ≤ w.clock) (start : w.phase = .running true left)
    (enough : fuel C w ≤ n) : w'.phase = .done .deadlineExceeded ∧ answer .deadlineExceeded = .unavailable := by
  have path := expired_run_preserves_deadline_path run expired (start.symm ▸ rfl)
  match terminal_within_bound run (.inl expired) enough with
  | ⟨exit, finished⟩ =>
    rw [finished] at path
    cases path
    exact ⟨finished, rfl⟩

/-- Code with no `div` keeps the return path: it never takes the deadline exit. -/
def ReturnPath : Phase → Prop
  | .running timed _ => timed = false
  | .cleaning exit _ | .done exit => exit = .returned

theorem return_step_keeps_path {w w' : World} (step : FiberStep K C d w w')
    (path : ReturnPath w.phase) : ReturnPath w'.phase := by
  cases step with
  | work | clone _ | resume _ | clean | drop | finish => exact path
  | pollPass _ => exact nomatch path
  | cancel _ _ => exact nomatch path
  | ret _ _ => rfl

theorem return_run_keeps_path {w w' : World} {n : Nat} (run : Run K C d w n w')
    (path : ReturnPath w.phase) : ReturnPath w'.phase := by
  induction run with
  | stop => exact path
  | tick step _ ih =>
    cases step with
    | tick _ => exact ih path
  | fiber step _ ih => exact ih (return_step_keeps_path step path)

/-- A total handler is done within `fuel` of its own steps with no deadline,
    and its response is its own: never 503. -/
theorem total_handler_never_unavailable {w w' : World} {n left : Nat}
    (run : Run K C d w n w') (start : w.phase = .running false left) (enough : fuel C w ≤ n) :
    w'.phase = .done .returned ∧ answer .returned = .handler := by
  have path := return_run_keeps_path run (start.symm ▸ rfl)
  have alg : Algebraic w.phase := start.symm ▸ trivial
  match algebraic_needs_no_deadline run alg enough with
  | ⟨exit, finished⟩ =>
    rw [finished] at path
    cases path
    exact ⟨finished, rfl⟩

/-- An awaited timed worker that has reached its deadline is done by the
    deadline exit within one poll budget and its cleanup, each step served
    within `quantum`: the waiter's remaining wait is bounded. -/
theorem awaited_timed_worker_bounded {quantum t left m : Nat} {last : World}
    (inBudget : left ≤ K) (expired : d ≤ t)
    (run : ServiceRun K C d quantum ⟨t, .running true left, m⟩ ((C + 2) + m + K + K) last) :
    last.phase = .done .deadlineExceeded ∧ last.clock ≤ t + ((C + 2) + m + K + K) * quantum :=
  ⟨service_finishes run expired rfl (fuel_at_most inBudget), service_elapsed run⟩

/-- A run served within `q` per step is served within any larger `Q`: the
    service bound may take `Q` as the longest single blocking call (an
    `extern` is one step), and every faster call still meets it. -/
theorem service_widen {q Q n : Nat} {w last : World} (wider : q ≤ Q)
    (run : ServiceRun K C d q w n last) : ServiceRun K C d Q w n last := by
  induction run with
  | stop => exact .stop
  | done finished => exact .done finished
  | step tick within step _ ih =>
    exact .step tick (Nat.le_trans within (Nat.add_le_add_left wider _)) step ih

/-- The 503 wall-clock bound with blocking calls: if each step, including its
    longest blocking call, is served within `q ≤ Q`, an expired request's
    worker is done by the deadline exit within the step budget times `Q`. -/
theorem expired_request_within_blocking_bound {q Q t left m : Nat} {last : World}
    (wider : q ≤ Q) (inBudget : left ≤ K) (expired : d ≤ t)
    (run : ServiceRun K C d q ⟨t, .running true left, m⟩ ((C + 2) + m + K + K) last) :
    last.phase = .done .deadlineExceeded ∧ last.clock ≤ t + ((C + 2) + m + K + K) * Q :=
  awaited_timed_worker_bounded inBudget expired (service_widen wider run)

/-- The two responses differ: a 503 is never mistaken for the handler's answer. -/
theorem unavailable_is_not_handler : answer .deadlineExceeded ≠ answer .returned :=
  fun same => nomatch same

/-- Outcome of attempting the bounded response write before closing/releasing the
    connection: the shared write budget bounds attempt + close, not client receipt. -/
inductive HandoffOutcome where
  | sent
  | writeFailed

/-- Bounded response handoff: once the worker is done, the server attempts the
    response write under one shared deadline (covering both head and body) and
    releases/closes the connection within `handoff` ticks (scheduler slack plus
    one shared write timeout), whether the write succeeds or fails/times out. -/
inductive HandoffRun (K C d handoff : Nat) : HandoffOutcome → Request → Request → Prop
  | finish {w ready : World} {exit : Exit} (outcome : HandoffOutcome) :
      w.phase = .done exit → Tick w ready → ready.clock ≤ w.clock + handoff →
      HandoffRun K C d handoff outcome ⟨w, .live⟩ ⟨ready, .released (answer exit)⟩

/-- Every bounded handoff (whether sent or write-failed and closed) is an
    ordinary `Serve` sequence, so `serve_keeps_safe` holds without extra axioms. -/
theorem handoff_run_is_serve {handoff : Nat} {outcome : HandoffOutcome} {req sent : Request}
    (h : HandoffRun K C d handoff outcome req sent) : Serve K C d req sent := by
  cases h with
  | @finish w ready exit _ finished tick _ =>
    cases tick with
    | tick le =>
      exact .step (.tick (.tick le)) (.step (.release finished) .stop)

/-- A handoff attempt + close completed within `r` meets any larger bound `R ≥ r`. -/
theorem handoff_widen {r R : Nat} {outcome : HandoffOutcome} {req sent : Request} (wider : r ≤ R)
    (h : HandoffRun K C d r outcome req sent) : HandoffRun K C d R outcome req sent := by
  cases h with
  | finish outcome finished tick within =>
    exact .finish outcome finished tick (Nat.le_trans within (Nat.add_le_add_left wider _))

/-- Counterexample: `deadline + Q` alone is false; with expiry at 20 and `Q = 1`,
    cancel and finish take 2 steps and complete at 22. -/
theorem one_quantum_is_insufficient :
    ServiceRun 0 0 20 1 ⟨20, .running true 0, 0⟩ 2 ⟨22, .done .deadlineExceeded, 0⟩ ∧
      ¬ (22 ≤ 20 + 1) := by
  refine ⟨?_, by decide⟩
  exact .step (.tick (show 20 ≤ 21 by decide)) (show 21 ≤ 20 + 1 by decide)
    (.cancel (show 20 ≤ 21 by decide) (Nat.le_refl 0))
    (.step (.tick (show 21 ≤ 22 by decide)) (show 22 ≤ 21 + 1 by decide)
      .finish .stop)

/-- Counterexample: without `HandoffRun`'s pre-declared bound `R`, an unbounded
    `Serve` can delay releasing 503 by any `delay` after worker completion. -/
theorem sending_after_completion_can_be_delayed (delay : Nat) :
    Serve 0 0 20 ⟨⟨22, .done .deadlineExceeded, 0⟩, .live⟩
      ⟨⟨22 + delay, .done .deadlineExceeded, 0⟩, .released .unavailable⟩ :=
  .step (.tick (.tick (Nat.le_add_right 22 delay))) (.step (.release rfl) .stop)

/-- Full 503 worker + handoff-attempt bound: if each unfinished worker step is
    served within `q ≤ Q` and the shared-deadline write attempt + close finishes
    within `r ≤ R` (either `.sent` or `.writeFailed`), an expired request finishes
    by the deadline exit, safely releases its connection for 503 (`unavailable`),
    and completes within `t + ((C + 2) + m + 2K) * Q + R`. -/
theorem expired_request_answers_within_bounded_handoff {q Q r R t left m : Nat}
    {outcome : HandoffOutcome} {last : World} {sent : Request}
    (widerQ : q ≤ Q) (widerR : r ≤ R) (inBudget : left ≤ K) (expired : d ≤ t)
    (run : ServiceRun K C d q ⟨t, .running true left, m⟩ ((C + 2) + m + K + K) last)
    (handoff : HandoffRun K C d r outcome ⟨last, .live⟩ sent) :
    sent.worker.phase = .done .deadlineExceeded ∧
      sent.conn = .released .unavailable ∧
      Safe sent ∧
      sent.worker.clock ≤ t + ((C + 2) + m + K + K) * Q + R := by
  obtain ⟨finished, elapsed⟩ :=
    expired_request_within_blocking_bound widerQ inBudget expired run
  have hWide := handoff_widen widerR handoff
  have safe : Safe sent := serve_keeps_safe (handoff_run_is_serve hWide) trivial
  cases hWide with
  | @finish w ready exit _ hDone tick within =>
    rw [finished] at hDone
    cases hDone
    cases tick with
    | tick _ =>
      exact ⟨finished, rfl, safe, Nat.le_trans within (Nat.add_le_add_right elapsed R)⟩

/-- The server transport uses the same start time for every header and body poll.
    A missing or regressing clock grants no time, and expiry saturates at zero. -/
def responseWriteRemaining (start now budget : Nat) : Nat :=
  if start = 0 then 0 else if now < start then 0 else budget - (now - start)

private theorem response_write_valid {start now budget : Nat}
    (valid : start ≠ 0) (began : start ≤ now) :
    responseWriteRemaining start now budget = budget - (now - start) := by
  rw [responseWriteRemaining, if_neg valid, if_neg (Nat.not_lt_of_ge began)]

private theorem response_budget_decreases {before after : Nat} (elapsed : before ≤ after)
    (budget : Nat) : budget - after ≤ budget - before := by
  induction elapsed with
  | refl => exact Nat.le_refl _
  | step _ ih =>
    rw [Nat.sub_succ]
    exact Nat.le_trans (Nat.pred_le _) ih

theorem response_poll_stays_within_budget (start now budget : Nat) :
    responseWriteRemaining start now budget ≤ budget := by
  unfold responseWriteRemaining
  split
  · exact Nat.zero_le _
  · split
    · exact Nat.zero_le _
    · exact Nat.sub_le _ _

theorem response_retry_never_extends_budget {start before after budget : Nat}
    (valid : start ≠ 0) (began : start ≤ before) (elapsed : before ≤ after) :
    responseWriteRemaining start after budget ≤ responseWriteRemaining start before budget := by
  rw [response_write_valid valid began, response_write_valid valid (Nat.le_trans began elapsed)]
  exact response_budget_decreases (Nat.sub_le_sub_right elapsed start) budget

theorem response_refuses_write_on_or_after_expiry {start now budget : Nat}
    (valid : start ≠ 0) (began : start ≤ now) (expired : budget ≤ now - start) :
    responseWriteRemaining start now budget = 0 := by
  rw [response_write_valid valid began]
  have bounded := response_budget_decreases expired budget
  rw [Nat.sub_self] at bounded
  exact Nat.eq_zero_of_le_zero bounded

/-- A nonblocking write only requests a readiness wait after a would-block
    result. Both the wait and the next attempt read the original clock budget. -/
def responseWaitBudget (wouldBlock : Bool) (start now budget : Nat) : Nat :=
  if wouldBlock then responseWriteRemaining start now budget else 0

theorem response_progress_skips_poll (start now budget : Nat) :
    responseWaitBudget false start now budget = 0 := rfl

theorem response_blocked_wait_expires {start now budget : Nat}
    (valid : start ≠ 0) (began : start ≤ now) (expired : budget ≤ now - start) :
    responseWaitBudget true start now budget = 0 :=
  response_refuses_write_on_or_after_expiry valid began expired

end ServerDeadline
