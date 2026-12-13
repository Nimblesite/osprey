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
| Server response write (handoff `R`) | Today: none (`http_send_all` has no `poll`/deadline and `http_send_response` sends head and body separately). Required by this rule: set the client socket nonblocking (`O_NONBLOCK` / `MSG_DONTWAIT`, `FIONBIO` on Windows) before `http_send_response`, keep blocking `SO_LINGER` off, share one monotonic write deadline `HTTP_WRITE_TIMEOUT_MS` = 5000 across head + body (`poll(POLLOUT)` clamped to remaining ms followed by nonblocking `send`, retrying `EAGAIN`/`EWOULDBLOCK`/`EINTR` against the same remaining deadline budget), perform no blocking log I/O on the timeout/close path, and fail + close the socket on fatal error or deadline expiry (bounding attempt + close, not client receipt, under pre-declared budget `R = schedSlack + closeBudget + HTTP_WRITE_TIMEOUT_MS`) | `http_server_internal.h`, `http_server_response.c` |
| `select` / `recv` with a timeout | the given timeout | `fiber_channels.h` lines 249-388 |
| `sleep(ms)` | `ms`, with no early return ([CONCURRENCY-SLEEP]) | `fiber_waits.h` |
| Any `extern fn` (SQLite, `usleep`) | none: one uninterruptible C call | `ffi_runtime.c` |

## Proposed wording change

Replace "a request that outlives its budget answers 503 through the sealed deadline abort" with:

> A request that outlives its budget finishes its worker through the sealed deadline abort and then attempts a 503 response and closes/releases the connection under one shared monotonic write deadline (`HTTP_WRITE_TIMEOUT_MS` = 5000 ms across head and body, using `poll(POLLOUT)` clamped to remaining time + nonblocking `send` retrying `EAGAIN`/`EWOULDBLOCK`/`EINTR` against the same remaining budget, blocking `SO_LINGER` off, and no blocking logging on timeout/close). Under the explicit scheduling and handoff hypotheses (`ServiceRun Q` — every unfinished worker step including blocking call completes within `Q` — and `HandoffRun Q R` — response write attempt + close completes within pre-declared `R = schedSlack + closeBudget + HTTP_WRITE_TIMEOUT_MS`), worker completion plus write attempt and close take at most `(C + 2 + m + 2K) × Q + R` after the budget expires (bounding attempt + close, not client receipt; a stalled peer fails the write and closes the socket). Built-in calls bound `Q` as in the table above. An `extern` call and DNS resolution have no finite wall-clock contract that Osprey knows, so a handler that makes one has no wall-clock bound; it still attempts 503 after the call returns, and memory safety still holds unconditionally (independent of `Q` and `R`).

`deadline + Q` alone is false (`ServerDeadline.one_quantum_is_insufficient`: deadline 20, `Q` = 1, worker done at 22), and an unbounded handoff can delay release arbitrarily (`ServerDeadline.sending_after_completion_can_be_delayed`). Memory safety does not depend on `Q` or `R`: `released_worker_frozen` and `serve_keeps_safe` hold for any `quantum` and any handoff outcome (`sent` or `writeFailed`).

## Evidence status for 3/3 vote

1. **Lean proofs (complete, 18 theorems × GC/ARC/Wasm kernels, `axioms: none`):** `ServerDeadline.lean` proves `service_widen`, `expired_request_within_blocking_bound`, `handoff_run_is_serve`, `handoff_widen`, both counterexamples (`one_quantum_is_insufficient`, `sending_after_completion_can_be_delayed`), and `expired_request_answers_within_bounded_handoff` over `HandoffOutcome` (`.sent` or `.writeFailed`: worker exit + connection release for 503 + `Safe` + `clock ≤ t + ((C + 2) + m + 2K) * Q + R`). Mutants dropping the `done` guard on `release` or the `handoff` bound break `server_step_keeps_safe` and `expired_request_answers_within_bounded_handoff`.
2. **Runtime work required under this rule (not yet implemented):**
   - `http_send_response` puts the client socket into nonblocking mode (or uses `MSG_DONTWAIT` after `poll(POLLOUT)` clamped to remaining ms; `FIONBIO` on Windows), keeps blocking `SO_LINGER` off, passes one shared monotonic deadline (`HTTP_WRITE_TIMEOUT_MS` = 5000 ms) into `http_send_all` for both head and body (retrying `EAGAIN`/`EWOULDBLOCK`/`EINTR` against the same remaining budget), performs no blocking log I/O on timeout/close, and returns `false` + closes the socket on fatal error or deadline expiry (enforcing pre-declared `R = schedSlack + closeBudget + HTTP_WRITE_TIMEOUT_MS`);
   - runtime tests on GC and ARC (0 live): (a) a `div` handler that sleeps/loops completes and attempts 503 within `(C + 2 + m + 2K) × Q + R`, (b) a stalled-client write times out and closes cleanly within `R`, (c) an `extern usleep(500 ms)` handler runs cleanup once and attempts 503 after returning, (d) a total handler needs no `deadline:` and never answers 503;
   - `httpListen(server, divHandler)` without `deadline:` is rejected across Default, ML, Python and TypeScript.
3. **Resolver:** treated as opaque C (no wall-clock contract), the same as `extern`.
