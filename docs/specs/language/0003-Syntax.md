# Syntax

This chapter uses Default spelling unless it shows an ML equivalent. Detailed
semantics live in the linked chapters.

## Flavors

Default (`.osp`) uses braces, `fn`, and parenthesized calls. ML (`.ospml`) uses layout, whitespace application, and currying by default. Python ([0041](0041-PythonFlavorSyntax.md)), TypeScript ([0054](0054-TypeScriptFlavorSyntax.md)) and Dart ([0057](0057-DartFlavorSyntax.md)) lower to the same `osprey_ast::Program` before semantic analysis.

Shared AST does not mean every surface form exists in every flavor. Default has
`if` and structural ternary spellings that ML omits. The
surface/core contract is [FLAVOR-BOUNDARY](0023-LanguageFlavors.md); complete ML
grammar is in [ML Flavor Syntax](0024-MLFlavorSyntax.md). Multi-file and
cross-flavor project limits are specified in
[Modules and Namespaces](0025-ModulesAndNamespaces.md).

## Program Structure

A file contains declarations and expression statements. Declarations include
bindings, functions, externs, types, effects, imports,
namespaces, modules, and module signatures. Module and import forms are
specified in [Modules and Namespaces](0025-ModulesAndNamespaces.md); effect
forms are specified in [Algebraic Effects](0017-AlgebraicEffects.md).

## Bindings

Default uses `let` for an immutable binding and `mut` for a **mutable cell**.
Reassignment uses `=` and is rejected for an immutable or undeclared name.

`mut` is **not** a general-purpose imperative variable. Osprey is
expression-oriented and immutable-first; a `mut` binding exists only to back
**handler-owned state for algebraic effects** — a cell an effect handler reads
and writes as it interprets operations
([EFFECTS-HANDLER-STATE](0017-AlgebraicEffects.md#handler-owned-state)). The
checker therefore permits reassignment only in an effect handler arm. A free
procedural `x = x + 1` in ordinary statement position is a type error.

```osprey
effect Counter { tick: fn() -> int }
fn run() = perform Counter.tick()

let name = "Alice"

// Only the handler arm changes the cell.
mut count = 0
let counter = handler Counter {
    tick => {
        count = checkedAdd(count, 1) ?: count
        count
    }
}
let total = counter(run)
print(total)
```

ML omits `let`; its reassignment operator is `:=` and follows the same rule.

```osprey-ml
effect Counter
    tick : Unit => int
run () = perform Counter.tick ()

name = "Alice"

mut count = 0
counter = handler Counter
    tick =>
        count := checkedAdd count 1 ?: count
        count
total = counter run
print total
```

Both examples print `1`. The mutable cell may be declared in an enclosing lexical scope so the handler can capture it, but every assignment must occur in an arm that interprets an effect operation. The handled computation is client code, not a handler arm, and does not gain mutation authority.

A binding may include a type annotation after `:`. The annotation constrains
inference; it is not required when inference already fixes the type.

A binding written at file scope is a declaration: its initializer runs where it
is written, before the program entry, and a function declared below it may read
it. The storage, ordering and rejection rules are
[MODULES-FILE-SCOPE-BINDING](0025-ModulesAndNamespaces.md#file-scope-bindings-modules-file-scope-binding).

## Function Declarations

```ebnf
function ::= "fn" identifier typeParameters? "(" parameters? ")"
             ("->" type)? effectSet? ("=" expression | block)
parameter ::= (identifier | "_") (":" type)?
```

Default functions have flat parameter lists. Calls are described in
[Function Calls](0005-FunctionCalls.md).

```osprey
fn double(x) = x * 2
fn add(x, y) = x + y
fn getValue() = 42
```

### Ignored parameters [PARAM-WILDCARD]

`_` declares a parameter the body cannot reference. Lowering gives each `_` a
distinct unspellable internal name, so repeated ignored parameters do not
collide.

```osprey
let count = range(0, 10) |> fold(0, |acc, _| => acc + 1)
```

A named function can use `_` only where its caller supplies arguments
positionally; there is no source name for a named argument to target.

## Extern Declarations

An extern declares a C-ABI symbol and has no body. Parameter types are required;
an omitted return type means `Unit`.

```ebnf
extern ::= "extern" "fn" identifier "(" externParameters? ")" ("->" type)? ("!" "[" "]")?
```

```osprey
extern fn sqlite3_open(filename: string, ppDb: Ptr) -> int
extern fn sqrtf(x: float32) -> float32 ![]
```

Supported ABI types, totality (`![]`), callbacks, linking, and the memory-safety boundary are in
[Foreign Function Interface](../compiler/0019-ForeignFunctionInterface.md#callbacks-and-effects-ffi-callbacks).

## Type Declarations

A type declaration defines a record, a union, or a type alias. Unions may have nullary variants, named-field payloads, or positional payloads.

```osprey
type Point = { x: int, y: int }
type Shape = Circle { radius: int } | Rectangle { width: int, height: int }
type Color = Red | Green | Blue
```

Type parameters and variance are defined in
[Type System](0004-TypeSystem.md#generics-and-variance).

The `Shape` union declared above has this shape:

```typediagram
union Shape {
  Circle { radius: Int }
  Rectangle { width: Int, height: Int }
}
```

### Positional variants [TYPE-UNION-POSITIONAL]

A positional payload is declared, constructed, and matched in slot order:

```osprey
type Tree = Leaf | Node(Tree, Tree)
let tree = Node(Node(Leaf, Leaf), Leaf)

fn size(tree) = match tree {
    Leaf          => 1
    Node(left, _) => 1 + size(left)
}
```

Positional constructors require every slot and do not partially apply. Their
slots have no source field names, so named arguments and field access cannot
target them. Each pattern slot is itself a pattern, nested to any depth
([PATTERN-NESTED](0007-PatternMatching.md#nested-patterns--pattern-nested)):
`Node(Node(left, _), Leaf)`.

## Records

Construction supplies every declared field by name. Construction-site field
order does not change which value is assigned to each field.

```osprey
type Person = { name: string, age: int }
let person = Person { age: 25, name: "Alice" }
let older = person { age: 26 }
```

Records are immutable; `record { field: value }` creates a modified copy.
Field typing is specified in [Type System](0004-TypeSystem.md). The parsed
`where` validation suffix is rejected during type checking.

## Expressions

Default supports literals, names, calls, lambdas, blocks, field access,
indexing, pipes, arithmetic and boolean operators, matches, ternaries, effects,
and concurrency expressions.

The relevant precedence, highest to lowest, is:

1. Postfix call, field access, and indexing
2. Pipe `|>`

A postfix `(` must appear on the SAME LINE as its callee, with horizontal space
allowed: `f(x)` and `f (x)` are the same call. A postfix `[` is stricter — it
must follow its target with no whitespace at all, so `xs[0]` is an index while
`xs [0]` is not. In both cases an opener that begins the next line is not
postfix: it starts a new expression, or the next match arm's pattern. This is
what lets an arm body be followed by a tuple arm `(a, b) => …` or a list arm
`[h, ...t] => …` without the body swallowing it
([PATTERN-TUPLE](0007-PatternMatching.md#tuple-patterns--pattern-tuple),
[TYPE-LIST-PATTERNS](0004-TypeSystem.md#patterns--type-list-patterns)).

The two rules differ because the source they have to keep working differs.
Forbidding the space before `(` outright rejects `print(id (1))`, which has
always been valid. Allowing it before `[` breaks the other direction: list-arm
matches are written on a single line —

```osprey
fn sumL(xs) = match xs { [] => 0  [head, ...tail] => add(head, sumL(tail)) }
```

— where a same-line `[` would read `0  [head` as an index. Tuple-pattern arms
have no equivalent single-line usage, so `(` can afford the looser rule and `[`
cannot. `xs [0]` is rejected: [LEX-STATEMENT-BREAK](0002-LexicalStructure.md#the-rule-lex-statement-break) prevents the bracketed value from becoming a second statement on the same line. Write `xs[0]` to index. The parser test `an_index_bracket_must_touch_its_target_unlike_a_call` pins both this rejection and the valid single-line list-arm match.
3. Unary `!`, `-`, `+`
4. Multiplicative `*`, `/`, `%`
5. Additive `+`, `-`
6. Comparison `==`, `!=`, `<`, `>`, `<=`, `>=`
7. Logical AND `&&`
8. Logical OR `||`
9. Prefix `try` (`try e`, `try { ... }`, `try { ... } finally { ... }`) — covers arithmetic, comparison and logical operators, desugared to the sealed `Arith` handler (and its `finally` clause when written, [ARITH-CHECKED](0037-ArithmeticEffects.md#try--arith-checked)); `try a + b == c` parses as `try ((a + b) == c)`, comparing two `Result`s uses `structuralEquals`, and using `try` as an operand takes parentheses (`x + (try y ?: 0)`). Precedence, `try … finally` cleanup and Result comparison are proved in [`TrySurfaceProofs.lean`](../../research/error-model-evidence/TrySurfaceProofs.lean) (`A_limit_accepted`, `B_limit_rejected`, `precedence_dispute_never_runs_wrong`), [`TryFinallyProofs.lean`](../../research/error-model-evidence/TryFinallyProofs.lean) (`cleanup_exactly_once`, `cleanup_runs_last`), and [`SpecConsistencyProofs.lean`](../../research/error-model-evidence/SpecConsistencyProofs.lean) (`eq_rejects_result`, `seqRes_sound`)
10. Ternary `? :` and Result default `?:`, both right-associative

`?:` supplies a lazy fallback for a `Result`, desugaring to `match r { Success { value } => value; Failure { error: _ } => fallback }` ([ERR-DROP](0007-PatternMatching.md#dropping-a-failure-on-purpose--err-drop)). `try a / b ?: 0` parses as `(try (a / b)) ?: 0`; bare arithmetic never appears on the left of `?:` without `try`.

`x |> f(a)` lowers to `f(x, a)`. The two Default lambda spellings lower to
`Expr::Lambda`:

```osprey
let one = |x| => x + 1
let zero = fn() => 0
```

The pipe-delimited form requires at least one parameter because `||` is the
logical-OR token.

### Scoped calls [SYNTAX-WITH]

`with f(a, b) { body }` is `f(a, b, fn() => { body })`, and `with h { body }`
is `h(fn() => { body })`. `with f(a) as x { body }` passes `fn(x) => { body }`.
`with` is a keyword only where an expression starts and a callee follows it, so
`with` stays usable as a name elsewhere. The parser rewrites the form to the explicit call, so
argument order, capture, typing, effects and failures are exactly the call's.
The callee decides whether and how often the body runs. It runs the body
under a handler it installs, or around a resource it acquires:

```osprey
with breaker(policy) {
    resilientCall(classifyGet, fn(ms) => getWithin(client, "/users", ms))
}
```

ML writes `with breaker policy` followed by an indented block. Python writes
`with breaker(policy):` ([FLAVOR-PYTHON-EFFECT](0041-PythonFlavorSyntax.md#effect-declarations--flavor-python-effect)).

### Call-site type arguments [SYNTAX-TYPE-ARGUMENTS]

A call may carry an explicit type-argument list between the callee and its
arguments. The list is recognised only when the `<` immediately follows the
callee name and the matching `>` immediately precedes the argument list, which
is what keeps `<` the comparison operator everywhere else.

```ebnf
call          ::= callee typeArguments? "(" arguments? ")"
typeArguments ::= "<" typeList ">"
```

```osprey
fn identity<T>(x: T) -> T = x
print("${identity<int>(5)}")
```

The meaning — positional binding against the declaration's binders, the arity
contract, and the rejection of variance markers — is
[TYPE-GENERICS-APPLY](0004-TypeSystem.md#generics-and-variance). The ML spelling
is [FLAVOR-ML-GENERICS](0024-MLFlavorSyntax.md#generics-flavor-ml-generics).

## Indexing

Postfix indexing on lists, maps, and strings returns a `Result` ([ERR-RESULT](0004-TypeSystem.md#resultt-e--err-result)): `Result<T, IndexOutOfBounds>` for lists ([BUILTIN-LIST-GET](../runtime/0012-Built-InFunctions.md#listgetlist-listt-index-int---resultt-indexoutofbounds--builtin-list-get)), `Result<V, string>` for maps, and `Result<string, string>` for strings (proved in [`DocAuditProofs.lean`](../../research/error-model-evidence/DocAuditProofs.lean) `list_index_is_structured_string_and_map_are_text`).

```osprey
match values[0] {
    Success { value } => print(value)
    Failure { error } => print("no element ${error.index} in ${error.length}")
}
```

## Field Access

`value.field` reads a record field. A union payload must first be narrowed by a
constructor pattern. Record update uses `value { field: replacement }`.

## Match Expressions

```ebnf
match ::= "match" expression "{" arm+ "}"
arm   ::= pattern "=>" expression
```

Patterns are scalar literals, `_`, a lower-case binding, union constructors with
named or positional payloads, list patterns, structural row patterns
(`{ x, y }`, `{ x, .. }`) and tuple patterns (`(a, b)`). Pattern semantics and
exhaustive matching are defined in
[Pattern Matching](0007-PatternMatching.md).

`name: Type` is accepted as a typed binding. The backend treats it as a
catch-all binding rather than a runtime type test, so it is valid only when the
scrutinee already has that static type; runtime discrimination is a structural
pattern ([PATTERN-STRUCTURAL](0007-PatternMatching.md#structural-patterns--pattern-structural)).

## Evaluation order

Statements and positional call arguments evaluate left to right. `&&` and `||` short-circuit. A named call to a function or extern declaration reorders its arguments to that declaration's parameter order before evaluating them. A call through a function value evaluates and binds its arguments in written order, including when they carry labels. A selected callable record field uses the function-value rule; UFCS fallback uses the selected free declaration's order after its receiver. The call-site distinction is defined in [CALL-ARGUMENTS](0005-FunctionCalls.md#argument-forms-call-arguments).
