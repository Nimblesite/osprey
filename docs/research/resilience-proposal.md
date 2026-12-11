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
