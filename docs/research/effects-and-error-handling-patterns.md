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

Pseudocode for the signed target. `withAdmission` registers total cleanup before granting the permit and hands the permit to that cleanup before a cancellation can take effect. Cleanup reports the final health once, with `Cancelled` as the initial value.

```text
breaker(policy, work):
    state = Closed(freshGeneration(), failures = 0)
    handle Breaker with two value operations:
        admit(started):
            now = clock()
            end = satAdd(started, policy.budgetMs)
            if now >= end: return Failure(TimedOut)
            if state is Closed(g, _): return Success(Permit(g, policy, end, probe = false))
            if state is Open(_, until) and now >= until:
                state = HalfOpen(freshGeneration())
                return Success(Permit(state.generation, policy, end, probe = true))
            return Failure(CircuitOpen)

        complete(permit, health):
            if permit.generation != state.generation: return
            if state is HalfOpen:
                if health == Healthy: state = Closed(freshGeneration(), 0)
                else: state = Open(freshGeneration(), satAdd(clock(), policy.cooldownMs))
            else if state is Closed(g, failures):
                if health == Healthy: state = Closed(g, 0)
                if health == Unavailable:
                    next = satAdd(failures, 1)
                    if next >= policy.threshold:
                        state = Open(freshGeneration(), satAdd(clock(), policy.cooldownMs))
                    else: state = Closed(g, next)
    return work()

resilientCall(classify, request):
    started = clock()
    withAdmission(started) as permit:
        limit = 1 if permit.probe else permit.policy.maxAttempts
        delay = min(permit.policy.baseDelayMs, permit.policy.maxDelayMs)
        repeat for attempt = 1 through limit:
            remaining = permit.end - clock()
            if remaining <= 0: return Failure(TimedOut)
            answer = request(remaining)
            if clock() >= permit.end:
                health = Unavailable
                return Failure(TimedOut)
            if answer is Success(value):
                health = Healthy
                return Success(value)
            error = answer.error
            decision = classify(error)
            health = Healthy if decision == Rejected else Unavailable
            if decision != Retryable or attempt == limit or delay >= permit.end - clock():
                return Failure(CallFailed(error))
            sleep(delay)
            delay = min(satMul(delay, 2), permit.policy.maxDelayMs)

getWithin(client, path, remaining):
    response = HTTP.GET(client, path, deadlineBudget = remaining)
    if response is a transport failure: return Failure(Transport(response.error))
    if response.status is outside 200..299: return Failure(Status(response.status))
    return Success(response)

classifyGet(error):
    if error is Status(429, 502, 503, or 504) or a transient transport failure:
        return Retryable
    if error is another dependency failure: return Unavailable
    return Rejected

app:
    with breaker(policy) {
        resilientCall(classifyGet, fn(ms) => getWithin(client, path, ms))
    }
```

Validate a positive budget, attempt limit and breaker threshold, and nonnegative delays and cooldown when constructing the policy.

## Acceptance [EFFECT-WORKFLOW-ACCEPTANCE]

- [ ] Check a resource-owning helper on normal return, arithmetic failure and a different abort. Prove release exactly once and that unrelated aborts keep unwinding.
- [ ] Prove the state transitions in the Osprey kernel, including simultaneous admission at cooldown, stale completion, cancellation and successful recovery.
- [ ] Prove the budget arithmetic and show via a controlled clock that expiry wins at equality, retries stay within the attempt limit and non-retryable failures issue a single request.
- [ ] Exercise a local HTTP fixture for 503 then 200, a delayed response and a cancelled half-open probe. Verify outbound request counts, resource cleanup and which transport stages honor the deadline before publishing a hard timeout claim.
- [ ] For `with`, check parser and lowering equivalence to the explicit call, including argument order, capture and handler scope.
