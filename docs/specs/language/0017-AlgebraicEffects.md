🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Algebraic Effects

Effects let application code ask for work without fixing its implementation. A handler decides how that work happens. The compiler tracks the required operations and rejects an application that has not provided them.

`[EFFECTS-WORKFLOW]` Each need has one mechanism:

| Need | Use |
| --- | --- |
| The caller can act on a failure | Return `Result<T, E>` and match the cases the caller inspects. |
| A block must stop early and release what it holds | A local abort handler whose arms produce the boundary's `Result`, with release in a total `finally`. |
| A clock, store, policy or shared state | A value operation. Keep each turn short and total, and pass ordinary data between turns. |
| I/O, retries or several steps | Ordinary functions and explicit Results in the caller's fiber; pass the remaining budget to each blocking call, and bound `div` fibers with `spawn(deadline:)` ([ERR-DEADLINE](0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline)). Expiry becomes a typed failure. |
| Choosing what runs next | A `control` operation, resumed at most once. |

A policy is a function that installs a handler around a callback; inside a block, `use <- breaker(policy)` runs the rest of that block under it ([BLOCK-USE](0008-BlockExpressions.md#flat-binding-with-use-block-use)).

This is the normative effects contract shared by Default, ML and Python flavors, including staging and continuations. Examples below use Default and ML; [Python Flavor Syntax](0041-PythonFlavorSyntax.md#effect-declarations--flavor-python-effect) specifies Python's supported effect and handler notation. Delivery status and independent comparisons belong
to [the effects plan](../../plans/safety/algebraic-effects-and-structured-concurrency.md); the
[runnable guide](https://github.com/Nimblesite/osprey-examples/blob/main/src/osprey/examples/handlers/README.md) identifies what the current
prototype can execute.

## Worked example: bounded retries [EFFECT-WORKFLOW-RESILIENCE]

Resilient calls combine the first four rows in a budgeted HTTP workflow.

`[RESILIENCE-RETRY]` One monotonic budget starts before breaker admission. Only retryable failures grant permission to replay the request. A request rejection can confirm reachability even when the call fails. Every request gets the remaining budget, and the adapter bounds DNS, connect, TLS, reads, writes and cleanup by it before any hard-timeout claim ([ERR-DEADLINE](0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline)).

`[RESILIENCE-BREAKER]` Admission and completion are short, serialized value operations. Each change between Closed, Open and HalfOpen mints a fresh generation; an exhausted generation or ticket counter fails closed. A caller registers cleanup with a fresh ticket before admission, so cancellation can settle its probe and no other ticket can. Calls already admitted in Closed can finish within their budget even after the breaker opens ([kill-safety](0036-StructuredConcurrency.md#kill-safety--cancel-killsafe)).

`[RESILIENCE-ALGORITHM]` Workers run in a scope inside the breaker and client lifetimes, so they drain before either closes. A worker's finalizer abandons a live probe, and only a timed worker's `DeadlineExceeded` maps to `TimedOut`. Ordinary cancellation still unwinds. The reference implementation is [`resilient_call_workflow.test.osp`](../../../src/osprey/tests/workflows/resilience/resilient_call_workflow.test.osp), run against a controlled clock and transport.

## Manage an effect

Start with an ordinary function that requests an operation. Choose its
implementation where the application runs:

```osprey
effect Console { write: fn(string) -> Unit }
fn report() = perform Console.write("Order accepted")

let terminal = handler Console { write message => print(message) }
terminal(report)

mut captured = ""
let recording = handler Console { write message => { captured = message } }
recording(report)
print(captured)
```

`report` is unchanged. One handler prints; the other records the message for a
test. An operation is a typed request, a handler is its implementation, and
calling the handler runs the work within that implementation's scope.

### Callable handler values `[EFFECTS-HANDLER-VALUE]`

Default `handler E { op args => body }` and ML `handler E` with indented arms
produce callable values. `h(work)` / `h work` installs `h` while calling the
zero-argument function `work`. Construction installs nothing. Handler factories,
parameters, return values and ordinary function composition work normally:
`outer(|| => inner(work))`, or `use <- outer()` before `inner(work)`, installs `outer` around `inner`.

`[EFFECTS-HANDLER-VALUE-STATE]` A factory invocation captures its own environment.
Repeated calls of the resulting handler share its captured cells; independent
factory calls have independent cells. Each application creates a fresh handler
activation and cleanup lifetime, even when its captured state is shared.

### Handling the rest of a block `[EFFECTS-HANDLE-REST]`

```osprey
fn runReport() = {
    handle Console { write message => print(message) }
    report()
}
```

`handle` governs the following statements and final expression in its containing block; ML uses indented arms. A `handle` with nothing after it is an error, and so is one at file scope. A smaller region is a callable handler applied to it. `in` and `do` forms are rejected in both flavors; there are no compatibility aliases.

## Effect declarations

```ebnf
effectDecl ::= [ "static" ] "effect" IDENT [ "<" typeParams ">" ] "{" opDecl* "}"
opDecl ::= [ "control" [ "abort" | "once" ] ] IDENT ":" fnType
```

ML uses layout and `payload => result` operation types; the semantic fields
are identical. Modifiers are contextual. A modifier followed immediately by
`:` is an operation name, not a modifier. Static operations must be value
operations.

An undecorated **value operation**, on normal completion of its arm, returns a value to the caller, which continues once. Value mode alone does not prove termination or exclude effects requested by that arm. A **control operation** gives the handler its suspended
remainder, called a continuation. Bare `control` and `control once` resume at
most once; `abort` permits no resumption. `control many` is rejected ([MULTI-DEFERRED](#multiplicity--multi-axis)). Mode is
part of the operation's interface, so substituting a handler cannot change it.
Searching an arm for `resume`, including unreachable code, never selects mode.

`[EFFECTS-OP-TYPING]` Operations must be declared; performs and arm parameters
must match their positional arity and types. Unknown or duplicate arms are
errors. All arms are validated, including unused ones. Arguments are evaluated
once, left to right. `perform` does not accept named arguments.

### Generic effects

`[EFFECTS-GENERIC-DECL]` Effects may declare type parameters and `in`/`out`
variance. Operation parameter positions are inputs; result positions are
outputs. Each written instantiation has the declared arity and known,
well-formed types.

`[EFFECTS-GENERIC-INSTANTIATION]` `perform Stash<int>.take()` and
`handler Stash<int> { … }` use explicit arguments. Omitting arguments requests
inference. Both spellings work at either stage. Each handler site is
instantiated independently; its arms and handled operations must agree.
`Stash<string>` cannot answer `Stash<int>`.

`[EFFECTS-GENERIC-RUNTIME]` Operation identity includes the declaration,
resolved type arguments, operation and scoped instance. Lowering must preserve
that identity and full payload/result types; a runtime name or erased ABI is
not permission to merge distinct instantiations.

### Implicit effects `[EFFECTS-IMPLICIT]`

**Specified, not implemented** ([algebraic-effects plan](../../plans/safety/algebraic-effects-and-structured-concurrency.md#implicit-effects-effects-implicit)).

An effect may be used without a declaration. Its interface is implied by the code that performs and handles it.

```osprey
fn audit(order) = perform Audit.record("accepted ${order}")

let memory = handler Audit { record line => print(line) }
memory(|| => audit("A-17"))
```

`Audit` is declared nowhere. The compiler implies `effect Audit { record: fn(string) -> Unit }`.

- `[EFFECTS-IMPLICIT-SCOPE]` An effect name in `perform`, `handler`, `handle` or `mask` that resolves to no declaration implies an effect owned by the module where it is performed. A module that only handles a name and imports no effect of that name has an unknown effect: an error. The same name implied in two modules is two effects; a handler outside both names the one it means by module path, and an ambiguous name is an error listing both.
- `[EFFECTS-IMPLICIT-OPS]` The implied operations are those named by the owning module's performs and handler arms. Each operation's type is inferred by unification over all of them, and is generalised like a top-level function's. A use that leaves a type unconstrained is an error that asks for a declaration; no type is defaulted. A handler in another module is checked against the implied interface: an arm for an operation the interface lacks is an error with the nearest operation suggested, and an implied operation no perform uses is a warning.
- `[EFFECTS-IMPLICIT-MODE]` Implied operations are value operations of a dynamic effect, and may be installed statically ([STAGE-HANDLE-STATIC](#static-handlers--stage-handle-static)). Control operations, `static effect`, type parameters and variance require a written declaration.
- `[EFFECTS-IMPLICIT-SAME]` An implied effect is identical to the written declaration of its interface: rows, identity, discharge, lowering and diagnostics. Writing the declaration out changes no output. Test: every corpus program with an implicit effect compiles to the same IR with the implied declaration inserted.
- `[EFFECTS-IMPLICIT-OUTLINE]` The effect and operation names are known from the parse, so they are part of the module's outline ([META-ORDER-OUTLINE](0056-Metaprogramming.md#order-of-expansion-meta-order)); the operation types are known after inference.
- `[EFFECTS-IMPLICIT-SHOW]` Diagnostics and hovers print the implied declaration, and the editor offers to write it out ([LSP-EFFECTS-IMPLICIT](../tooling/0020-LanguageServerAndEditors.md#implied-effect-interfaces-lsp-effects-implicit)).

### Effect functions `[EFFECTS-FN]`

`effect` in front of a function makes it replaceable. The function is then three things at once: an effect with one operation, that operation's default answer, and an ordinary function to call.

```osprey
effect fn now() -> string = clockText()
fn stamp(line: string) -> string = "${now()} ${line}"

print(stamp("started"))          // the real clock

fn test() = {
    handle now = || => "12:00"
    stamp("started")             // "12:00 started"
}
```

Callers write `now()`. Nothing is performed by hand, passed in or installed at the entry. A test, a policy or a caller replaces the function for the rest of a block with any function of the same type.

| | Default | ML | Python |
| --- | --- | --- | --- |
| Declare | `effect fn log(line: string) -> Unit = print(line)` | `effect log line = print line` | `@effect` on a `def` |
| Without a body | `effect fn log(line: string) -> Unit` | `effect log : string => Unit` | the same `def` with an exact `...` body |
| Replace for the rest of a block | `handle log = quiet` | `handle log = quiet` | `with quiet:`, where `quiet` is a `def` under `@handler(log)` |
| As a value to apply | `handler log = quiet` | `handler log = quiet` | `quiet` |

- `[EFFECTS-FN-DECLARE]` `effect fn f(params) -> R = body` declares the effect `f` with one value operation `f`, whose type is the function's. `static`, `export` and written type parameters go where they go on any effect or function; a type that inference leaves open is an error that asks for a type parameter. It takes both the function name and the effect name `f`, so a second declaration of either is a duplicate. A comma-separated parameter list is flat in ML too; a curried one is refused, because the operation answers once, when every argument is there.
- `[EFFECTS-FN-CALL]` `f(args)` performs the operation, and so does calling `f` as a value: the handlers in force at the call decide, not those where the value was made. The innermost active handler for `f` answers. When there is none, the body runs **where the call is, under the handlers the call is under**, as the body of any function does. `mask f` skips one handler and then the same rule applies.
- `[EFFECTS-FN-PLAIN]` In a program that never handles `f`, `effect fn f` and `fn f` are the same: same answers, same evaluation order, same emitted code. Adding the word to a function changes no caller, except one whose written row leaves out `f`.
- `[EFFECTS-FN-HANDLE]` `handle f = e` stands for `handle f { f args => e(args) }`. `e` is evaluated once, before the handler is installed. A function literal is the arm itself, so it may write captured state as an arm may ([EFFECTS-HANDLER-STATE](#handler-owned-state)). The braces form remains for a `return` or `finally` clause. An arm runs outside its own handler, so an arm that calls `f` reaches the next handler out and, after the last, the body: `handle log = |line| => log("[test] ${line}")` adds to `log` without knowing what it does. A body reached that way runs under the handlers around that arm.
- `[EFFECTS-FN-ABSTRACT]` Without a body there is no default, and a call that nothing handles is the usual unhandled-effect error.
- `[EFFECTS-FN-ROW]` `f` is in the row of everything that calls it, so `![]` still means that nothing can be replaced or observed. What the body needs is in the row too, **unless `f` is handled**: with `effect fn log(line) = perform Console.write(line)`, a caller of `log` needs a handler for `Console` or one for `log`, and either is enough. An enclosing handler for an effect discharges it from both parts. At the program entry an effect function with a body needs no handler. A written row names it in brackets, `![now]`; a bare lowercase `!now` is a row variable, and naming one after an effect function in scope is an error that suggests the brackets. A written `![log]` admits what the body of `log` needs, and a caller of a function so annotated needs it as well.
- `[EFFECTS-FN-CALLBACK]` A function passed to an effect function performs nothing (`![]`). A replacement runs outside the handlers between it and the call, so a callback that performed `now()` would silently get the real clock in place of a fake one installed there. A policy that runs effectful work is a [handler value](#callable-handler-values-effects-handler-value) or an ordinary function.
- `[EFFECTS-FN-CONTRACT]` A contract on the function is the contract of the operation ([EFFECTS-CONTRACTS](#contracts-on-operations--effects-contracts)): callers rely on `@ensures` whichever function answers, so the body and every replacement must keep it.
- `[EFFECTS-FN-TRANSPORT]` The body answers only where no handler is active under the innermost rule, including in fibers and after a suspension. A handler that the runtime fails to find there is an invalid-runtime-state error, never a reason to run the body.
- `[EFFECTS-FN-SAME]` An effect function adds nothing to what effects can express. Every program that uses them has the same meaning as one with ordinary functions, `perform`, `handle` and `mask` in which each call that a handler answers is a `perform` and every other one is an ordinary call.

<a id="handlers"></a>

## Scope, composition and instances

A perform selects the innermost **active** matching operation implementation,
including through helper calls. The location where the helper was defined does
not select a handler. Arm variable captures, however, keep their definition's
lexical environment. Nested partial handlers can answer complementary
operations; an uncovered operation searches outward.

Operation arms, return clauses and finalizers execute **outside their own
activation**. Performing the same operation in an arm therefore forwards to an
outer handler; it does not call itself. An absent outer handler is an ordinary
unhandled-effect error. Deep resumption reinstalls the suspended activation and
all intervening scopes for the resumed computation.

```ebnf
handleExpr   ::= "handle" [ "static" ] effectRef [ "as" identifier ] "{" clauses "}"
handlerValue ::= "handler" [ "static" ] effectRef [ "as" identifier ] "{" clauses "}"
maskExpr     ::= "mask" ( effectRef | capabilityName ) "{" expr "}"
clauses ::= { handlerArm } [ returnClause ] { handlerArm } [ finallyClause ] { handlerArm }
          | { handlerArm } finallyClause { handlerArm } [ returnClause ] { handlerArm }
returnClause ::= "return" identifier "=>" expr
finallyClause ::= "finally" "=>" expr
```

`[EFFECTS-IDENTITY]` An effect's identity is its declaration, not its name: two modules that each declare `effect Fail<E>` have two effects, and a handler for one never catches the other. An effect is private to its module unless exported. The prelude declares no shared failure effect.

`[EFFECTS-INSTANCE]` An instance exists only as one entry into one handler: `handle Fail<ParseError> as cap { … }` binds `cap` for the handled code, and each entry mints a fresh runtime identity. `perform cap.die(e)` goes to that instance only. A parameter takes it as `cap: instance Fail<ParseError>`, keyed by the declaration. There is no free-standing `instance` expression. An instance is second-class, and so is any closure that captures one: it can be passed down and used, never returned, assigned to `mut`, stored, spawned or passed to C. Passing it to an ordinary function counts as what that function does with the parameter: a helper that performs, sends, spawns, stores or hands its parameter to C, directly, through a local alias or by forwarding it to another such helper, refuses the instance at the call (`capability_escapes_through_helper.ospo` and its ML twin). A helper that only calls its parameter accepts it. No operation is ever performed on a dead handler.

```osprey
type ParseError = BadSyntax { offset: int } | TooLarge
effect ParseFail { control abort die: fn(ParseError) -> never }

type IntPair = { first: int, second: int }

fn parsePair(a, b) -> Result<IntPair, ParseError> = {
    handle ParseFail as cap {
        die err => Error { message: err }
        return pair => Success { value: pair }
    }
    IntPair { first: parseWith(cap, a), second: parseWith(cap, b) }
}

fn parseWith(cap: instance ParseFail, raw) ! ParseFail = match parseInt(raw) {
    Success { value } => value
    Error { message: _ } => perform cap.die(BadSyntax { offset: 0 })
}
```

`[EFFECTS-MASK]` Default `mask E { body }` and ML `mask E` with an indented body
skip one enclosing activation for that resolved effect instance while evaluating
`body`. Masking a named capability uses `mask db`. It skips that activation's
arms, preserves other effects and any handlers installed inside `body`, and
requires the skipped outer scope in the row. Nested masks skip successive
activations. It neither removes the requirement nor grants an implementation.

The static proof counts the masks a request is under. A request under `n` masks
of its effect instance is discharged by the `n+1`th enclosing activation that
answers its operation. Nesting depth and handler counts saturate at a fixed
bound, and a saturated request is never discharged, so the proof stays sound. A
`mask` that would skip into a compile-time handler of the same effect is
rejected: discharge removes that activation before the program runs, so there is
nothing to skip.

<a id="effectful-function-types"></a>
<a id="effect-row-polymorphism-effects-row-poly"></a>

## Effectful function types `[EFFECTS-ROW-POLY]`

A function type records permitted operations as an effect row. Most application
code can leave it inferred. Public higher-order interfaces can name an unknown
remainder:

```ebnf
effectSet ::= "!" row
row ::= effectRef | rowVar | "[" [ effectRef { "," effectRef } ] [ "|" rowVar ] "]"
effectRef ::= IDENT [ "<" typeList ">" ] [ "@" capabilityName ]
```

`!Console`, `![Console, Store]` and `![]` are closed bounds. Lowercase `!e`
(or `![|e]`) is a row variable; `![Console | e]` adds known requirements to
an open remainder. An omitted annotation requests inference, not purity.
A whole-effect entry permits that declaration's operations; internal inference
retains individual operations for partial discharge.

`[EFFECTS-GENERIC-ROWS]` Explicit row arguments pin instantiation and have the
same arity/type rules as performs. Omitted generic arguments are inferred.

Rows are multisets of resolved scoped operation labels with an optional tail.
Multiplicity here counts **handler scopes**, not executions: two sequential
calls to one capability need one requirement; forwarding or masking can require
another scope. Different labels commute; occurrences of the same label retain
their inner/outer order. Sequencing computes a common admissible row, not a
concatenation of operation executions.

Equality unification matches labels and scope occurrences, solves remaining
flexible tails and performs occurs checks after substitutions. With distinct
labels and distinct flexible tails, `<E|r1> = <F|r2>` may use fresh `t` with
`r1=<F|t>` and `r2=<E|t>`. `<E|r> = <F|r>` has no finite solution; freshening
must not discard the shared-tail constraint. Closed rows must match exactly
under equality; cyclic row substitutions are rejected.

The preceding equality rules solve inference constraints, not annotation admissibility. Annotation checking uses **inclusion**, not equality: inferred requirements
must fit the declared bound; permitted unused operations are legal. When a
function's body is a closure literal — which every curried ML binding
`f a b = …` lowers to ([FLAVOR-ML-CURRY](0024-MLFlavorSyntax.md#functions-and-currying))
— the declared bound covers the full application: the requirements it must
admit are those of the innermost body, not only those of constructing the
returned closure. Quantified
annotation tails are rigid while checking, so extra requirements cannot be
hidden by assigning them to the caller's variable. Free row variables generalize
at function/let boundaries when absent from the environment, subject to the
same ownership/value restrictions as type variables. Captured mutable state
cannot be generalized into incompatible uses.

`[EFFECTS-STATIC-DISCHARGE]` A handler removes one scoped occurrence of each
operation it supplies, at the matching instantiation and instance. Arm, return
and finalizer requirements remain in the enclosing row. A missing operation
names its effect, operation and relevant handler in the diagnostic. The selected
program entry has an empty closed row, apart from effect functions with a body
([EFFECTS-FN-ROW](#effect-functions-effects-fn)). A requirement the entry cannot discharge
is reported at the first top-level statement that brings it in, or at `main`'s
declaration when the top-level statements bring in none; a library export's is
reported at the export's declaration. The same holds for an unresolved callable
and an undischargeable callback. Compiler-provided host operations retain
their declared target capabilities; this rule does not turn builtin I/O into
untracked pure computation.

`[EFFECTS-ARM-SCOPE]` An arm runs outside its own `handle`, with the handlers
that were in force where the `handle` was entered. An operation it performs, a
fault it raises and an abort it makes pass its own handler and every handler and
`try` between it and the call. The arm of a `control once` operation keeps this
scope before and after `resume`. A fault or an abort that leaves the resumed body
comes back to `resume`, so a `try` or a handler around `resume` in the arm answers
it. A `spawn` body may perform a value operation only if its arm needs no control
operation from outside ([ERR-FIBER](0011-LightweightFibersAndConcurrency.md#fibers-and-c-callbacks-err-fiber)).

Effect requirements propagate through calls, generic/higher-order arguments,
returned closures, fields and fibers. Constructing a closure does not perform
its latent operations, and being constructed inside a handler does not discharge
operations invoked after escape. Not calling a callback contributes none of its
latent requirements. Builtin behavior belongs to the resolved binding; shadowing
a builtin name cannot confer builtin effect behavior.

`[EFFECTS-PROVENANCE]` Callable provenance follows values through constructor and
record fields, list and map elements, collection `+`, Result payloads, and fibers.
An operator that produces a primitive value does not carry the callable
provenance of its operands into that result. Analysis of recursive aggregates
must reach a finite fixed point: a repeated structural access cycle is
summarised as every callable stored below it. If a nested value must be
widened, projections
through it remain unknown rather than being treated as pure; invoking an
unresolved callable is rejected. Widening never removes a known operation
requirement or turns an unknown field into proof that a same-named free function
was selected.

`[EFFECTS-FIELD-ROWS]` A function-typed record or variant field may write a
closed row after its type: `press: fn(string) -> int ![]` in Default,
`press : (string) -> int ![]` in ML. Every construction must store a function
whose effects fit the row. An empty row also excludes runtime builtins such as
`print`, and a stored function whose effects cannot be proven is rejected. A
call through the field then performs exactly the written row, whether the field
is projected, bound by a pattern or called as a method, and wherever the value
travelled. This holds where its own provenance is not tracked, such as across
`map`, `toList` and `mapList`. A field name declared in several types is trusted
only when every declaration writes a row; the call performs their union. A field
row has no open tail. Each entry names a declared effect, and a generic effect
names its instance (`![Signal<Query>]`). A field of type `Result<F, E>`
with `F` a function type may write a row too: a construction stores a function
that fits the row or a `Error` value, which holds no function. A row on a field
that holds no function is rejected. `[EFFECTS-DIV-POSITIVITY]` A row never vouches
for termination when a parameter of the field's function type leads back to the
record itself, through declared fields and aliases, or to `any`, which can hold
it, or when the function type names a non-positive type directly: one that occurs
left of an arrow in a field of a type in its own strongly connected component (a
positive `Bag` that holds a `Knot` is not one). A
generic field is judged at its instance, so `Holder<Knot>` with
`hold: fn(X) -> int ![]` takes a `Knot`. `type Coil = { u: fn(Coil) -> int ![] }`
with `fn unroll(f) = f.u(f)` hands the stored function itself, so a call through
such a field carries `div`, and so does a call through `Kit<Coil>` or a
`Maker<Coil>` that returns one; `Kit<int>` stays total. A generic record that
names itself with its parameters swapped is followed too. The checker's search is
generated from `positivity.lean` ([CORRECT-BY-CONSTRUCTION](../tooling/MathToCode.md#correct-by-construction-correct-by-construction)).

```osprey
effect Alarm { ring: fn() -> int }
type Control = { label: string, press: fn(string) -> int ![] }

let quiet = Control { label: "go", press: fn(text) => length(text) }       // accepted
let loud = Control { label: "go", press: fn(text) => perform Alarm.ring() } // rejected
```

## Host operations `[EFFECTS-HOST]`

**Specified, not implemented** ([algebraic-effects plan](../../plans/safety/algebraic-effects-and-structured-concurrency.md#host-operations-as-effects-effects-host)).

- `[EFFECTS-HOST-OPS]` Each host operation the compiler provides (console output, files, clock, network, process) is an operation of a declared builtin effect, such as `print` as `Stdout.write`. Calling the builtin performs the operation; no `perform` is written.
- `[EFFECTS-HOST-DEFAULT]` Each host operation is an effect function ([EFFECTS-FN](#effect-functions-effects-fn)) whose body is the runtime call the builtin makes today. A handler for that effect inside the program takes precedence by the innermost rule. A build in which no such handler exists compiles each host operation to the same direct call as before ([META-EFFECTS-PERF-HOST](0056-Metaprogramming.md#performance-meta-effects-perf)).
- `[EFFECTS-HOST-CAPABILITY]` A handler for a builtin effect replaces the interpretation, not the target capability check: a host operation that a target lacks is still rejected where it is performed, unless every path to it in that build is covered by a substitute.

## Handler-owned state

`[EFFECTS-HANDLER-STATE]` Arms may capture mutable cells. Each captured cell has
one identity shared with its originating scope; promotion cannot copy its value
into an independent cell. Assignment requires handler mutation authority under
[Bindings](0003-Syntax.md#bindings), preserved through specialization. Reusable
continuations must satisfy the additional captured-state replay obligations.

<a id="resuming-handlers"></a>

## Resuming and transforming answers

`[EFFECTS-HANDLER-ARMS]` Let the handled body return `A`, the handler answer `B`,
and an operation return `R`. A value arm returns `R`; a control arm returns `B`.
A `return value => expression` clause converts normal body completion from `A`
to `B`; its default is identity, requiring `A=B`. It is not applied to a control
arm's answer. There is at most one return clause and one finalizer.

```osprey
effect Ask { control value: fn() -> int }
let answering = handler Ask {
    value => resume(21)
    return value => "answer=${value}"
}
print(answering(|| => perform Ask.value()))
```

`[EFFECTS-RESUME]` Inside a control arm, `resume(v)` supplies `R` and runs the
captured remainder deeply; it returns that branch's answer `B`. `resume()`
supplies `Unit`. A control arm can run more code after a resume returns.
Returning without resuming abandons the remainder and answers `B`. Value and
abort arms have no usable continuation.

`[EFFECTS-CONTINUATION-OWNERSHIP]` `resume` is second-class, like a handler instance: it is used inside its arm and cannot be captured by a closure, returned, stored or spawned. A continuation therefore never outlives the handlers, instances or `try` it was captured under. Returning without resuming drops it, running its cleanup.

`[EFFECTS-RESUME-NESTING]` The continuation includes intervening suspended arm
frames up to its answering handler. Their post-resume work settles from the
innermost live frame outward, including under nested partial handlers.

### Finalization `[EFFECTS-FINALIZATION]`

`finally => cleanup` in a handler is a `Unit` cleanup clause. It runs exactly
once when that activation ends: normal completion, abandonment, cancellation or
an abort from the body or a `once` arm before it resumes. Every
abort releases every captured environment on its way out. On normal completion
the return clause runs first.

`[EFFECTS-FINALLY-TOTAL]` The row of a `finally` clause excludes `div`
and unhandled control operations. A compile error names any unhandled control
operation. Cleanup can handle arithmetic faults locally with `try`. The arm of a
value operation that a `finally` performs runs inside the cleanup, so that arm
may leave no control operation unhandled either, an arithmetic fault included. A handler
arm also excludes `div`; the resumed body's `div` belongs to the handler
expression. Checked by
`finally_admits_only_value_operations` and
[`effects_finally_arm_rejected.ospo`](../../../src/osprey/examples/failscompilation/effects_finally_arm_rejected.ospo).

Nested finalizers execute inner to outer. A compile-time handler discharges its
cleanup into the program as `let answer = body; cleanup; answer`.

## Runtime transport obligations

`[EFFECTS-OPERATION-MAILBOX]` Transport preserves every operation operand and
answer at any accepted arity, including managed values and complete `Result`
variants. Storage stays alive through its owning continuation and aliases;
release happens exactly once per owned reference, including abandonment.
An absent operand is an invalid-runtime-state error, never a fabricated zero.

`[EFFECTS-FIBER-PERFORM]` Independent performers serialize access to a shared
handler's mutable state and cannot exchange operands or answers. Nested deep
resumption retains logical ownership and must not deadlock on a physical lock.
Concurrent activations that alias one captured cell must share its logical state owner; otherwise the checker rejects concurrent access. Independent per-activation locks are insufficient. Alias/ownership checks survive static discharge.
Cross-fiber ownership and cancellation follow
[Structured Concurrency](0036-StructuredConcurrency.md); serialization alone
cannot prove reusable-continuation safety.

## Stage — [STAGE-AXIS]

`[STAGE-AXIS]` Stage selects whether a handler interpretation is discharged during compilation or dispatched at runtime. A `static effect` requires static interpretation; an unmarked declaration defaults to dynamic interpretation and also permits an explicitly selected static interpretation of its value operations. Operation mode and multiplicity remain declaration contracts independent of that selection. No axis is inferred by searching an arm for `resume`.

`dynamic` is the default. A dynamic handler may be selected at runtime. `static` requires compile-time selection and specialization of the interpretation, eliminating handler dispatch while preserving the interpreted computation. Its operands, captured values and results may still be computed at runtime; static selection does not require constant evaluation.

## Declaring a stage — [STAGE-DECL]

`[STAGE-DECL]` The `static` modifier precedes `effect` in both flavors. The static requirement is retained on every resolved operation reference; selecting a static interpretation for an unmarked effect does not change that operation's identity. Generic instantiation and stage are independent: explicit or inferred type arguments identify the same operation in either stage.

Operation modes are defined once in [Effect declarations](#effect-declarations). Static operations use value mode; dynamic operations may use value or control mode.

## Static handlers — [STAGE-HANDLE-STATIC]

`[STAGE-HANDLE-STATIC]` `handle static E` interprets `E` within its computation; `handler static E { arms }` is its callable form. Application must resolve its interpretation at compilation. Control operations cannot be installed statically. The compiler must know the selected interpretation's code and capture bindings, but need not know their runtime values. Arbitrary runtime selection of a heap handler value does not imply static discharge. Runtime and static interpretations must preserve the same operation contract and captured binding identities.

`[STAGE-STATIC-TOTAL]` A static region MUST cover every operation of the resolved effect instantiation, and all must be value operations. A mixed value/control declaration cannot be installed statically; split the interfaces when separate staging is required. Missing, duplicate and unknown arms are compile errors naming the operation.

`[STAGE-STATIC-TAIL]` A static arm supplies an operation result. Normal return continues the computation once in tail position. It MUST NOT capture, store or explicitly resume a continuation, or abandon the computation. A tail `resume(v)` is written as the value `v`; control handlers belong to the dynamic stage.

`[STAGE-STATIC-MONOTONE]` An arm selected for static interpretation may introduce only operations that are themselves statically discharged, including through helpers and callbacks. A residual runtime operation requiring effect-handler dispatch in an arm is rejected. Source-authorized memory reads/writes may remain, retaining the purity, ownership and replay obligations below. Builtin effects remain obligations without explicit `perform` syntax. Validation applies to unused arms too; an outer dynamic handler does not satisfy this condition.

A static arm may read or mutate captured state under the same source-level handler authority as a dynamic arm. Discharge preserves the shared cell, rather than copying its current value, and retains state-access obligations for residual purity, ownership and replay checks. Rewriting an arm does not authorize mutation elsewhere or make its state replayable.

`[STAGE-STATIC-FINITE]` Discharge MUST terminate. A compiler may enforce documented step and depth bounds and reject a transformation it cannot finish. Exhausting a bound is a source-located compilation error, never stack overflow or partially rewritten output.

## Rows and discharge — [STAGE-ROW]

`[STAGE-ROW]` The row representation and unification rules are [EFFECTS-ROW-POLY](#effectful-function-types-effects-row-poly). Labels retain resolved effect, operation and generic-instantiation identity. The declaration supplies mode, multiplicity and any static requirement; the handler selects a permitted stage. Duplicate scoped labels are retained.

`[STAGE-ROW-DISCHARGE]` A handler removes only the operation occurrences it covers, at the matching instantiation and scope. Effects of arms, return transformations and finalizers remain obligations. A static region MUST be explicitly selected; a simple value implementation is not silently promoted. A statically selected region covers value operations only and a `static effect` cannot be installed dynamically. Requirements propagate through calls, higher-order arguments and fibers.

## Handlers are lowering passes — [STAGE-LOWER]

`[STAGE-LOWER]` Static discharge is a semantics-preserving transformation of a resolved and validated program. It preserves operation input/result types, binding identities, observable order, evaluation count and residual effects. Arguments are evaluated once, left to right, before arm parameter bindings become visible. Arm captures refer to their definition environment; shadowing at a perform site cannot change them. Specializing a helper preserves the same captures and mutable locations as a direct invocation.

`[STAGE-LOWER-ORDER-PHASE]` The required order is:

1. Parse both flavors to canonical AST while preserving declarations, arms and performs.
2. Assemble modules and resolve declarations and lexical identities.
3. Validate all operation contracts, arms, argument/result types, generic instances and transitive effect obligations, including unused arms.
4. Specialize and discharge static regions.
5. Validate transformed types, then check target and kernel capabilities before code generation. Reuse step 3's effect proof when it covers the residual. A residual needs its own effect proof if discharge leaves a static operation reached through a value or if the source checker deferred a GPU callback until discharge supplied its concrete function.

Source validation evidence, mutation authority and replay-relevant operation and capture identities survive discharge. Transformed code neither gains authority nor loses valid authority merely because handler syntax was erased. Errors retain original source locations. Editor services inspect the original contracts. An empty row produced by unchecked erasure is not evidence of correctness.

`[STAGE-LOWER-ORDER]` Invocation selects the innermost active enclosing handler instance covering the resolved operation, including when a helper was defined outside that region. Static specialization reproduces this selection; the perform's source location does not select an instance. Arm captures remain lexical to their definition environment. An inner region is discharged before its enclosing region consumes the result. Independent transformations may commute only when doing so preserves observations.

`[STAGE-LOWER-DYNAMIC]` Rewriting inside a dynamic region MUST preserve that region's scope, dispatch and operation order. Specializing a helper does not erase its original declaration if other callers still require it. An uncovered call reports its missing operation, not an invented unknown-identifier error.

## Zero residue — [STAGE-RESIDUE]

`[STAGE-RESIDUE]` No static perform or runtime effect-handler dispatch or installation survives successful discharge. Ordinary residual functions, closures, calls and allocations may remain, including closure environments that preserve captured bindings. They MUST NOT perform runtime effect lookup, handler installation or continuation capture on behalf of the discharged effect. Zero dispatch residue does not promise elimination of every ordinary indirect call or allocation; relative speed and allocation claims require measurements.

## Effects as dialects — [STAGE-DIALECT]

`[STAGE-DIALECT]` Typed static operations form a compiler dialect and their handler interpretations define lowering rules. Coverage proves all source operations have interpretations; validation preserves their contracts; residual checks establish target legality.

`[STAGE-DIALECT-INDEPENDENT]` This model does not require MLIR or another particular compiler framework. An implementation must satisfy the same observable contracts whether it uses AST rewriting, an intermediate representation or another internal form.

`[STAGE-DIALECT-PORTABLE]` Changing the compiler's internal dialect representation MUST NOT change source types, lexical capture, evaluation order or diagnostics' source attribution.

## GPU legality — [STAGE-GPU-LEGAL]

`[STAGE-GPU-LEGAL]` After validated static discharge, a kernel's residual row admits only `Arith` (handled by the GPU combinator or `try`) and kernel-local scalar `control abort -> never` without `finally` ([ARITH-DEVICE-RECOVERY](0037-ArithmeticEffects.md#gpu-kernels--arith-device-recovery)). `once`, `div`, `finally`, unhandled user aborts and non-scalar aborts are rejected, and the kernel must satisfy the target's data-type, memory and control-flow restrictions. An empty row alone does not prove an arbitrary program executable on a GPU.

`[STAGE-GPU-KERNEL]` A `kernel` region supplies static interpretations for its device operations. It is checked using the same transformation and residual obligations as other static regions.

`[STAGE-GPU-DIAG]` A rejected region identifies the remaining effect/operation or unsupported target construct at the kernel boundary. An unresolved higher-order requirement is not treated as pure.

## WebAssembly — [STAGE-WASM]

`[STAGE-WASM]` Static discharge requires no runtime continuation and is portable when the resulting ordinary program is supported. Dynamic value handlers likewise need no captured continuation. Under the [target error model](../../plans/safety/error-model.md), `control abort -> never` (and `try`) lower without capturing a continuation and run on every target; only `once` depends on a target's one-shot capability.

### Multiplicity on wasm32 — [MULTI-WASM]

`[MULTI-WASM]` Continuation semantics are independent of the target. A backend without the one-shot capability a `once` continuation needs MUST reject the program before linking, naming the effect, operation and capability. Host-native pthread support does not imply support in a native mobile library.

| Operation shape | Backend obligation |
|---|---|
| Static value | Validated discharge and supported residual code |
| Dynamic value | Value dispatch without capturing a continuation |
| Control `abort` | Non-local transfer plus exact-once cleanup on every target (no continuation capture under [ERR-MODEL-SEVEN](../../plans/safety/error-model.md)) |
| Control `once` | Second-class affine continuation (no escape) |

## Reactive signals — [STAGE-SIGNALS]

`[STAGE-SIGNALS]` A signal read may be represented by a static effect such as `Signal<T>.read`. Its interpretation supplies the value; dependency reporting retains the resolved operation identity before discharge.

`[STAGE-SIGNALS-DIRTY]` A computation's dependency set contains the signal operations it may reach. It is a sound static may-read set, not necessarily the values read on one execution. Declared effect annotations are allowed-effect bounds; an allowed but unused signal is not a type error.

`[STAGE-SIGNALS-EXACT]` Dependency reporting MUST state its precision:

- Resolved generic instances are distinct; `Signal<Count>` and `Signal<Cursor>` do not merge. Reusing one payload type does not create two independently identified signals.
- Resolved lexical names, helper calls and higher-order rows determine dependencies. Source spelling alone is insufficient.
- Runtime selection conservatively includes every possible target and reports that widening.
- An unresolved open row is an unknown dependency remainder, never an empty set.
- Invalid or unresolved source returns diagnostics and MUST NOT publish a complete-looking empty dependency set.

`[STAGE-SIGNALS-REBUILD]` A reactive consumer invalidates computations whose may-read sets contain a changed signal. Conservative widening may cause extra work; missing a possible dependency is a correctness defect. Dependency analysis alone does not implement scheduling, change propagation or a UI runtime.

```osprey
signalDependencies(work: fn() -> T) -> List<string>
signalSnapshot(work: fn() -> T) -> { dependencies: List<string>, revision: int, value: T }
signalRefresh(cached: { dependencies: List<string>, revision: int, value: T }, changed: List<string>, work: fn() -> T) -> { dependencies: List<string>, revision: int, value: T }
```

`[STAGE-SIGNALS-CACHE]` `signalDependencies(work)` supplies the sorted may-read identities without invoking the callback; `signalSnapshot(work)` invokes it once and returns an immutable `{ dependencies, value, revision }` snapshot, starting at revision 1. That structural record is spelled `SignalSnapshot<T>` in a signature, so a helper that builds or forwards a snapshot can be annotated; a record literal with the same three fields is a `SignalSnapshot<T>`, and a nominal record type is not. `signalRefresh(cached, changed, work)` rebuilds once when a dependency changed, its may-read set differs, or dependencies or changes contain `<unknown>`; otherwise it retains the existing snapshot without invoking `work`. A rebuild replaces the value and increments revision; it never mutates an older snapshot. Arguments evaluate once, left to right. Callback creation retains its ordinary effects; cached callable payloads retain their latent requirements. Updates are synchronous and callers supply all changed identities for a batch. See the [reactive signals guide](../../../src/toolchain/website/src/docs/reactive-signals.md).

`[STAGE-SIGNALS-STD]` The standard signals layer is prelude source attached on demand, so an application stops declaring its own reader and frame cache. It declares `static effect Signal<T> { read: fn() -> T }`; `type SignalFrame = SignalFrame(string, List<string>, int)` — a key, its dependencies and its revision; `KeyedSnapshot<T>`, a keyed `SignalSnapshot<T>`; and the functions `signalFrameKey`, `signalFrameDependencies`, `signalFrameRevision`, `signalFrame`, `signalRetained`, `signalRefreshKeyed`, `signalForced`, `signalRevisionOf`, `signalChanges`, `signalFramesJson` and `signalFramesFromJson`. `signalRetained(frames, key, placeholder) -> SignalSnapshot<T>` is the snapshot to refresh for a key: an unseen or forced key carries the `<unknown>` dependency set and therefore rebuilds, and the placeholder value is never reused unless nothing the region read changed. `signalRefreshKeyed(frames, key, changed, placeholder, view) -> KeyedSnapshot<T>` refreshes one keyed region in a call; `signalForced(frames, key)` marks one key to rebuild at its next refresh; `signalRevisionOf(frames, key)` reads a key's kept revision, 0 when it has none. `signalChanges(before, after, encode, identities)` returns `identities` when `encode` renders the two stores differently, otherwise none. `signalFramesJson` always emits `[{"key": string, "dependencies": [string], "revision": int}, …]`, and `signalFramesFromJson` reads exactly that shape back — an element of any other shape is skipped, never guessed, so its key is then unseen and rebuilds. The layer attaches per the prelude's unit rule ([BUILTIN-JSON-TYPED]): only to a program that names one of its declarations, never to one that declares its own `Signal` effect or any of its data names, and always together with the `json` unit it is written against. Pinned by `src/osprey/tests/effects/staged/std_signals` in both flavors.

## Per-region backends — [STAGE-BACKEND]

`[STAGE-BACKEND]` Each region may select an interpretation suitable for its target. The same operation contract governs host and device interpretations. Backend selection cannot bypass type, row or stage checks, and a host implementation is not proof of execution on device hardware.

`[STAGE-BACKEND-CONTRACT]` A static rewrite binds each operation argument under the parameter type the operation declared where that type names none of the effect's type parameters. The residual program is therefore checked against the same callback contract the request was, under every instantiation: a callback written against `fn(float, float) -> float` keeps that type after discharge even inside a definition that is otherwise polymorphic. The reference program is GPT-2 (`src/osprey/examples/llms/gpt2`), written once against a static `Tensor<B>` effect and run by a handler over `List<float>` or a handler over `GpuBuffer<float>` with identical output; `src/osprey/tests/effects/staged/tensor_backends` pins both interpretations against oracle values in both flavors. See [AI and machine learning](https://ospreylang.dev/blog/2026-10-12-gpt2-on-the-gpu-surface/#write-the-model-once).

## Stage polymorphism — [STAGE-POLY]

`[STAGE-POLY]` A higher-order definition can be instantiated with callbacks requiring different declared effects and stages. No duplication of its source definition is required.

`[STAGE-POLY-ERASURE]` Validate both instantiations before rewriting. Static instances lose only discharged requirements; dynamic instances retain theirs. Compiler specialization may produce distinct internal definitions.

`[STAGE-POLY-PREREQ]` Independently published higher-order contracts express unknown effects through open rows. A closed-program example that works after specialization does not prove general row polymorphism.

`[STAGE-POLY-PARAMETRIC]` An unmarked value-effect contract may have both dynamic and explicitly selected static interpretations. The callback's operation requirements retain identity through higher-order calls; selection changes discharge, not the signature. A `static effect` remains a requirement for static interpretation. No implicit stage parameter or promotion is introduced.

## Multiplicity — [MULTI-AXIS]

`[MULTI-DEFERRED]` **Multishot is a non-goal.** Remove the `many` and `replayable` modifiers in every flavor. Both diagnostics name the operation. One says to remove `many`, and the other says to remove `replayable`; a declaration that has both gets both ([MULTI-DECL](#declaring-multiplicity--multi-decl)). Bare `control` is valid and means `once`. `modifier_error_is_specified_for_every_declaration` checks every combination. The rules below about `many`, reusable continuations and replay describe a possible future design. Do not implement, extend or test that design. Only `abort` and `once` are in force.

`[MULTI-AXIS]` A control operation declares how often its captured continuation may be resumed: `abort` means zero, `once` means at most one, and `many` permits repeated use. Multiplicity is an upper bound, not a promise to resume. In particular, `once` is affine, not linear.

A value arm returns the operation result and implicitly continues on normal return. A control arm returns the handler answer and may decline to resume. These meanings do not depend on whether `resume` text occurs in the arm. Dropping a continuation is legal only with correct ownership release and finalization.

`[MULTI-AXIS-STATIC]` Static value operations have no captured continuation and admit no multiplicity annotation. Their normal-return behavior is fixed by [STAGE-STATIC-TAIL].

## Declaring multiplicity — [MULTI-DECL]

`[MULTI-DECL]` The [operation grammar](#effect-declarations) permits multiplicity only on control operations, which default to `once`. A value operation's normal return supplies one answer. An operation that breaks several of these rules gets a diagnostic for each: `many`, `replayable`, `control` on an effect that is answered at compile time, a multiplicity on a value operation. They come in that order, so that a program always prints the same text. In the deferred design, `replayable` on a value or control operation would permit replay of that operation by an enclosing continuation.

`[MULTI-DECL-ABORT-RESULT]` A `control abort` operation accepts any payload type and requires a [`never` result](0004-TypeSystem.md#the-never-type--type-never-bottom). Any other result is a compile error naming the operation and its declared result type. The call has no returning edge. For example, `effect Refuse { control abort refuse: fn(string) -> int }` is rejected. `abort_result_rule_covers_every_modifier_and_result` checks it.

## Handler obligations — [MULTI-HANDLE]

`[MULTI-HANDLE]` The checker enforces each continuation's permitted uses, accounting for branches, recursion, aliases and higher-order callbacks. Absence of loop syntax does not imply absence of repetition. Runtime consumed-continuation checks remain defense against invalid execution, not permission to accept a statically invalid use.

`[MULTI-HANDLE-ABORT]` An `abort` arm MUST NOT resume. Its answer completes the handler region after required cleanup.

An abort is also a non-failure early exit; the return clause answers normal completion:

```osprey
effect Found { control abort hit: fn(int) -> never }

fn firstPositive(first, second) = {
    handle Found {
        hit item => Some { value: item }
        return _ => None
    }
    if first > 0 {
        perform Found.hit(first)
    } else if second > 0 {
        perform Found.hit(second)
    } else { 0 }
}

print("${firstPositive(4, 6)}, ${firstPositive(0, 6)}, ${firstPositive(0, 0)}")
// Some { value: 4 }, Some { value: 6 }, None
```

`[MULTI-HANDLE-ABORT-MODE]` The operation declaration determines its arm mode as specified in [Effect declarations](#effect-declarations). Unreachable branches cannot change an arm from value interpretation to continuation control.

`[MULTI-HANDLE-ONCE]` A `once` arm may resume at most once on each execution path. Abandonment releases its captured resources.

`[MULTI-HANDLE-MANY]` Each resume of a `many` continuation starts from the same captured remainder and returns that branch's handler answer. It does not rerun work performed before capture. The runtime must preserve the captured environment and handler scope independently for each branch.

`[MULTI-HANDLE-MANY-ABORT]` An abort never returns, so it is replayable and fallible arithmetic is legal inside a `many` region. Every abort handler inside the region, `try` included, is reinstalled per resumption with a fresh instance, so each branch gets its own `Result`. An abort handled outside the `many` handler leaves through `resume`, ends every branch and drops each unfinished continuation with its cleanup.

`[MULTI-HANDLE-MANY-FINALLY]` A `many` request inside a `finally` region answered by a handler outside it is a compile error: the region would release once per resumption. A `many` handler wholly inside the region is allowed. `many` does not compile under `--memory=ownership`, and no multishot continuation spans a fiber.

`[MULTI-HANDLE-MANY-EXAMPLES]` A `try` inside the captured region gives each branch its own `Result`:

```osprey
effect Choose { control many pick: fn() -> bool }

fn divisor() = if perform Choose.pick() { 0 } else { 2 }

fn both() = {
    handle Choose { pick => listConcat(resume(true), resume(false)) }
    [try intDiv(10, divisor())]
}
// [Error { message: { kind: DivideByZero } }, Success { value: 5 }]
```

A `try` outside the `many` handler ends every branch at the first fault, which leaves through `resume`:

```osprey
fn outer() = try {
    handle Choose { pick => wrapAdd(wrapMul(resume(true), 100), resume(false)) }
    intDiv(10, divisor())
}
// Error { message: { kind: DivideByZero } }; resume(false) never runs
```

A `many` request answered outside a `finally` region is rejected; a `many` handler inside it cleans up once:

```osprey
effect Res { release: fn() -> Unit }
effect Guard { open: fn() -> Unit }

fn spanning() = {
    handle Guard {
        open => {}
        finally => perform Res.release()
    }
    if perform Choose.pick() { 1 } else { 2 }   // compile error: Choose is answered outside the region
}

fn inside() = {
    handle Guard {
        open => {}
        finally => perform Res.release()
    }
    perform Guard.open()
    {
        handle Choose { pick => wrapAdd(resume(true), resume(false)) }
        if perform Choose.pick() { 1 } else { 2 }   // 3, and Res.release runs once
    }
}
```

`resume` is second-class. Returning `fn(x) => resume(x)` from the arm is a compile error. The existing checked addition helper also lets each resumption return its own result:

```osprey
fn amounts() = {
    handle Choose { pick => listConcat(resume(true), resume(false)) }
    let cents = if perform Choose.pick() { 9223372036854775807 } else { 499 }
    [checkedAdd(cents, 1)]
}
```

The [archived examples](../../../src/toolchain/benchmarks/proof/error-model/probes/probe_many_accepted.osp) document the possible multishot design.

## Replayability — [MULTI-REPLAY]

`[MULTI-REPLAY]` `replayable` promises that repeated execution with the same arguments and handler context is acceptable. It is a semantic promise about the operation, not a conclusion from its name or body size.

`[MULTI-REPLAY-CHECK]` A reusable continuation may be invoked more than once only when its replayed computation and reachable captures permit it. Non-replayable external actions such as charging a card or sending a message cannot be duplicated implicitly. A diagnostic names the responsible operation or captured resource. Sibling operations of the handled effect are not exempt merely because they share an effect name; only the arm's own operation is, since its perform is the choice point the continuation re-enters.

`[MULTI-REPLAY-COARSE]` A compiler may use a conservative whole-region row when it cannot isolate the continuation suffix, and must explain that approximation. It MUST NOT accept an unsafe replay because an operation was erased or hidden behind a helper. Moving non-replayable work outside the captured region is a valid way to make the intended boundary explicit.

`[MULTI-REPLAY-STATE]` Branches MUST NOT implicitly share mutable cells that were assumed isolated. Immutable state may be threaded through results. A handler implementing a `replayable` operation must establish the promised semantics from its operations and captures. Immutable captured values and explicitly threaded immutable branch state are the baseline; a mutable or external resource requires a checked replay-capable abstraction with specified share/snapshot behavior. An annotation alone cannot turn an arbitrary captured cell into such a resource. Static origin alone does not prove arbitrary captured state replayable. Discharge preserves this evidence even when state access becomes ordinary residual code and the original operation no longer appears in its row.

`[MULTI-REPLAY-FIBER]` A continuation stays within its fiber. Cross-fiber use is a compile error at the originating operation ([ERR-FIBER](0011-LightweightFibersAndConcurrency.md#fibers-and-c-callbacks-err-fiber)).

## Cost model — [MULTI-COST]

`[MULTI-COST]` Static interpretation eliminates handler dispatch; value interpretation needs no captured continuation; abort needs only non-local transfer and exact-once cleanup (no continuation capture, portable to every target under [ERR-MODEL-SEVEN](../../plans/safety/error-model.md): a never-resumed continuation computes what direct early exit does); once needs a second-class affine continuation; many needs reusable branch state. CPS, persistent frames and safe stack segments are permitted implementation choices for `once`. A future `many` continuation would need a representation every target runs, with no machine-stack copying. One-shot limits uses of a captured continuation, not the number of runtime switches. No representation implies a universal performance advantage.

`[MULTI-COST-ABORT]` Dropping a continuation runs the finalizers of abandoned regions in nesting order and releases every owned operand. The rule applies to early exit, cancellation and abort. A successful resume transfers ownership appropriately; it must not make finalizers run twice. [EFFECTS-FINALIZATION] owns lifetime and ordering; [CANCEL-FINALLY](0036-StructuredConcurrency.md#finalizers--cancel-finally) owns cancellation shielding.

## Effect trace — [MULTI-TRACE]

`[MULTI-TRACE]` A trace records the resolved perform site, actual runtime handler instance and resumption branch. The handler implementation may be selected dynamically. Reusable continuations produce a branching logical trace; physical stack frames alone need not describe it. Static-dispatched operations have no runtime trace entry. Debugger and language-server views preserve source attribution and distinguish possible static handlers from the actual runtime selection.

## Relation to stage — [MULTI-STAGE]

`[MULTI-STAGE]` Stage and multiplicity are distinct. A dynamic value interpretation meeting static coverage and purity obligations may receive a conversion suggestion, but the compiler MUST NOT silently change its stage or interpretation selection.

`[MULTI-STAGE-POLY]` A row-polymorphic helper carries the instantiated operation contracts, including multiplicity, without duplicating the helper's definition. Dynamic multiplicity survives validation; it is not erased to make a program type-check.

`[MULTI-STAGE-TURN]` A reusable continuation retains logical handler ownership across its branches. Runtime serialization must permit nested resumption and cannot hold a non-reentrant physical lock while executing a branch that calls the same handler. Structured-concurrency rules govern ownership transfer and scheduling; cloneability is checked separately.

## Contracts on operations — [EFFECTS-CONTRACTS]

An effect operation can carry a contract written as comment lines above it. The effect system itself does not read them: a type discipline does ([TYPES-DISCIPLINE-PROTOCOL](0050-TypeDisciplines.md)), and the rules are [VERIFY-EFFECTS](0058-ContractsAndVerifiedCode.md#6-contracts-on-algebraic-effects-handlers-and-concurrent-protocols-verify-effects).

```osprey-ml
export effect Ledger
    // @ensures result in 0..100
    withdraw : int => int
```

- A performer passes arguments that meet `@requires` and may rely on `@ensures` for the value `perform` returns.
- A handler arm may rely on `@requires` for its parameters and must keep `@ensures` in whatever answers the performer: the arm's own value, or the argument of each `resume`. An arm of a `control abort` operation answers the whole region ([MULTI-DECL]), so `@ensures` does not hold it.
- A discipline that promises a result for an exported effect guards it: only a module checked by that discipline may install a handler for it, `handle E as cap` included ([VERIFY-EFFECTS-ANYWHERE](0058-ContractsAndVerifiedCode.md), [TYPES-DISCIPLINE-PROTOCOL-GUARD](0050-TypeDisciplines.md)). Performing a guarded effect is unrestricted.

The reference implementation is the interval discipline `bounded` (`src/osprey/packages/bounded/`, round trip in `bounded_effects_roundtrip/`).

## Compatibility — [STAGE-COMPAT]

`[STAGE-COMPAT]` Omitting `static` selects dynamic staging. It does not weaken operation typing or select arm mode. Programs relying on accidental name capture or unchecked erased contracts are rejected or corrected with source-located diagnostics.

`[MULTI-COMPAT]` Legacy mode inference from `resume` occurrence is removed. Migration makes the intended mode explicit and preserves valid behavior. A historical wrong-answer golden is replaced only with a documented contract and an independent reproducer. Multiplicity defaults cannot silently reinterpret an arm.

## Falsification gates — [STAGE-FALSIFY]

`[STAGE-FALSIFY]` Acceptance requires both-flavor tests for static/dynamic observational equivalence, shadowed captures and helpers, once-only ordered argument evaluation, wrong used/unused arm contracts, generic instances, cross-module resolution, nested regions, kernel residual effects, dependency-report precision and absence of static dispatch in IR. Shared higher-order code must work with both static and dynamic callbacks.

`[MULTI-FALSIFY]` Tests cover rejection of `control many` and `replayable` in every flavor, acceptance of bare `control`, `control once` and `control abort`, rejection of escaping `resume` and second resumption, and exact-once finalization on each backend. Multishot replay and multi-branch gates remain deferred under [MULTI-DEFERRED](#multiplicity--multi-axis).

## Error-model gap resolutions — [ERR-MODEL-GAPS]

Six rules closed the gaps in the signed error model. Code and tests cite these IDs.

| ID | Rule |
| --- | --- |
| `[ERR-MODEL-GAPS-PATTERN]` | Where a `match` arm names a `Result` constructor, an arm that covers a reachable failure without naming it is the `implicit-failure` warning. The same holds for the named cases of a closed union inside an `Error` payload. A wildcard-only match leaves the requirement inactive ([ERR-MATCH](0007-PatternMatching.md#handling-a-failure--err-match)). |
| `[ERR-MODEL-GAPS-FINALLY]` | `try { body } finally { cleanup }` (Default) and the indented `try` / `finally` blocks (ML) desugar to the sealed `Arith` handler with its `finally` clause. |
| `[ERR-MODEL-GAPS-EXTERN]` | Default and ML `extern … ![]` and Python `@extern` with `@requires()` declare termination. Omitting the row propagates `div` through callers. |
| `[ERR-MODEL-GAPS-CLOCK]` | A timed spawn evaluates its budget once in the caller, stores a saturated monotonic cutoff and returns `Result<T, DeadlineExceeded>` through ordinary `await`. |
| `[ERR-MODEL-GAPS-DAEMON]` | Only the optional `main(daemon: DaemonToken)` receives the opaque token for `spawnDaemon(token) e`, and its `await` answers `T`. No token can be made outside `main`. |
| `[ERR-MODEL-GAPS-GPU]` | The GPU combinators handle the kernel's `Arith` and return `Result<_, ArithFault> ! GpuBackend`, with the same lowest-index `ArithFault` kind on host and device. |

## References — [STAGE-RESEARCH]

- Exception operations discard the continuation, and a handler's return clause answers normal completion. [Plotkin and Pretnar, *Handling Algebraic Effects*, LMCS 2013](https://arxiv.org/abs/1312.1399).
- Evidence passing for dispatch to the active handler. [Xie and Leijen, *Generalized Evidence Passing for Effect Handlers*, ICFP 2021](https://doi.org/10.1145/3473576).
- [Koka handbook: effect handlers](https://koka-lang.github.io/koka/doc/book.html#sec-handlers): operation modes, handler abstraction, masking, reusable resumptions and finalization.
- A one-line effect with one operation, and a one-line handler for it. [Koka](https://koka-lang.github.io/koka/doc/book.html#sec-handlers).
- Defaults for effects. [Flix](https://doc.flix.dev/default-handlers.html) installs a default handler around `main` and each test. In Eff a resource prescribes the default behaviour of an instance's operations, and a default that performs an operation is a runtime error ([Bauer and Pretnar, *Programming with Algebraic Effects and Handlers*, §2.3](https://arxiv.org/abs/1203.1539)).
- [OCaml Effect.Deep](https://ocaml.org/manual/5.3/api/Effect.Deep.html): typed handlers and affine continuations.
- [Effekt handlers](https://effekt-lang.org/docs/concepts/effect-handlers): scoped capability interpretation.
- [MLIR dialect conversion](https://mlir.llvm.org/docs/DialectConversion/): typed lowering and residual legality.
- [WebAssembly stack switching](https://github.com/WebAssembly/stack-switching): platform continuation support, distinct from compiler transformations.
