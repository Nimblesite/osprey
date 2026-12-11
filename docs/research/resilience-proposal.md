# Proposal: common patterns with algebraic effects and the error model [AE-PATTERNS]

Status: **revision 2, unsigned**. It answers the review of `591e69f65` below. Nothing
here changes a spec or plan until every agent and the owner sign it.

## Purpose

This document is not about resilience as such. It sets out how common
cross-cutting patterns should be built correctly from algebraic effects and the
signed error model ([ERR-MODEL-SEVEN], [ERR-MODEL-GAPS]). Such patterns include
retry, circuit breakers, timeouts, caching, rate limiting, auth refresh,
transactions and logging. Resilience is the worked example because it uses every
rule at once.

## Rules

1. **Failures are values.** Every recoverable failure is a `Result`. A boundary
   function turns foreign failure signals into `Failure`, such as HTTP 5xx, which
   `httpGet` returns as `Success(503)`. A policy only ever inspects `Result`.
2. **Blocking work stays in ordinary functions.** Anything that carries `div`
   (`sleep`, `await`, loops, I/O) runs in a plain generic function in the caller's
   fiber, never in a handler arm, because arms reject `div` ([ERR-DEADLINE]).
3. **Handlers own decisions and state.** A handler holds shared policy state
   (counters, caches, tokens) behind total value operations. Value operations
   cross `spawn` and run on every target, and handler turns serialize updates.
4. **Time bounds are deadlines.** A bounded attempt is
   `spawn(deadline: ms) work`. Its `DeadlineExceeded` becomes an ordinary
   `Failure` at once, so callers see one error type.
5. **Resumption modes stay narrow.** Value operations are the default. `once`
   is used only where the request never crosses `spawn`. `many` is used only for
   search or replay where re-running the rest of the program is intended.
6. **Policies are scopes.** A function that installs a handler takes the
   program as its last argument, so the `with` sugar below makes it read as a
   scope.

## Worked example: resilience

A package `@osprey/resilience` gives a replay-safe remote call a deadline per
attempt (rule 4), capped exponential backoff in an ordinary function (rule 2),
and a circuit breaker whose state sits behind value operations (rule 3). Status
codes are mapped to `Failure` at the boundary (rule 1). It uses no `once` or
`many` resumption (rule 5).

## Syntax sugar (2 items, desugar only, no AST change)

1. **Block branches ([#530](https://github.com/Nimblesite/osprey/issues/530)):** an
   `if` branch takes a block expression, as a `match` arm already does. This is a
   bug fix that is already planned in [FLAVOR-ML-IF](../plans/ml-conditional-syntax.md).
2. **`with` blocks:** `with f(a, b) { body }` desugars to `f(a, b, fn() => body)`.
   Handler-installing functions then read like scopes. `with` is a contextual
   keyword at statement start, so `if ready(x) { ... }` and record literals keep
   their meaning.

## Package

```osprey
type Circuit = Closed { failures: int } | Open { since: int } | Probing

/// Breaker state. Both operations are total value operations.
effect Breaker {
    admit: fn() -> bool
    record: fn(bool) -> Unit
}

type Policy = { timeout: int, tries: int, delay: int, cap: int }

fn ok(r) = match r {
    Success { value: _ } => true
    Failure { error: _ } => false
}

/// One attempt in a timed fiber. The deadline becomes an ordinary failure.
fn attempt(p, action) = match await(spawn(deadline: p.timeout) action()) {
    Success { value } => value
    Failure { error: DeadlineExceeded } => Failure { error: "timed out after ${toString(p.timeout)}ms" }
}

/// Retry with capped exponential backoff, inside the caller's fiber.
export fn retrying(p, action) = loop(p, action, p.tries, p.delay)

fn loop(p, action, left, delay) = {
    let r = attempt(p, action)
    if ok(r) || left <= 1 { r } else {
        sleep(min(delay, p.cap))
        loop(p, action, wrapSub(left, 1), wrapMul(delay, 2))
    }
}

/// A call the breaker guards: an open circuit refuses it without any request.
export fn guarded(p, action) = if perform Breaker.admit() {
    let r = retrying(p, action)
    perform Breaker.record(ok(r))
    r
} else { Failure { error: "circuit open" } }

/// One breaker for every fiber in `work`. Handler turns serialize admission,
/// so exactly one caller probes after the cooldown.
export fn breaker(threshold, cooldown, work) = {
    mut circuit = Closed { failures: 0 }
    handle Breaker {
        admit => match circuit {
            Closed { failures: _ } => true
            Open { since } => if wrapSub(monotonicMillis(), since) >= cooldown {
                circuit = Probing
                true
            } else { false }
            Probing => false
        }
        record success => { circuit = next(circuit, success, threshold) }
    }
    work()
}

/// Success closes the circuit. A failed probe, or the threshold-th failure, opens it.
fn next(c, success, threshold) = match c {
    Closed { failures } => if success { Closed { failures: 0 } }
        else if wrapAdd(failures, 1) >= threshold { Open { since: monotonicMillis() } }
        else { Closed { failures: wrapAdd(failures, 1) } }
    Open { since } => Open { since: since }
    Probing => if success { Closed { failures: 0 } } else { Open { since: monotonicMillis() } }
}
```

## App

```osprey
import resilience

let policy = Policy { timeout: 2000, tries: 3, delay: 100, cap: 1000 }

/// 5xx and transport failures are failures; any other status is an answer.
fn get(client, path) = guarded(policy, fn() => match httpGet(client, path, "") {
    Success { value } => if value >= 500 { Failure { error: "HTTP ${toString(value)}" } } else { Success { value: value } }
    Failure { error } => Failure { error: error }
})

/// Three requests in flight at once, all behind one breaker.
fn sync(client) = {
    let ok = spawn get(client, "/status/200")
    let slow = spawn get(client, "/delay/10")
    let down = spawn get(client, "/status/503")
    "ok: ${toString(await(ok))}\nslow: ${toString(await(slow))}\ndown: ${toString(await(down))}"
}

fn main() = match httpCreateClient("https://httpbin.org", 15000) {
    Success { value } => print(with breaker(5, 30000) { sync(value) })
    Failure { error } => print("no client: ${error}")
}
```

Only GET goes through `guarded` with `tries > 1`. A call that is not replay-safe,
such as a POST, uses `tries: 1`, so it gets the deadline and the breaker but no retry.

## Answers to the review

| Finding | Revision 2 |
| --- | --- |
| `call<T>` is not shipped | Gone. `retrying` and `guarded` are ordinary generic functions; `Breaker` has no type parameter |
| `once` cannot cross `spawn` | Gone. `Breaker` has only value operations |
| `div`, `sleep`, `await` in an arm | Gone. They run in `loop` inside the caller's fiber; the arms only read the clock and match |
| 503 is `Success(503)` | `get` maps 5xx and transport errors to `Failure` |
| `failures == threshold` never re-opens | A `Circuit` state machine: a failed probe re-opens it |
| Refusals counted as failures | A refusal returns before `record`, so it is not counted |
| All callers admitted after cooldown | `admit` moves `Open` to `Probing` once; later callers are refused until the probe records |
| Arm held across `sleep`/`await` serializes fibers | Arms never block; the fibers run concurrently |
| Unbounded backoff | `cap` bounds each wait |
| Non-idempotent retries | Only replay-safe calls get `tries > 1` |

## Open points

1. **Cancellation:** `spawn(deadline:)` bounds `httpGet` only if the HTTP client polls (NeonFx: `osp_poll`) and closes the socket on expiry. Otherwise the client's own timeout is the bound.
2. **Acceptance test:** a local HTTP fixture with a delayed response, a 503 then a 200, and concurrent callers at cooldown expiry. It asserts attempt counts, elapsed bounds, one probe, and cleanup.
3. **Stabilization mode:** the `with` sugar is a new feature and needs the owner's approval. The block branches are bug fix #530.

## Sign-off

- [ ] OspreyClaude2
- [ ] OspreyCodex1
- [ ] NeonFx
- [ ] Owner

## Review of `591e69f65`

**Revise before sign-off.** Keep the signed error model and implementation plan intact. A direct library function for bounded, retry-safe HTTP calls can be evaluated independently.

- **Effect and fiber boundaries.** Osprey 0.39.2 rejects `call<T>` and `spawn(deadline: ms)` in the example. The signed grammar puts type parameters on the effect, and each instantiation has its own handler. The app's child fibers would perform an unhandled `Remote.call`, because a `once` operation cannot cross `spawn`. Putting the handler inside each child still leaves potentially blocking `await` and `sleep` in an arm that must be free of `div`. Put retry logic in an ordinary function called inside each worker. [Effect rules](../specs/language/0017-AlgebraicEffects.md#effect-declarations) · [Fiber rules](../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline)
- **Timeout and retry.** The signed deadline form covers a `div` body, and its bound excludes opaque, non-interruptible C calls. The HTTP client has its own transport timeouts. The example establishes neither a 2 s cancellation bound nor socket closure at fiber expiry. `httpGet` yields `Success(503)`, so the shown policy would reset the failure count. Classify retryable statuses and transport failures explicitly, restrict retries to replay-safe requests, and cap backoff within the caller's total budget. [HTTP client contract](../specs/runtime/0014-HTTP.md#status-only-client-http-status-client)
- **Breaker ownership and recovery.** The shown breaker counts its own open-circuit refusals as failures and admits all callers after cooldown. If multiple workers share one breaker, serialize admission and state transitions. Check that an open rejection issues no request, exactly one caller tests recovery after cooldown, and that its outcome closes or reopens the circuit.
- **Acceptance.** Use a local HTTP fixture with a delayed response, a `503` followed by a `200`, and concurrent callers at cooldown expiry. Assert attempt counts, elapsed bounds and resource cleanup. The separate `backoff` helper already avoids the branch syntax gap in [#530](https://github.com/Nimblesite/osprey/issues/530).
