# Common patterns with effects and explicit failure [EFFECT-WORKFLOW-PATTERNS]

Worked examples for [EFFECTS-WORKFLOW](../specs/language/0017-AlgebraicEffects.md) and [BLOCK-USE](../specs/language/0008-BlockExpressions.md#flat-binding-with-use-block-use).

## Runnable example: lookup policy [EFFECT-WORKFLOW-LOOKUP]

The handler supplies the lookup policy through a value operation. The caller handles the result as data. This uses a local result type so the example runs on Osprey 0.39.2.

```osprey
type LookupError = Missing
type LookupResult = Found { value: int } | Failed { error: LookupError }

effect Cache {
    lookup: fn(string) -> LookupResult
}

fn describe(result) = match result {
    Found { value } => toString(value)
    Failed { error: Missing } => "missing"
}

fn main() = {
    handle Cache {
        lookup key => if key == "ready" { Found { value: 42 } }
                      else { Failed { error: Missing } }
    }
    let hit = describe(perform Cache.lookup("ready"))
    let miss = describe(perform Cache.lookup("absent"))
    print("${hit} / ${miss}")
}
```

## Worked design: resilient calls [EFFECT-WORKFLOW-RESILIENCE]

`resilientCall` is an ordinary generic function. The request receives its remaining budget and returns `Result<T, E>`. The package returns `Result<T, RemoteError<E>>`, where the failure is `TimedOut`, `CircuitOpen` or `CallFailed { error: E }`. `breaker(policy, work)` configures one shared breaker for workers that finish within its scope. Admission supplies the policy along with the permit, so workers need only their request and classification.

### Retry and time [RESILIENCE-RETRY]

Start one monotonic budget before breaker admission. Classify each failure as retryable, terminal dependency failure or request rejection. The retryable class grants permission to replay that request. A request rejection can show that the dependency is reachable even when the caller receives `CallFailed`.

The adapter must bound transport work by the remaining time and release its resources on cancellation. Existing HTTP timeouts and a clamp around `poll` alone leave DNS and blocking `connect` outside that guarantee. Gate any hard HTTP timeout claim on evidence for resolution, connect, TLS, reads, writes and cleanup. [Fiber deadline contract](../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline)

### Breaker [RESILIENCE-BREAKER]

Admission and completion are short, serialized value operations. Each change between Closed, Open and HalfOpen creates a fresh opaque generation. An exhausted generation or ticket counter fails closed. Before admission, the caller registers cleanup with a fresh ticket. Cleanup can settle the probe even if cancellation discards the admission's answer, and a different ticket cannot settle it. Calls admitted in Closed can finish within budget even if another call opens the breaker. [Kill-safety](../specs/language/0036-StructuredConcurrency.md#kill-safety--cancel-killsafe)

### Reference algorithm [RESILIENCE-ALGORITHM]

This example targets [structured concurrency](../specs/language/0036-StructuredConcurrency.md#scopes-own-fibers--cancel-scope) and a budgeted HTTP adapter. The worker scope is inside the breaker and client lifetimes, so it drains on return or cancellation before either closes. A worker's finalizer abandons any still-live probe. `awaitRemote` maps only a timed worker's `DeadlineExceeded`; ordinary cancellation still unwinds.

**Library `@osprey/resilience`, written once:**

```osprey
type Health = Healthy | Unavailable | Cancelled
type Decision = Retryable | Terminal | Rejected
type RemoteError<E> = TimedOut | CircuitOpen | CallFailed { error: E }
type Circuit = Closed { gen: int, failures: int } | Open { gen: int, until: int }
    | HalfOpen { gen: int, owner: int } | Exhausted
export type Policy = { budgetMs: int, maxAttempts: int, baseDelayMs: int, maxDelayMs: int, threshold: int, cooldownMs: int }
type Permit = { gen: int, policy: Policy, end: int, probe: bool }
type Admission = Admitted { permit: Permit } | Expired | Refused
type Ticket = Issued { value: int } | NoTicket
type Report = Finished { gen: int, health: Health } | Abandoned

effect Breaker {
    ticket: fn() -> Ticket
    admit: fn(int, int) -> Admission
    complete: fn(int, Report) -> Unit
}

effect CallScope { enter: fn() -> Unit }

export fn withCleanup(release, work) = {
    handle CallScope {
        enter => {}
        finally => release()
    }
    perform CallScope.enter()
    work()
}

fn advance(gen, build) = {
    let next = satAdd(gen, 1)
    if next == gen { Exhausted } else { build(next) }
}

fn reopen(gen, policy, now) =
    advance(gen, fn(next) => Open { gen: next, until: satAdd(now, policy.cooldownMs) })

fn onAdmit(c, ticket, now) = match c {
    Open { gen, until } => if now >= until {
        advance(gen, fn(next) => HalfOpen { gen: next, owner: ticket })
    } else { c }
    _ => c
}

fn grant(c, ticket, policy, end) = match c {
    Closed { gen, failures: _ } => Admitted { permit: Permit { gen: gen, policy: policy, end: end, probe: false } }
    HalfOpen { gen, owner } => if ticket == owner {
        Admitted { permit: Permit { gen: gen, policy: policy, end: end, probe: true } }
    } else { Refused }
    _ => Refused
}

fn settleProbe(c, gen, report, policy, now) = match report {
    Abandoned => reopen(gen, policy, now)
    Finished { gen: reported, health } => if reported != gen { c } else {
        match health {
            Healthy => advance(gen, fn(next) => Closed { gen: next, failures: 0 })
            _ => reopen(gen, policy, now)
        }
    }
}

fn settleClosed(c, gen, failures, report, policy, now) = match report {
    Abandoned => c
    Finished { gen: reported, health } => if reported != gen { c } else {
        match health {
            Healthy => Closed { gen: gen, failures: 0 }
            Unavailable => {
                let count = satAdd(failures, 1)
                if count >= policy.threshold { reopen(gen, policy, now) }
                else { Closed { gen: gen, failures: count } }
            }
            Cancelled => c
        }
    }
}

export fn breaker(policy, work) = {
    mut circuit = Closed { gen: 0, failures: 0 }
    mut serial = 0
    handle Breaker {
        ticket => {
            let next = satAdd(serial, 1)
            if next == serial { NoTicket } else {
                serial = next
                Issued { value: next }
            }
        }
        admit ticket started => {
            let end = satAdd(started, policy.budgetMs)
            let now = monotonicMillis()
            if now >= end { Expired } else {
                circuit = onAdmit(circuit, ticket, now)
                grant(circuit, ticket, policy, end)
            }
        }
        complete ticket report => {
            let now = monotonicMillis()
            circuit = match circuit {
                HalfOpen { gen, owner } => if ticket == owner { settleProbe(circuit, gen, report, policy, now) } else { circuit }
                Closed { gen, failures } => settleClosed(circuit, gen, failures, report, policy, now)
                _ => circuit
            }
        }
    }
    work()
}

type Outcome<T, E> = { result: Result<T, RemoteError<E>>, health: Health }

fn healthOf(decision) = match decision {
    Rejected => Healthy
    _ => Unavailable
}

fn retryable(decision) = match decision {
    Retryable => true
    _ => false
}

fn attempts(classify, request, permit, n, delay) = {
    let remaining = satSub(permit.end, monotonicMillis())
    if remaining <= 0 { Outcome { result: Failure { error: TimedOut }, health: Cancelled } } else {
        let answer = request(remaining)
        if monotonicMillis() >= permit.end { Outcome { result: Failure { error: TimedOut }, health: Unavailable } } else {
            match answer {
                Success { value } => Outcome { result: Success { value: value }, health: Healthy }
                Failure { error } => retryOrStop(classify, request, permit, n, delay, error)
            }
        }
    }
}

fn retryOrStop(classify, request, permit, n, delay, error) = {
    let decision = classify(error)
    let limit = if permit.probe { 1 } else { permit.policy.maxAttempts }
    let remaining = satSub(permit.end, monotonicMillis())
    if remaining <= 0 { Outcome { result: Failure { error: TimedOut }, health: healthOf(decision) } }
    else if !retryable(decision) || n >= limit || delay >= remaining {
        Outcome { result: Failure { error: CallFailed { error: error } }, health: healthOf(decision) }
    } else {
        sleep(delay)
        attempts(classify, request, permit, satAdd(n, 1), min(satMul(delay, 2), permit.policy.maxDelayMs))
    }
}

fn runAdmitted(started, ticket, classify, request) = {
    use <- withCleanup(fn() => perform Breaker.complete(ticket, Abandoned))
    match perform Breaker.admit(ticket, started) {
        Expired => Failure { error: TimedOut }
        Refused => Failure { error: CircuitOpen }
        Admitted { permit } => {
            let outcome = attempts(classify, request, permit, 1, min(permit.policy.baseDelayMs, permit.policy.maxDelayMs))
            perform Breaker.complete(ticket, Finished { gen: permit.gen, health: outcome.health })
            outcome.result
        }
    }
}

export fn resilientCall(classify, request) = {
    let started = monotonicMillis()
    match perform Breaker.ticket() {
        NoTicket => Failure { error: CircuitOpen }
        Issued { value } => runAdmitted(started, value, classify, request)
    }
}

export fn awaitRemote(worker) = match await(worker) {
    Success { value } => value
    Failure { error: DeadlineExceeded } => Failure { error: TimedOut }
}

type TransportFault = TransientTransport { message: string } | TerminalTransport { message: string }
type HttpError = Transport { cause: TransportFault } | Status { code: int }

/// The adapter returns Result<int, TransportFault>; the int is an HTTP status.
export fn getWithin(client, path, ms) = match httpGetWithin(client, path, "", ms) {
    Failure { error } => Failure { error: Transport { cause: error } }
    Success { value } => if value >= 200 && value <= 299 { Success { value: value } } else { Failure { error: Status { code: value } } }
}

export fn classifyGet(error) = match error {
    Transport { cause: TransientTransport { message: _ } } => Retryable
    Transport { cause: TerminalTransport { message: _ } } => Terminal
    Status { code } => if code == 429 || code == 502 || code == 503 || code == 504 { Retryable }
        else if code >= 500 { Terminal }
        else { Rejected }
}

```

**App code:**

```osprey
import resilience::*

let policy = Policy { budgetMs: 2000, maxAttempts: 3, baseDelayMs: 100, maxDelayMs: 800, threshold: 5, cooldownMs: 30000 }

fn closeClient(client) = {
    let _ = discardError(httpCloseClient(client))
    {}
}

fn main() = match httpCreateClient("http://127.0.0.1:8080", 2000) {
    Failure { error } => print("no client: ${error}")
    Success { value } => {
        use <- withCleanup(fn() => closeClient(value))
        use <- breaker(policy)
        scope {
            let flaky = spawn(deadline: policy.budgetMs) resilientCall(classifyGet, fn(ms) => getWithin(value, "/status/503", ms))
            let users = spawn(deadline: policy.budgetMs) resilientCall(classifyGet, fn(ms) => getWithin(value, "/status/200", ms))
            print("flaky: ${toString(awaitRemote(flaky))}\nusers: ${toString(awaitRemote(users))}")
        }
    }
}
```

Validate a positive budget, attempt limit and breaker threshold, and nonnegative delays and cooldown when constructing the policy. The app closes only the client ID returned by its successful open.

## Acceptance [EFFECT-WORKFLOW-ACCEPTANCE]

- [ ] Check a resource-owning helper on normal return, arithmetic failure and a different abort. Prove release exactly once and that unrelated aborts keep unwinding.
- [ ] Prove the state transitions in the Osprey kernel, including simultaneous admission at cooldown, stale completion, cancellation and successful recovery.
- [ ] Prove the budget arithmetic and show via a controlled clock that expiry wins at equality, retries stay within the attempt limit and non-retryable failures issue a single request.
- [ ] Exercise a local HTTP fixture for 503 then 200, a delayed response and a cancelled half-open probe. Verify outbound request counts and that cancellation drains workers before closing the client. Cover each transport stage before claiming a hard timeout.
