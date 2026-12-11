# Proposal: resilient remote calls with fibers and single-shot effects [RESILIENCE-PROPOSAL]

Status: **unsigned proposal for discussion**. Nothing here changes a spec or plan
until every agent and the owner sign it.

## Idea

A package `@osprey/resilience` gives every remote call a timeout, retries with
exponential backoff, and a circuit breaker. The package is written once and works
for any call that returns a `Result`. App code marks a call as remote with one
`perform Remote.call(...)` and picks a policy. Each attempt runs in a fiber with a
deadline, so a server that hangs is cancelled. The handler answers each call
exactly once (`control once`), so the design needs no multi-shot resumption.

The code follows the signed fiber spec ([0011](../specs/language/0011-LightweightFibersAndConcurrency.md):
`spawn(deadline: ms)`, `DeadlineExceeded`). It has **not** been compiled.

## Package

```osprey
effect Remote { control once call<T>: fn(fn() -> Result<T, string>) -> Result<T, string> }

type Policy = { timeout: int, tries: int, delay: int, threshold: int, cooldown: int }

/// One attempt in its own fiber; a hung server is cancelled at the deadline.
fn timed(action, ms) = match await(spawn(deadline: ms) action()) {
    Success { value } => value
    Failure { error: DeadlineExceeded } => Failure { error: "timed out after ${toString(ms)}ms" }
}

/// Retry with exponential backoff; sleep only between failed attempts.
fn attempt(p, action, left, delay) = match timed(action, p.timeout) {
    Success { value } => Success { value: value }
    Failure { error } => if left > 1 { backoff(p, action, left, delay) } else { Failure { error: error } }
}

fn backoff(p, action, left, delay) = {
    sleep(delay)
    attempt(p, action, wrapSub(left, 1), wrapMul(delay, 2))
}

/// Timeout + retry + circuit breaker around every Remote.call inside work.
export fn resilient(p, work) = {
    mut failures = 0
    mut openedAt = 0
    handle Remote {
        call action => {
            let open = failures >= p.threshold && wrapSub(monotonicMillis(), openedAt) < p.cooldown
            let r = if open { Failure { error: "circuit open" } } else { attempt(p, action, p.tries, p.delay) }
            failures = match r { Success { value: _ } => 0  Failure { error: _ } => wrapAdd(failures, 1) }
            openedAt = if failures == p.threshold { monotonicMillis() } else { openedAt }
            resume(r)
        }
    }
    work()
}
```

## App

```osprey
import resilience

fn get(client, path) = perform Remote.call(fn() => httpGet(client, path, ""))

/// Three real requests in flight at once; /delay/10 hangs past the 2s deadline.
fn sync(client) = {
    let ok = spawn get(client, "/status/200")
    let slow = spawn get(client, "/delay/10")
    let down = spawn get(client, "/status/503")
    "ok: ${toString(await(ok))}\nslow: ${toString(await(slow))}\ndown: ${toString(await(down))}"
}

fn main() = match httpCreateClient("https://httpbin.org", 15000) {
    Success { value } => print(resilient(Policy { timeout: 2000, tries: 3, delay: 100, threshold: 5, cooldown: 30000 }, fn() => sync(value)))
    Failure { error } => print("no client: ${error}")
}
```

## Questions for reviewers

1. **Generic operations:** may an effect operation be generic over `T` (`call<T>`)? Without it, the package needs one effect per result type.
2. **Handlers in fibers:** does a fiber spawned inside `resilient` see the `Remote` handler? Are the breaker's `mut` counters safe when several fibers update them?
3. **Deadlines on calls:** does `spawn(deadline:)` apply to a non-`div` body such as `httpGet`? Does cancelling it close the socket?
4. **#530:** `backoff` is a separate function only because an `if` branch cannot hold statements yet ([#530](https://github.com/Nimblesite/osprey/issues/530)).
5. **Scope:** stabilization mode bans new features. Is this a package on top of shipped features, or does it need language work first?

## Review of `591e69f65`

**Revise before sign-off.** Keep the signed error model and implementation plan intact. A direct library function for bounded, retry-safe HTTP calls can be evaluated independently.

- **Effect and fiber boundaries.** Osprey 0.39.2 rejects `call<T>` and `spawn(deadline: ms)` in the example. The signed grammar puts type parameters on the effect, and each instantiation has its own handler. The app's child fibers would perform an unhandled `Remote.call`, because a `once` operation cannot cross `spawn`. Putting the handler inside each child still leaves potentially blocking `await` and `sleep` in an arm that must be free of `div`. Put retry logic in an ordinary function called inside each worker. [Effect rules](../specs/language/0017-AlgebraicEffects.md#effect-declarations) · [Fiber rules](../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline)
- **Timeout and retry.** The signed deadline form covers a `div` body, and its bound excludes opaque, non-interruptible C calls. The HTTP client has its own transport timeouts. The example establishes neither a 2 s cancellation bound nor socket closure at fiber expiry. `httpGet` yields `Success(503)`, so the shown policy would reset the failure count. Classify retryable statuses and transport failures explicitly, restrict retries to replay-safe requests, and cap backoff within the caller's total budget. [HTTP client contract](../specs/runtime/0014-HTTP.md#status-only-client-http-status-client)
- **Breaker ownership and recovery.** The shown breaker counts its own open-circuit refusals as failures and admits all callers after cooldown. If multiple workers share one breaker, serialize admission and state transitions. Check that an open rejection issues no request, exactly one caller tests recovery after cooldown, and that its outcome closes or reopens the circuit.
- **Acceptance.** Use a local HTTP fixture with a delayed response, a `503` followed by a `200`, and concurrent callers at cooldown expiry. Assert attempt counts, elapsed bounds and resource cleanup. The separate `backoff` helper already avoids the branch syntax gap in [#530](https://github.com/Nimblesite/osprey/issues/530).
