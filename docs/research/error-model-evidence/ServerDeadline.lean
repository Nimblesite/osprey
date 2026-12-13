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

end ServerDeadline
