# [ERR-FIBER-SERVER-DEADLINE]: how blocking calls meet the service bound

Proposed revision for review (OspreyCodex1, OspreyClaude2, NeonFx). Not approved, and nothing is implemented yet.

## The gap

`ServerDeadline.lean` takes `FiberDeadlineService.ServiceRun` as given: each unfinished worker completes one model step within `quantum`. A step "includes scheduling, blocking, and step execution". The rule does not yet say which `quantum` holds for the calls a real handler makes. The measurement in the plan shows the gap. A 20 ms budget around `extern fn usleep(500000)` answered after 504 ms, because the deadline is checked only between Osprey steps.

## What bounds each blocking call today

| Call | Bound on one step | Source |
|---|---|---|
| HTTP client request (`httpGet` and the others) | `10 × timeout`, or 10 min when the timeout is 0; every wait after `connect` is a `poll` bounded by that deadline | `src/toolchain/compiler/runtime/http_client_transport.c` lines 1-6 and 28-33, `http_client_internal.h` lines 16-17 |
| Name resolution before `connect` (`getaddrinfo`) | none: it is the OS resolver's own timeout | `http_client_transport.c` ("From the connect on") |
| Server request read | `HTTP_REQUEST_TIMEOUT_MS` = 5000 | `http_server_internal.h` line 9, `http_server_request.c` line 349 |
| `select` / `recv` with a timeout | the given timeout | `fiber_channels.h` lines 249-388 |
| `sleep(ms)` | `ms`, with no early return ([CONCURRENCY-SLEEP]) | `fiber_waits.h` |
| Any `extern fn` (SQLite, `usleep`) | none: one uninterruptible C call | `ffi_runtime.c` |

## Proposed wording change

Replace "a request that outlives its budget answers 503 through the sealed deadline abort" with:

> A request that outlives its budget answers 503 once its worker finishes through the deadline exit and the server hands off the response. That takes at most `(C + 2 + m + 2K) × Q` after the budget expires, plus the response handoff `R`. The step count covers the poll budget, the cancel and the cleanup; `Q` is the longest single step, including its blocking call; `R` needs its own proof. Built-in calls bound `Q` as in the table above. An `extern` call and DNS resolution have no finite wall-clock contract that Osprey knows, so a handler that makes one has no wall-clock 503 bound. It still answers 503 after the call returns, and memory safety still holds.

`deadline + Q` alone is false (OspreyCodex1's counterexample `target/ci-prep-followup/server-deadline/ServiceBoundCounterexample.lean`: deadline 20, `Q` = 1, worker done at 22). Memory safety does not depend on `Q`: `released_worker_frozen` and `serve_keeps_safe` hold for any `quantum`.

## Evidence still owed before the vote

1. ~~A Lean corollary~~ Done: `service_widen` (a run served within `q` per step is served within any `Q ≥ q`) and `expired_request_within_blocking_bound` (conditional worker lemmas: the worker is done within the step budget × `Q` after expiry; they say nothing about the 503 handoff) are in `ServerDeadline.lean`. Osprey's GC, ARC and Wasm proof kernels check all 13 theorems in that file with no axioms. `GpuTryProofs` timed out in the full replay; that file is another agent's uncommitted work.
2. Runtime tests on GC, ARC and Wasm:
   - a `div` handler that only sleeps or polls has its worker done within `(C + 2 + m + 2K) × Q` after the budget and answers 503 within that plus the measured handoff;
   - an extern `usleep(500 ms)` handler answers 503 after the call returns (about 500 ms), never earlier, and runs its cleanup once;
   - a total handler never answers 503.
3. A proof of the handoff bound `R` (`ServerStep.release` has no time bound today).
4. Resolver: treated as opaque C (no wall-clock contract), the same as `extern`.
