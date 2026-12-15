# Pattern Matching

`match` evaluates one scrutinee and selects an arm. Its arms must produce values
that unify to one result type. Default and ML use different delimiters but lower
to the same `Expr::Match` and `Pattern` nodes.

## Literal and binding patterns

A scalar literal compares with the scrutinee. A lower-case name binds the
scrutinee and is therefore a catch-all.

```osprey
let label = match value {
    0 => "zero"
    1 => "one"
    n => "other: ${n}"
}
```

## Binding scope — [PATTERN-BINDING-SCOPE]

Every pattern binding belongs to its own arm. It shadows an enclosing binding only while that arm is evaluated. Sibling arms and code following the match retain their original bindings, including mutable cells and function values. Nested matches restore the containing arm's bindings on exit. A closure returned from an arm retains the binding it captured there. A function-valued binder retains its complete parameter and return types, including when extracted from a union, record, Result or list. A Result join preserves its callable Success payload even when the error type remains polymorphic.

This applies equally to literal catch-all bindings, Result and union payloads, list elements and tails, structural fields and erased structural matches. The paired `src/osprey/tests/flavors/matching/matching.test` suites assert isolation between arms, restoration after nested matches, escaping captures, shadowing of mutable cells and callable payloads (including float-returning functions through Result joins) in both flavors.

### Result binder roles — [PATTERN-RESULT-BINDERS]

A Result binder's spelling never changes the constructor's payload role. A `Success` binder named `message` retains the successful value's type, including records and callable values; a `Error` binder named `value` retains the error payload ([ERR-PAYLOAD](0004-TypeSystem.md#resultt-e--err-result)). Python keyword labels select payload slots and create only their written binders, so `Success(value=message)` never creates a hidden `value` binding.

## Union patterns

A bare variant name matches that variant and binds nothing, whether or not the variant carries a payload — except `Error` under [ERR-MATCH](#handling-a-failure--err-match), where the `implicit-failure` lint asks for an explicit `error` field. A payload has two destructuring forms, and the **form written** — not how the payload was declared — decides how binders map onto slots:

- `Ctor { a, b }` binds each binder to the field of that same name, independent
  of their order in the pattern.
- `Ctor(a, b)` binds by slot: the binder in column *i* takes payload slot *i*,
  whatever it is spelled
  ([TYPE-UNION-POSITIONAL](0003-Syntax.md#positional-variants-type-union-positional)).

A named payload accepts either form, so `Some(n)` is legal beside
`Some { value }`. A positionally declared payload accepts only the second in
practice, because its slots have no spellable names.

Deciding this from the declaration instead is what let the type checker and the
code generator disagree: the checker read `Ctor(a, b)` by column while codegen
read it by name for any named payload, so a binder that named no field bound
nothing, and one that named the *wrong* field silently loaded another slot —
returning a payload pointer out of an `-> int` function.

```osprey
// Option<T> is the prelude type: Some { value: T } | None
type Tree = Leaf | Node(Tree, Tree)

let message = match option {
    Some { value } => "value=${value}"
    None           => "none"
}

let side = match tree {
    Node(left, _) => left
    Leaf          => Leaf
}
```

ML drops the payload delimiters (`Some value`, `Node left _`). It has only the
one form, and that form is the positional one — ML `Some value` is the same
constructor pattern as Default `Some(value)`, so an ML binder always takes its
column and may be renamed freely. `Success`/`Error` are the single exception:
each has one payload that binds by ROLE, not by spelling — ML `Success section`
and `Error reason` bind the success value and the error payload under the
chosen names, exactly as Default's `Success { value }` and `Error { message }`
(or the positional `Success(section)` and `Error(reason)`) do — so the binder's type is the payload's type wherever it is used, including
as the argument of a generic call.

## Wildcard patterns

`_` matches without binding:

```osprey
let category = match score {
    100 => "perfect"
    _   => "other"
}
```

## List patterns

List patterns may require an exact length or bind a remaining suffix. The rest
binder is permitted only once and only at the end
([TYPE-LIST-PATTERNS](0004-TypeSystem.md#patterns--type-list-patterns)).

```osprey
let first = match values {
    []              => 0
    [head, ...tail] => head
}
```

## Type annotation patterns

`name: Type` binds a value under the written type. Over a scrutinee whose
static type is already `Type` the arm always selects and costs nothing at run
time. Over an `any` it is a run-time type test: the arm selects a value of
exactly that type
([TYPE-ANY-REIFIED](0004-TypeSystem.md#matching-on-type--type-any-reified)),
or of every instantiation when a generic type is named without its arguments
([TYPE-ANY-FAMILY](0004-TypeSystem.md#matching-on-a-family--type-any-family)).

```osprey
let label = match person {
    p: Person => p.name
}
```

## Structural patterns — [PATTERN-STRUCTURAL]

A brace pattern matches a value's row ([TYPE-ROW](0004-TypeSystem.md#rows-and-record-type-unification--type-row))
and binds each named field. It is the runtime counterpart of structural
unification. Over an `any` it selects by field names; a type-annotated arm
selects by exact type
([TYPE-ANY-REIFIED](0004-TypeSystem.md#matching-on-type--type-any-reified))
or, with a generic type named without its arguments, by family
([TYPE-ANY-FAMILY](0004-TypeSystem.md#matching-on-a-family--type-any-family)):

```osprey
let described = match value {
    { message }     => "just=${message}"
    { code, .. }    => "coded=${code}"
    _               => "unknown"
}
```

A pattern is **closed** by default — `{ message }` selects a row of exactly
`message` — and trailing `..` opens it to any row carrying at least the named
fields. Closed-by-default is what keeps arm order from changing meaning: an open
`{ x, y }` would select a three-dimensional point and shadow a later
`{ x, y, z }` arm. The compiler rejects a `..`-opened arm that shadows a later
one rather than resolving it by order.

A binder always takes its field's own name. Nested rows
(`{ origin: { x, y }, .. }`) and `field: binder` renames do not parse — see the
status note below.

## Tuple patterns — [PATTERN-TUPLE]

A tuple pattern binds by position ([TYPE-TUPLE](0004-TypeSystem.md#tuples--type-tuple)).
Because a tuple is a row with decimal field names, it is the positional spelling
of a structural pattern, not a separate mechanism:

```osprey
match pair {
    (n, label) => "${label}=${n}"
}
```

`(x)` is grouping, not a one-element tuple. A tuple pattern is closed: its
length must match, and `..` does not apply.

Closed `{ f }` and open `{ f, .. }` arms select concrete records statically
and `any` values by their runtime row, and the tuple spelling `(a, b)`
works the same way over positional rows. A match over `any` requires its
catch-all, and the `..`-shadowing rule above is enforced. A row slot is a
pattern ([PATTERN-NESTED](#nested-patterns--pattern-nested)): `{ origin: { x, y }, .. }`
tests a nested row, `{ name: who }` renames, and `(0, label)` tests a tuple
slot. A field bound from an `any` row is itself `any`, so its slot binds,
ignores, or tests it with a literal or type-annotated pattern.

## Nested patterns — [PATTERN-NESTED]

A pattern may appear wherever a pattern slot takes a binding: a positional or named constructor argument, a `Success`/`Error` payload, a tuple component, a list element and a structural row field. Patterns nest to any depth, and every form composes with every other: literal, binding, `_`, constructor, list, tuple and row.

```osprey
type Tree = Leaf | Node(Tree, Tree)
type MathError = DivZero | Overflow { by: int }

fn leftDepth(tree) = match tree {
    Node(Node(inner, _), _) => 2 + leftDepth(inner)
    Node(Leaf, _)           => 1
    Leaf                    => 0
}

fn explain(result) = match result {
    Success { value: 0 }               => "zero"
    Success { value }                  => "got ${value}"
    Error { message: Overflow { by } } => "over by ${by}"
    Error { message: DivZero }         => "divided by zero"
}
```

```osprey-ml
type Tree = Leaf | Node Tree Tree
type MathError = DivZero | Overflow(by : int)

leftDepth tree = match tree
    Node (Node inner _) _ => 2 + leftDepth inner
    Node Leaf _           => 1
    Leaf                  => 0

explain result = match result
    Success(value = 0)              => "zero"
    Success value                   => "got ${value}"
    Error(message = Overflow by)    => "over by ${by}"
    Error(message = DivZero)        => "divided by zero"
```

ML writes a pattern as it builds the value: positional slots by juxtaposition, each a binder, `_`, a payload-free variant, a literal or a parenthesised pattern, and named fields as `Ctor(field = pattern)`, which names every slot it lists. A Default brace slot is `field` or `field: pattern`.

A nested pattern tests and binds exactly as it would as the pattern of its own `match` on that slot's value: the slot's static type is the nested scrutinee's type, a binding in it follows [PATTERN-BINDING-SCOPE](#binding-scope--pattern-binding-scope), and a name may be bound once per arm. Arms are tried in order; an arm is selected when its whole pattern matches, and no binding of a failed arm is visible.

Exhaustiveness and reachability ([TYPE-MATCH-EXHAUSTIVE](#exhaustiveness-and-unreachable-arms-type-match-exhaustive)) are decided over the nested patterns as a whole. A `match` is rejected when some value reaches no arm, and the diagnostic shows one such value as a pattern, for example `Node(Leaf, Node(_, _))`. An arm that no value can reach because earlier arms cover it is rejected as unreachable.

## Or-patterns — [PATTERN-OR]

**Status: implemented** across Default, ML, Python, TypeScript and Dart ([FLAVOR-DART-SWITCH-OR](0057-DartFlavorSyntax.md#logical-or-switch-patterns--flavor-dart-switch-or)), in the checker and on every backend. [The or-patterns and min/max plan](../../plans/language/patterns-conditionals-and-flat-binding.md) tracks the tooling still to come (formatter, editor, flavor conversion, symbolic execution). Inside an open row, the checker compares alternatives by field name. An earlier `{ kind: "s", .. }` makes the `"s"` alternative unreachable in `{ kind: "s" | "m", size, .. }`.

An or-pattern is two or more patterns separated by `|`. It matches a value when any of its alternatives does, so arms that share a body are written once.

```osprey
type Token = Digit(int) | Letter(string) | Space | Tab | Newline
type Shape = Circle { r: float } | Square { side: float } | Dot | Empty

fn kind(token) = match token {
    Space | Tab | Newline               => "blank"
    Digit(0 | 1)                        => "bit"
    Digit(_)                            => "digit"
    Letter("a" | "e" | "i" | "o" | "u") => "vowel"
    Letter(_)                           => "consonant"
}

fn size(shape) = match shape {
    Circle { r: size } | Square { side: size } => size
    Dot | Empty                                => 0.0
}
```

```osprey-ml
type Token = Digit int | Letter string | Space | Tab | Newline
type Shape = Circle(r : float) | Square(side : float) | Dot | Empty

kind token = match token
    Space | Tab | Newline                 => "blank"
    Digit (0 | 1)                         => "bit"
    Digit _                               => "digit"
    Letter ("a" | "e" | "i" | "o" | "u")  => "vowel"
    Letter _                              => "consonant"

size shape = match shape
    Circle(r = size) | Square(side = size) => size
    Dot | Empty                            => 0.0
```

**[PATTERN-OR-SYNTAX]** `|` binds more loosely than every other pattern form. An or-pattern may be a whole arm's pattern or any nested pattern ([PATTERN-NESTED](#nested-patterns--pattern-nested)): a constructor argument, a named field, a `Success` or `Error` payload, a tuple component, a list element or a row field. Inside a delimited slot its alternatives end at the next `,` or closing delimiter. ML writes a nested or-pattern in parentheses when the slot is juxtaposed, as in `Digit (0 | 1)`. A leading or trailing `|` is rejected, and so is a single alternative in parentheses used only to group. In Default, `|` after a pattern is always an alternative: the lambda form `|x| => body` starts an expression and cannot start an arm.

Each flavor uses its own spelling for the same node:

| Flavor | Spelling |
| --- | --- |
| Default | `Space \| Tab => body` |
| ML | `Space \| Tab => body` |
| Python | `case Space() \| Tab():` |
| TypeScript | Adjacent `case` labels with no statements between them: `case "space": case "tab": return body;` |
| Dart | `case Space() \|\| Tab():` ([FLAVOR-DART-SWITCH-OR](0057-DartFlavorSyntax.md#logical-or-switch-patterns--flavor-dart-switch-or)) |

TypeScript keeps rejecting fallthrough out of a case that has statements ([FLAVOR-TS-UNIONS](0054-TypeScriptFlavorSyntax.md)); only labels with nothing between them join into one or-pattern.

**[PATTERN-OR-ORDER]** Alternatives are tried left to right, and the first that matches supplies the arm's bindings. Testing an alternative has no effect other than the test, so the order is observable only through which bindings are taken.

**[PATTERN-OR-BINDINGS]** Every alternative of one or-pattern binds the same set of names, and each name has one type across all of them. The compiler rejects an alternative that omits a name another one binds, naming the variable and the alternative, and rejects a name whose types do not unify with an ordinary type error at the later binder. `_` binds nothing, so alternatives with no bindings always agree. A binding follows [PATTERN-BINDING-SCOPE](#binding-scope--pattern-binding-scope) exactly as in a plain arm. `Success { value: v } | Error { message: v }` is legal only when the Result's `T` and `E` are the same type ([PATTERN-RESULT-BINDERS](#result-binder-roles--pattern-result-binders)).

**[PATTERN-OR-TYPE]** Each alternative is typed against the scrutinee's type, or the slot's type when nested, as if it were the only pattern there. An alternative naming a variant of another union, or a literal of another type, is a type error.

**[PATTERN-OR-EXHAUSTIVE]** An or-pattern covers the union of what its alternatives cover. Exhaustiveness and reachability ([TYPE-MATCH-EXHAUSTIVE](#exhaustiveness-and-unreachable-arms-type-match-exhaustive)) treat `A | B => body` as the arms `A => body` and `B => body` in that order. An alternative no value can reach, because an earlier arm or an earlier alternative of the same pattern already covers it, is rejected as unreachable, and the diagnostic points at that alternative, not the whole arm.

**[PATTERN-OR-BODY]** The arm body is checked and compiled once. The result equals writing one arm per alternative with that body, without the duplicated code: every flavor lowers to one `Pattern::Or` node, never to copied arms. The body's effects are its own.

## Exhaustiveness and unreachable arms [TYPE-MATCH-EXHAUSTIVE]

A match over `bool`, `Result`, or a known union must cover every case.
[ERR-MATCH](#handling-a-failure--err-match) warns about catch-alls for `Result`.
Literal arms never cover a number or a
`string`, so a match over one needs a `_` or binding arm, and a match with no
arms covers nothing; the checker rejects both rather than let an unmatched value
trap at run time. A duplicate variant arm is unreachable, as is
every arm after `_` or a lower-case binding; the compiler rejects both. An
or-pattern counts as one arm per alternative
([PATTERN-OR-EXHAUSTIVE](#or-patterns--pattern-or)).

A match over `any` is never exhaustive, because its type is not known until
run time, so it always requires a catch-all
([TYPE-ANY](0004-TypeSystem.md#the-any-type--type-any)). Among structural arms,
a `..`-opened arm makes every later arm whose row extends it unreachable, and
the compiler rejects that shadowing rather than resolving it by arm order
([PATTERN-STRUCTURAL](#structural-patterns--pattern-structural)).

Matches over open scalar domains such as `int` need a catch-all when total
behavior is required, but the compiler does not prove scalar exhaustiveness.

## Result patterns

`Result<T, E>` uses the built-in `Success { value }` and `Error { message }`
variants:

```osprey
let calculation = checkedAdd(9223372036854775807, 1)

match calculation {
    Success { value }   => print("result=${value}")
    Error { message: error }   => print("error=${error}")
}
```

### Handling a failure — [ERR-MATCH]

Payloads are ordinary types. At each position where an arm names a `Result` constructor, every reachable failure should match `Error` with an explicit `error` field. A wildcard, binding, omitted field, rest pattern or or-pattern alternative that covers such a failure still compiles and runs, and the compiler reports the `implicit-failure` lint at that arm: a warning by default, and an error where a project sets `implicit-failure = "deny"` ([LINT-LEVELS](0026-DocumentationComments.md)). A failure no arm covers is always a compile error. Within a single `match`, at any payload position where a `Error` arm names a case of a closed union, every reachable case there should be named explicitly: a sibling wildcard or catch-all covering remaining cases of that closed union inside `Error` is the same lint. A wildcard remains valid when the whole payload is ignored (`Error { message: _ }`) and no sibling arm inspects cases of that union. A separate `match` on a bound payload uses ordinary exhaustiveness; the check follows structural patterns within the match and tracks no origin through bindings or calls.

```osprey
type LoadError = Arith { fault: ArithFault } | Parse { at: int }

match load(path) {
    Success { value } => value
    Error { message: Arith { fault: _ } } => 0
    Error { message: Parse { at } } => at
}
```

The check reads lowered patterns in every flavor and skips type variables. A match can bind and forward a whole `Result` without inspecting it.

When an exported `LoadError = NotFound | Parse` gains `Timeout`, an unchanged consumer is rebuilt against it:

| Consumer | Result |
| --- | --- |
| Names `NotFound` and `Parse` | Rejected, naming `Timeout` |
| Names `NotFound` beside `Error { message: _ }` in the same `match` | Accepted with an `implicit-failure` warning naming the first case the arm hides |
| Ignores the whole payload (`Error { message: _ }` alone) or matches bound `error` separately | Accepted |
| Names `NotFound`, `Parse` and `Timeout` | Accepted |

[`cross_module_exhaustiveness.sh`](../../../src/toolchain/benchmarks/proof/error-model/probes/cross_module_exhaustiveness.sh) runs each consumer against a separately compiled provider in every flavor. Kernel-checked proofs of which arms the lint flags (a theorem's "reject" is the lint's finding): [`Draft7AdversarialProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/Draft7AdversarialProofs.lean) (`rule7_value_check_rejects_iff_unwritten_failure_reachable`), [`ErrorModelKernelProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/ErrorModelKernelProofs.lean) (`result_match_rejects_catch_all_reaching_failure`, `guarded_failure_does_not_discharge_catch_all`), [`TrySurfaceProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/TrySurfaceProofs.lean) (`new_case_breaks_every_strict_match`), [`FailurePatternProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/FailurePatternProofs.lean) (`whole_failure_discard_accepted`, `partial_failure_wildcard_rejected`, `explicit_exhaustive_failure_accepted`, `adding_timeout_breaks_missing_arm`, `separate_ordinary_match_allows_wildcard`, and the activation theorems `wildcard_only_match_is_inactive`, `whole_result_forwarding_accepted`, `success_arm_activates_failure_check`, `every_named_case_activates_sibling_wildcard_rejection`), and [`DocAuditProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/DocAuditProofs.lean) (`wildcard_reaching_failure_always_rejected`, `python_and_ts_short_failure_arms_accepted`).

### Non-Result Scrutinees Auto-Wrap — [PATTERN-RESULT-AUTOWRAP]

A `Success`/`Error` pattern may be matched against a value that is not a
`Result`: the scrutinee is treated as if wrapped in `Success`, so `Success`
binds the value itself and the `Error` arm is unreachable. Both the type
checker and code generation apply this rule identically.

The `Success` arm is therefore taken **unconditionally** for a non-`Result`
scrutinee. A value's magnitude or sign MUST NOT select the arm — a negative
scalar is a `Success` payload, not an error sentinel. Under a
negative-means-error heuristic `match -1 { Success { value } => value ... }`
would take the `Error` arm and `abs(-1)` would observe `0`, silently wrong on
every negative value.

This rule governs hand-written `Success`/`Error` arms only. `?:` does **not**
inherit it: its scrutinee must be a real `Result`, and a plain value on its
left is a compile-time error
([PATTERN-RESULT-DEFAULT](#result-default---pattern-result-default)).

## Ternary Match (Syntactic Sugar)

Default has a structural form:

```ebnf
structuralTernary ::= expression "{" field ("," field)* "}" "?" expression ":" expression
```

Lowering binds each named field by direct field access and evaluates
the then expression. It does not perform a runtime pattern test and does not
evaluate the else expression; a missing field is a type error.

```osprey
let value = record { value } ? value : 0
```

ML has no structural-ternary surface.

### Result Default `?:` — [PATTERN-RESULT-DEFAULT]

For a `Result`, `result ?: fallback` yields the `Success` payload or lazily
evaluates `fallback` for `Error`.

```osprey
let safe = checkedAdd(10, 2) ?: 0
let q = try a / b ?: 0
```

`?:` is right-associative and binds below every other operator, `try` included
([Syntax](0003-Syntax.md#expressions)). It desugars to a `match` whose failure arm is `Error { message: _ }`. The same spelling is available in ML.
It is an explicit handling operation: the result of `?:` is the unwrapped
success type, and the fallback must have that same plain type.

The scrutinee must be a `Result`; `?:` is not a boolean operator and never
reinterprets a plain value as `Success`. Use the ordinary boolean ternary for a
boolean condition. This separation prevents Result handling from becoming an
implicit truthiness conversion.

### Dropping a failure on purpose — [ERR-DROP]

| Form | Meaning |
| --- | --- |
| `r ?: d` | `d` evaluates only on failure |
| `orDefault(r, d)` | same, `d` evaluated first |
| `discardError(r)` | `Option<T>` |

TypeScript spells `?:` as `unwrapOr` and Python spells it `unwrap_or`. Proved in [`TrySurfaceProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/TrySurfaceProofs.lean) (`elvis_lazy`), [`PlannedChecks.lean`](../../../src/toolchain/benchmarks/proof/error-model/compare/PlannedChecks.lean), and [`DocAuditProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/DocAuditProofs.lean) (`orDefault_keeps_success`, `orDefault_uses_default_on_failure`, `discardError_none_iff_failure`, `all_five_flavors_lower_drop_identically`).

### Boolean ternary

Default `condition ? yes : no` lowers to a boolean match:

```osprey
let status = active ? "active" : "inactive"
```

ML writes the equivalent `match` directly.

## if / else (Syntactic Sugar) [GRAMMAR-IF-ELSE]

Default also provides a boolean `if` expression. `else` is mandatory, and each
branch is a block expression (so it may declare `let` or `use` bindings before
its value, like a `match` arm). `else if` nests another `if` in the false
branch.

```osprey
fn tier(score) = if score >= 2000 { Epic } else if score >= 500 { Solid } else { Starter }
```

Lowering produces nested two-arm boolean matches; no `if` node reaches type
checking or code generation. ML provides its own `if` expression ([FLAVOR-ML-IF](0024-MLFlavorSyntax.md#conditionals)).
