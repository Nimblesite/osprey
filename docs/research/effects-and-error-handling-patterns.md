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

Start one monotonic budget before breaker admission. Attempts and backoff share it. Check the time before an attempt and again before accepting its result, with expiry winning at equality. Cap exponential backoff with saturating arithmetic. Return the last failure if the next delay would leave no time for another attempt. The first attempt counts toward the configured maximum.

Classify failures explicitly as retryable dependency failures, terminal dependency failures or request rejections. The retryable class also grants permission to replay that request. For HTTP, translate status responses such as 503 before classification. A request rejection can show that the dependency is reachable even when the caller receives `CallFailed`.

The adapter must bound transport work by the remaining time and release its resources on cancellation. Existing HTTP timeouts and a clamp around `poll` alone leave DNS and blocking `connect` outside that guarantee. Gate any hard HTTP timeout claim on evidence for resolution, connect, TLS, reads, writes and cleanup. [Fiber deadline contract](../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline)

### Breaker [RESILIENCE-BREAKER]

Use two short, serialized value operations to admit a call and record its outcome. The handler holds no turn during the request, backoff or await. Closed admits calls and counts consecutive dependency failures on completed logical calls. A healthy response resets the count, and caller cancellation leaves it alone. Open rejects without I/O. After cooldown, one caller atomically takes the half-open permit and makes one attempt. Its success or request rejection closes the breaker. Its dependency failure or cancellation reopens it and restarts cooldown.

Tag each permit with an opaque generation that changes when the breaker moves between Closed, Open and HalfOpen. Ignore completions from prior generations, so a late success from a previously admitted call cannot resolve an active probe. In the closed state, admitted calls can finish within their budgets even if a different call opens the breaker. A total cleanup releases a cancelled probe through the same state owner. [Handler turns](../specs/language/0036-StructuredConcurrency.md#the-handler-is-the-monitor--serial-turn)

## Acceptance [EFFECT-WORKFLOW-ACCEPTANCE]

- [ ] Check a resource-owning helper on normal return, arithmetic failure and a different abort. Prove release exactly once and that unrelated aborts keep unwinding.
- [ ] Prove the state transitions in the Osprey kernel, including simultaneous admission at cooldown, stale completion, cancellation and successful recovery.
- [ ] Prove the budget arithmetic and show via a controlled clock that expiry wins at equality, retries stay within the attempt limit and non-retryable failures issue a single request.
- [ ] Exercise a local HTTP fixture for 503 then 200, a delayed response and a cancelled half-open probe. Verify outbound request counts, resource cleanup and which transport stages honor the deadline before publishing a hard timeout claim.
- [ ] For `with`, check parser and lowering equivalence to the explicit call, including argument order, capture and handler scope.
