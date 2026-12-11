# Common patterns with effects and explicit failure [EFFECT-WORKFLOW-PATTERNS]

**For TMC review.** These patterns use the signed [Draft 7 model](../plans/error-model.md).

| Need | Use |
| --- | --- |
| The caller can act on a failure | Return `Result<T, E>`. Name `Failure` explicitly and match the cases the caller inspects. A worker handles its own control effects and returns the outcome as data. |
| A block needs to stop early and release resources | Use a local abort handler when a failure must exit the block. Its return and abort arms produce the boundary's `Result`. Put resource release in a total `finally`. |
| A workflow needs a clock, store or shared state | Use value operations when a contextual dependency or state owner should supply the answer. Keep shared-state turns short and pass ordinary data between turns. |
| A workflow needs I/O, retries or several steps | Compose ordinary functions and explicit results in the worker. Put each blocking attempt under the time it has left, using a signed fiber deadline where the runtime and operation can honor it. Translate expiry into a typed failure at the boundary. |
| A workflow needs to control what runs next | Use `once` when a handler needs to capture and resume a continuation. Use `many` only when replaying the continuation and its captured state is intentional and legal. Keep control operations and their handlers in the same fiber. |

## Scope syntax [EFFECT-WORKFLOW-SCOPE]

In the default flavor, contextual `with f(a, b) { body }` desugars to `f(a, b, fn() => { body })` before AST construction. An optional `as x` before the block gives the callback one parameter. Argument evaluation, binding scope, closure capture and failure behavior follow the explicit call. Multistatement `if` branches use the existing [#530 plan](../plans/ml-conditional-syntax.md).

For example, `with withConnection(pool) as conn { process(conn) }` calls the scoped resource helper. The helper owns acquisition, release and its `Result` boundary.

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

```osprey
with breaker(policy) {
    resilientCall(classifyGet, fn(ms) => getWithin(client, path, ms))
}
```

`resilientCall` is an ordinary generic function. The request receives its remaining budget and returns `Result<T, E>`. The package returns `Result<T, RemoteError<E>>`, where the failure is `TimedOut`, `CircuitOpen` or `CallFailed { error: E }`. `breaker(policy, work)` configures one shared breaker for workers that finish within its scope. Admission supplies the policy along with the permit, so workers need only their request and classification.

### Retry and time [RESILIENCE-RETRY]

Start one monotonic budget before breaker admission. Classify each failure as retryable, terminal dependency failure or request rejection. The retryable class grants permission to replay that request. A request rejection can show that the dependency is reachable even when the caller receives `CallFailed`.

The adapter must bound transport work by the remaining time and release its resources on cancellation. Existing HTTP timeouts and a clamp around `poll` alone leave DNS and blocking `connect` outside that guarantee. Gate any hard HTTP timeout claim on evidence for resolution, connect, TLS, reads, writes and cleanup. [Fiber deadline contract](../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline)

### Breaker [RESILIENCE-BREAKER]

Admission and completion are short, serialized value operations. Each change between Closed, Open and HalfOpen creates a fresh opaque generation. The handler holds no turn during I/O or backoff. Calls admitted in Closed can finish within their budgets even if another call opens the breaker. [Handler turns](../specs/language/0036-StructuredConcurrency.md#the-handler-is-the-monitor--serial-turn)

### Reference algorithm [RESILIENCE-ALGORITHM]

Osprey for the signed target. It needs the planned `with` sugar, #530 block branches and a budgeted HTTP adapter (`httpGetWithin`), so it does not compile on 0.39.2. `try … finally` reports the call's health exactly once, including when a deadline cancels the worker ([ERR-DEADLINE]), with `Cancelled` as the initial value.

**Library `@osprey/resilience`, written once:**

```osprey
type Health = Healthy | Unavailable | Cancelled
type Decision = Retryable | Terminal | Rejected
type RemoteError<E> = TimedOut | CircuitOpen | CallFailed { error: E }
type Circuit = Closed { gen: int, failures: int } | Open { gen: int, until: int } | HalfOpen { gen: int }
type Policy = { budgetMs: int, maxAttempts: int, baseDelayMs: int, maxDelayMs: int, threshold: int, cooldownMs: int }
type Permit = { gen: int, policy: Policy, end: int, probe: bool }
type Admission = Admitted { permit: Permit } | Expired | Refused

/// Two short, total value operations: no turn is held during I/O or backoff.
effect Breaker {
    admit: fn(int) -> Admission
    complete: fn(Permit, Health) -> Unit
}

fn generation(c) = match c {
    Closed { gen, failures: _ } => gen
    Open { gen, until: _ } => gen
    HalfOpen { gen } => gen
}

fn reopen(gen, policy, now) = Open { gen: wrapAdd(gen, 1), until: satAdd(now, policy.cooldownMs) }

/// An expired Open circuit moves to HalfOpen under a fresh generation.
fn onAdmit(c, now) = match c {
    Open { gen, until } => if now >= until { HalfOpen { gen: wrapAdd(gen, 1) } } else { c }
    _ => c
}

/// Only the caller that moved Open to HalfOpen gets the probe permit.
fn grant(before, after, policy, end) = match after {
    Closed { gen, failures: _ } => Admitted { permit: Permit { gen: gen, policy: policy, end: end, probe: false } }
    HalfOpen { gen } => if gen != generation(before) { Admitted { permit: Permit { gen: gen, policy: policy, end: end, probe: true } } } else { Refused }
    Open { gen: _, until: _ } => Refused
}

/// A completion from an older generation changes nothing.
fn onComplete(c, gen, health, policy, now) = if gen != generation(c) { c } else { match c {
    HalfOpen { gen } => match health {
        Healthy => Closed { gen: wrapAdd(gen, 1), failures: 0 }
        _ => reopen(gen, policy, now)
    }
    Closed { gen, failures } => match health {
        Healthy => Closed { gen: gen, failures: 0 }
        Unavailable => if satAdd(failures, 1) >= policy.threshold { reopen(gen, policy, now) } else { Closed { gen: gen, failures: satAdd(failures, 1) } }
        Cancelled => c
    }
    Open { gen: _, until: _ } => c
} }

/// The breaker owns the state; every fiber in `work` shares it.
export fn breaker(policy, work) = {
    mut circuit = Closed { gen: 0, failures: 0 }
    handle Breaker {
        admit started => {
            let end = satAdd(started, policy.budgetMs)
            let now = monotonicMillis()
            if now >= end { Expired } else {
                let next = onAdmit(circuit, now)
                let answer = grant(circuit, next, policy, end)
                circuit = next
                answer
            }
        }
        complete permit health => { circuit = onComplete(circuit, permit.gen, health, policy, monotonicMillis()) }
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

/// One attempt under the time left; the deadline wins at equality.
fn attempts(classify, request, permit, n, delay) = {
    let remaining = wrapSub(permit.end, monotonicMillis())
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

/// Retry only a retryable failure, within the attempt limit and the budget.
fn retryOrStop(classify, request, permit, n, delay, error) = {
    let decision = classify(error)
    let limit = if permit.probe { 1 } else { permit.policy.maxAttempts }
    let stop = !retryable(decision) || n >= limit || delay >= wrapSub(permit.end, monotonicMillis())
    if stop { Outcome { result: Failure { error: CallFailed { error: error } }, health: healthOf(decision) } } else {
        sleep(delay)
        attempts(classify, request, permit, wrapAdd(n, 1), min(satMul(delay, 2), permit.policy.maxDelayMs))
    }
}

/// An ordinary generic function, run inside the caller's fiber.
export fn resilientCall(classify, request) = match perform Breaker.admit(monotonicMillis()) {
    Expired => Failure { error: TimedOut }
    Refused => Failure { error: CircuitOpen }
    Admitted { permit } => {
        mut health = Cancelled
        let checked = try {
            let outcome = attempts(classify, request, permit, 1, min(permit.policy.baseDelayMs, permit.policy.maxDelayMs))
            health = outcome.health
            outcome.result
        } finally { perform Breaker.complete(permit, health) }
        checked ?: Failure { error: TimedOut }
    }
}

type HttpError = Transport { message: string } | Status { code: int }

/// The HTTP boundary: any status outside 200..299 becomes a typed failure.
export fn getWithin(client, path, ms) = match httpGetWithin(client, path, "", ms) {
    Failure { error } => Failure { error: Transport { message: error } }
    Success { value } => if value >= 200 && value <= 299 { Success { value: value } } else { Failure { error: Status { code: value } } }
}

export fn classifyGet(error) = match error {
    Transport { message: _ } => Retryable
    Status { code } => if code == 429 || code == 502 || code == 503 || code == 504 { Retryable }
        else if code >= 500 { Terminal }
        else { Rejected }
}

```

**App code:**

```osprey
import resilience

let policy = Policy { budgetMs: 2000, maxAttempts: 3, baseDelayMs: 100, maxDelayMs: 800, threshold: 5, cooldownMs: 30000 }

/// The app: two concurrent calls behind one shared breaker.
fn main() = match httpCreateClient("https://httpbin.org", 15000) {
    Failure { error } => print("no client: ${error}")
    Success { value } => print(with breaker(policy) {
        let flaky = spawn resilientCall(classifyGet, fn(ms) => getWithin(value, "/status/503", ms))
        let users = spawn resilientCall(classifyGet, fn(ms) => getWithin(value, "/status/200", ms))
        "flaky: ${toString(await(flaky))}\nusers: ${toString(await(users))}"
    })
}
```

Validate a positive budget, attempt limit and breaker threshold, and nonnegative delays and cooldown when constructing the policy.

## Acceptance [EFFECT-WORKFLOW-ACCEPTANCE]

- [ ] Check a resource-owning helper on normal return, arithmetic failure and a different abort. Prove release exactly once and that unrelated aborts keep unwinding.
- [ ] Prove the state transitions in the Osprey kernel, including simultaneous admission at cooldown, stale completion, cancellation and successful recovery.
- [ ] Prove the budget arithmetic and show via a controlled clock that expiry wins at equality, retries stay within the attempt limit and non-retryable failures issue a single request.
- [ ] Exercise a local HTTP fixture for 503 then 200, a delayed response and a cancelled half-open probe. Verify outbound request counts, resource cleanup and which transport stages honor the deadline before publishing a hard timeout claim.
- [ ] For `with`, check parser and lowering equivalence to the explicit call, including argument order, capture and handler scope.
