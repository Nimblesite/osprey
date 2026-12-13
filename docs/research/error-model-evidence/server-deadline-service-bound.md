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
| Server response write (handoff `R`) | `HTTP_WRITE_TIMEOUT_MS` = 5000 (socket write `poll(POLLOUT)` deadline in `http_send_all`) + `schedSlack` | `http_server_internal.h`, `http_server_response.c` |
| `select` / `recv` with a timeout | the given timeout | `fiber_channels.h` lines 249-388 |
| `sleep(ms)` | `ms`, with no early return ([CONCURRENCY-SLEEP]) | `fiber_waits.h` |
| Any `extern fn` (SQLite, `usleep`) | none: one uninterruptible C call | `ffi_runtime.c` |

## Proposed wording change

Replace "a request that outlives its budget answers 503 through the sealed deadline abort" with:

> A request that outlives its budget answers 503 once its worker finishes through the deadline exit and the server hands off the response. That takes at most `(C + 2 + m + 2K) × Q + R` after the budget expires. The step count covers the poll budget, the cancel and the cleanup; `Q` is the longest single step, including its blocking call; `R = schedSlack + HTTP_WRITE_TIMEOUT_MS` (5000 ms socket write timeout) is the pre-declared response handoff bound. Built-in calls bound `Q` as in the table above. An `extern` call and DNS resolution have no finite wall-clock contract that Osprey knows, so a handler that makes one has no wall-clock 503 bound. It still answers 503 after the call returns, and memory safety still holds.

`deadline + Q` alone is false (`ServerDeadline.one_quantum_is_insufficient`: deadline 20, `Q` = 1, worker done at 22), and an unbounded handoff can delay 503 arbitrarily (`ServerDeadline.sending_after_completion_can_be_delayed`). Memory safety does not depend on `Q` or `R`: `released_worker_frozen` and `serve_keeps_safe` hold for any `quantum` and any handoff.

## Evidence status for 3/3 vote

1. **Lean proofs (complete, 18 theorems × GC/ARC/Wasm kernels, `axioms: none`):** `ServerDeadline.lean` proves `service_widen`, `expired_request_within_blocking_bound`, `handoff_run_is_serve`, `handoff_widen`, both counterexamples (`one_quantum_is_insufficient`, `sending_after_completion_can_be_delayed`), and the combined theorem `expired_request_answers_within_bounded_handoff` (worker exit + 503 response + `Safe` + `clock ≤ t + ((C + 2) + m + 2K) * Q + R`). Mutants dropping the `done` guard on `release` or the `handoff` bound break `server_step_keeps_safe` and `expired_request_answers_within_bounded_handoff`.
2. **Pre-declared runtime handoff bound `R`:** `http_send_all` enforces `HTTP_WRITE_TIMEOUT_MS` (5000 ms) via `poll(POLLOUT)` against a monotonic deadline (matching `http_server_request.c`'s `HTTP_REQUEST_TIMEOUT_MS` = 5000 ms), so `R` is fixed independently before any test run.
3. **Runtime tests (land with implementation once 3/3 approves):**
   - a `div` handler that sleeps or loops answers 503 within `(C + 2 + m + 2K) × Q + R` on GC and ARC (0 live);
   - an extern `usleep(500 ms)` handler answers 503 after the call returns (about 500 ms), never earlier, and runs its cleanup once;
   - a total handler needs no `deadline:` argument and never answers 503;
   - `httpListen(server, divHandler)` without `deadline:` is rejected across Default, ML, Python and TypeScript.
4. **Resolver:** treated as opaque C (no wall-clock contract), the same as `extern`.
