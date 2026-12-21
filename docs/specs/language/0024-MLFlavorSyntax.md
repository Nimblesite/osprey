# ML Flavor Syntax

The ML flavor is Osprey's layout-based source syntax. Indentation delimits
blocks, whitespace applies curried functions, and all forms lower to the shared
`osprey_ast::Program` described by
[Language Flavors](0023-LanguageFlavors.md).

Select ML with `--flavor ml`, a `.ospml` extension, or a leading
`// osprey: flavor=ml` marker.

## Mathematical notation [FLAVOR-ML-MATH-NOTATION]

Native DSP source should preserve the grouping and precision of the published formula. The synth migration exposed the following gaps. These are proposed language and tooling requirements. The [implementation checklist](../../plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#native-osprey-formulas-math-code-native-notation) records examples and acceptance checks.

| Construct | Required behavior |
| --- | --- |
| Conditional expression | A chain of scalar cases uses `if … => … else if … => … else …` ([FLAVOR-ML-IF](#conditionals)). Evaluate only the chosen branch and lower the expression to the existing Boolean match. |
| IEEE division | Provide infix notation for the existing `floatDiv` operation so a ratio can be read in operand order inside a larger equation. Preserve signed zero, infinity and NaN behavior and the distinct effect contract of checked division. |
| Powers | Express exponentiation in infix form with documented associativity and precedence relative to unary minus. Preserve the numeric operation used by the source formula. |
| Small constants | Accept decimal scientific notation such as `1e-9` and `1e-18`. Decimal-point and scientific notation for the same value must produce the same binary64 bits. |
| Unary negation | When native prefix negation preserves the original floating-point behavior, keep `-x` in the source and formatter output. |

## Layout Model

`[FLAVOR-ML-LAYOUT]` The lexer derives `Indent`, `Dedent`, and `Newline` tokens
from an indentation stack. A line indented under a header continues its block;
a line at a lower column closes blocks until its indentation matches. Blank and
comment-only lines do not affect layout. Parentheses and brackets suppress
layout tokens until their matching delimiter.

`[FLAVOR-ML-MATCH-IN-BRACKETS]` So a `match` whose arms sit on their own lines
inside `(`, `[` or `{`, such as a lambda body passed as an argument, cannot be
read. It is refused with one diagnostic at the `match` that says to move it into
a named function or out of the brackets, and parsing resumes at the closing
bracket.

The implementation is in `src/toolchain/crates/osprey-syntax/src/ml/lexer.rs` and
`parser.rs`. Every token carries a source position.

## Comments

`[FLAVOR-ML-COMMENTS]` ML accepts:

- `//` line comments;
- nested `(* ... *)` block comments; and
- `(** ... *)` documentation comments attached to the following declaration.

An unterminated block comment is a syntax error. Empty and all-star block
comments are ordinary comments, not documentation.

## Bindings and Mutation

`[FLAVOR-ML-BIND]` `name = expression` introduces an immutable binding.
A binding's name is an identifier, never a keyword: `send (envelope, event) = …`
is rejected at the declaration with
``"`send` is a reserved word, so it cannot name a binding. Choose another name."``,
because the line would otherwise parse as a `send` expression
([FLAVOR-ML-CONCURRENCY](#fibers-and-channels)) and fail at unrelated call
sites instead. A `mut` cell named by a keyword (`mut state = 0`, inside a
function or at file scope) gets the same single diagnostic at the name.
A keyword written as a record field, a type name, an effect name or a parenthesised
parameter is reported once
at the word as
``"`state` is a reserved word, so it cannot be a name here. Choose another name."``,
and the rest of the declaration is read as if the word were that name.
`mut name = expression` introduces a **mutable cell**, and `name := expression`
assigns to it. As in the Default flavor ([Bindings](0003-Syntax.md#bindings)),
`mut` is **not** a general imperative variable: a `mut` cell exists to back
**handler-owned state for algebraic effects**
([EFFECTS-HANDLER-STATE](0017-AlgebraicEffects.md#handler-owned-state)), mutated
*through* an effect handler rather than by free procedural `:=` reassignment.
The checker rejects every `:=` outside an effect handler arm.

```osprey-ml
answer = 42

mut requests = 0
counter = handler Counter
    tick => requests := wrapAdd (requests, 1)
total = counter run
```

These lower to `Stmt::Let { mutable: false }`,
`Stmt::Let { mutable: true }`, and `Stmt::Assignment` respectively. Assignment
to an immutable binding is a type error.
Assignment to a mutable binding is also a type error unless it occurs in an
effect handler arm; the handled computation remains ordinary client code.

## Functions and Currying

`[FLAVOR-ML-FN]` A signature precedes its binding. Function arrows associate to the right. Arithmetic follows [Arithmetic Effects](0037-ArithmeticEffects.md); `try e` handles sealed `Arith` and binds above `?:` and below every other binary operator (`try intDiv (a, b) ?: 0`), and indented `try` / `finally` blocks desugar to the sealed `Arith` handler with its `finally` clause ([ARITH-CHECKED](0037-ArithmeticEffects.md#try--arith-checked); proved in [`TrySurfaceProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/TrySurfaceProofs.lean), [`TryFinallyProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/TryFinallyProofs.lean), [`GapResolutionProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/GapResolutionProofs.lean) `default_and_ml_try_finally_lower_identically`, and [`DocAuditProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/DocAuditProofs.lean) `all_five_flavors_lower_try_identically`). Handler forms follow [Algebraic Effects](0017-AlgebraicEffects.md).

```osprey-ml
inc : int -> int
inc x = x + 1

add : int -> int -> int
add x y = x + y
```

`[FLAVOR-ML-CURRY]` Whitespace parameters curry. `add x y = body` lowers to a
one-parameter `Stmt::Function` whose body is a one-parameter `Expr::Lambda`.
`add 1 2` lowers to nested one-argument calls. `add 1` therefore returns the
remaining function.

Currying never drops an effect. A full or partial application performs the
body's operations once its last argument arrives, at every arity and through
both value and resuming handlers
([#184](https://github.com/Nimblesite/osprey/issues/184) is fixed; the
`curried_effects` CLI test pins arities one to five under every memory mode).

A declared effect row bounds the full application, not the construction of the
intermediate closures. Here `!Log` must admit the `perform` in the innermost
body, even though `tagged "id"` alone performs nothing; a row without `Log` is
rejected. The same rule covers a Default function whose body is a closure
literal ([EFFECTS-ROW-POLY](0017-AlgebraicEffects.md#effectful-function-types-effects-row-poly)).

```osprey-ml
effect Log
    note : string => Unit

tagged : string -> string -> string !Log
tagged prefix text =
    perform Log.note text
    prefix + text
```

Parenthesised comma-separated parameters are explicitly flat:

```osprey-ml
add : (int, int) -> int
add (x, y) = x + y

sum = add (10, 20)
```

The flat binding lowers to one two-parameter `Stmt::Function`; the call lowers
to one two-argument `Expr::Call`. `sum` retains the complete
`int` return; neither flat nor curried application unwraps
it. The parenthesised list is a tuple
([FLAVOR-ML-TUPLE](#match)), and a tuple applied to a
known head is exactly this flat call — which is why the ML and Default twins
share IR.

Currying is a property of the **declaration**, never of the call site. A head
declared flat stays flat everywhere it is applied, so juxtaposing its arguments
one at a time is not a partial application of it — there is nothing to bind one
argument to — and the program is rejected. `add 10 20` above is not another
spelling of `add (10, 20)`: the head takes one two-element tuple, so that line
reads as applying `int` to `20` and is refused.

Written type arguments do not change which of the two a callee is
([TYPE-GENERICS-APPLY](0004-TypeSystem.md#generics-and-variance)). They pin the
callee's binders and leave its parameter shape exactly as declared:

```osprey-ml
pick<T, U> : (T, U) -> T
pick (first, second) = first

kept = pick<int, string> (1, "two")
// pick<int, string> 1 "two" is rejected for the same reason `add 10 20` is.
```

Reach for whitespace parameters when partial application is wanted, and for a
parenthesised list when it is not.

Lambdas follow the same split: `\x y => body` is curried and
`\(x, y) => body` is flat. `name () = body` is a zero-parameter function;
`name = body` is a value binding.

`[FLAVOR-ML-LAMBDA-TYPED-PARAM]` A typed lambda parameter is parenthesised:
`\(p : P) => p.x`. `\p : P =>` is refused once, at the `:`, with
``"A typed lambda parameter needs parentheses. Write `\(p : P) =>`."``, and
the rest of the lambda still parses.

`[FLAVOR-ML-CLAUSES]` Adjacent same-name bindings with a refutable parameter
form one function by cases:

```osprey-ml
make 0 = Leaf
make depth =
    next = depth - 1
    Node (make next) (make next)
```

The clause group lowers to one function whose body is `Expr::Match`. A group
must have one arity, one optional signature before the first clause, and at most
one parameter column containing refutable patterns. Separated same-name
bindings are not merged.

## Function Calls

`[FLAVOR-ML-CALL]` Whitespace application is left-associative:

```text
f a b       -> Call(Call(f, [a]), [b])
f (a, b)    -> Call(f, [a, b])
f (a)       -> Call(f, [a])
```

Parentheses are also used for grouping and to delimit lambdas passed as
arguments.

`[FLAVOR-ML-CALL-SATURATED]` A spine whose head is BOUND — a definition, a
parameter, or a block binding in scope at the application — keeps the curried
form above, so partial application works. A spine whose head is not bound is a
builtin or an `extern`, which cannot be partially applied, so its saturated
spine folds to one flat call: `contains "alpha" "ph"` is `contains("alpha",
"ph")`, exactly what Default spells.

Whether the head is bound is a LEXICAL question, answered in the scopes
enclosing the application: the file-scope definitions, then one scope per
enclosing parameter list and block. A parameter therefore only changes the
spines inside its own body. Declaring `useUnrelated contains = contains`
elsewhere in the file leaves every other `contains a b` a flat builtin call.

## Collections and Indexing

`[FLAVOR-ML-LIST]` Lists use `[a, b, c]`; `[]` is empty. A trailing comma is
accepted. They lower to `Expr::List`.

`[FLAVOR-ML-MAP]` Maps use `[key => value, ...]`; `[=>]` is the explicit empty
map. They lower to `Expr::Map`, the same node as a Default `{ key: value }`
literal.

`[FLAVOR-ML-INDEX]` A bracket indexes only when it is adjacent to its receiver:
`xs[0]`. `xs [0]` is application with a list argument. Indexing lowers to
`Expr::Index`.

## Modules and Namespaces

`[FLAVOR-ML-MODULES]` Module semantics are specified in
[Modules and Namespaces](0025-ModulesAndNamespaces.md). ML uses layout for
namespace, module, state-module, signature, and import bodies.

```osprey-ml
namespace billing

signature TaxApi
    addTax : int -> int

module Tax : TaxApi
    addTax cents = cents + 1

import billing::Tax
    addTax

gross = addTax 100
```

A namespace without an indented body is file-scoped. An ascribed module exports
exactly its signature; explicit `export` inside it is rejected. An unascribed
module marks public declarations with `export`. `state Name` is the ML spelling
of a state module. `::` qualifies logical symbols; `.` accesses a value field.
Here `gross` is `int`; module ascription and import boundaries
preserve the exported failure channel.

Imports support whole targets, `as` aliases, indented member selection with
optional member aliases, and an indented `*` wildcard. Quoted namespace labels
must be imported with an alias.

## External Functions

`[FLAVOR-ML-EXTERN]` An external declaration lists its typed parameters inside
a comma-separated parenthesised list (or across separate parenthesised groups),
matching [FFI-NUMERIC-WIDTH](../compiler/0019-ForeignFunctionInterface.md#numeric-widths-ffi-numeric-width). Zero-parameter declarations may omit the parentheses or write `()`. The return type is optional, and a trailing `![]` marks a terminating foreign call without `div` ([FFI-CALLBACKS](../compiler/0019-ForeignFunctionInterface.md#callbacks-and-effects-ffi-callbacks)).

```osprey-ml
extern puts (text : string) -> int
extern memset (p : Ptr, value : int32, count : int) -> Ptr
extern log (message : string) ![]
```

This lowers to `Stmt::Extern`, including the written parameter names and order.

## Effects

`[FLAVOR-ML-EFFECT]` Effect operations use `=>` between payload and result.
Zero-payload operations use `Unit`.

```osprey-ml
effect Db
    add : string => int
    count : Unit => int

created = perform Db.add "buy milk"
total = perform Db.count ()
```

An effect declaration lowers to `Stmt::Effect` (`control abort op : T => never` declares an abort operation); `perform` lowers to `Expr::Perform`. `resume value` (or `resume ()` for `Unit`) invokes a continuation directly inside its control arm; `resume` is second-class and cannot be captured, returned or stored ([Algebraic Effects](0017-AlgebraicEffects.md)).

`[FLAVOR-ML-EFFECT-OP-NAME]` Operation names are their own namespace. Exactly
three positions hold one, and each admits nothing else, so a word this flavor
reserves elsewhere still names an operation in all three:

1. the name on an operation line of an `effect` block,
2. the name after the dot in `perform Effect.name`,
3. the head of a handler arm.

```osprey-ml
effect Chan T
    send : T => Unit
    select : Unit => T

relay x =
    handle Chan
        send v => print "sent ${v}"
        select => x
    perform Chan.send x
```

An operation modifier is a modifier only when an operation name follows it: `abort : string => Unit` names an operation `abort`. Elsewhere, words retain their grammatical role: `send`, `recv` and `select` introduce channel forms, and `handler` introduces a callable handler.

`[FLAVOR-ML-EFFECT-SCOPE]` The ML forms of [EFFECTS-FINALIZATION], [EFFECTS-MASK]
and [EFFECTS-INSTANCE](0017-AlgebraicEffects.md#scope-composition-and-instances)
use layout. A handler takes at most one `finally => cleanup` clause beside its
arms, with no parameter, no control operations and no `div` (proved in [`ErrorModelKernelProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/ErrorModelKernelProofs.lean), [`LossyCounterProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/LossyCounterProofs.lean), and [`DocAuditProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/DocAuditProofs.lean) `admissible_finalizer_never_suspends`). `mask E` takes an indented body. Handler instances exist only via `handle E as cap`, minting a fresh second-class, capture-closed capability typed `cap : instance E` (there is no free `instance E` expression; proved in [`Draft7AdversarialProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/Draft7AdversarialProofs.lean)).

```osprey-ml
effect Log
    write : string => Unit

answer =
    handle Log
        write m => print "outer ${m}"
        finally => print "closed"
    handle Log as audit
        write m => print "audit ${m}"
    perform audit.write "a"
    mask Log
        perform Log.write "skipped"
```

This prints `audit a`, `outer skipped`, then `closed`.

`[FLAVOR-ML-EFFECT-ANNOTATIONS]` ML uses the shared operation modifiers from [Algebraic Effects](0017-AlgebraicEffects.md). `static` precedes `effect`; operation modifiers precede the operation name. Layout and the `=>` payload arrow are unchanged.

```osprey-ml
static effect Parallel
    forEach : (int, int => Unit) => Unit

effect Choice T
    control pick : List<T> => T
```

Both flavors preserve these contracts in the shared effect declaration ([FLAVOR-BOUNDARY](0023-LanguageFlavors.md#canonical-ast-boundary)).

## Handlers

`[FLAVOR-ML-HANDLER]` ML writes handler arms as an indented block. Handler selection, operation modes and scope follow [Algebraic Effects](0017-AlgebraicEffects.md).

```osprey-ml
effect Reader
    name : Unit => string

greet () = "Hello, " + perform Reader.name ()

reading person = handler Reader
    name => person

ada = reading "Ada"
greeting = ada greet
```

`handler` defines a value; applying it runs the supplied computation. A bodyless `handle` applies to the rest of its containing block:

```osprey-ml
greetAda () =
    handle Reader
        name => "Ada"
    greet ()
```

A smaller region is a callable `handler` applied to it. Neither form needs flavor-specific semantics or a separate handler type; see [FLAVOR-HANDLER-VALUE](0023-LanguageFlavors.md#shared-core-additions).

## Generics ([FLAVOR-ML-GENERICS])

Generic declarations lower to the same variance-carrying `TypeParam` and
`EffectRef` nodes as Default syntax.

- Types use juxtaposed binders: `type Box T`, `type Feed out T`,
  `type Sink in T`.
- Effects use the same binder form: `effect Stash T`.
- Function binders appear on a signature: `pick<T> : (T, T) -> T`.
- Effect rows apply arguments with angles: `! Stash<int>` or
  `! [Read<T>, Write<T>]`.
- Construction-site type arguments use `Box<int>(item = 7)`.
- Call-site type arguments attach to the callee name and precede the juxtaposed
  argument: `identity<int> 5`, `pick<int, string> (1, "two")`
  ([TYPE-GENERICS-APPLY](0004-TypeSystem.md#generics-and-variance)).

Function binders do not accept variance. A binding without a signature cannot
declare function type parameters.

## Type Declarations

`[FLAVOR-ML-TYPE]` A type may be a record, a manifest alias or a union.

```osprey-ml
type Point =
    x : int
    y : int

type UserId = int
```

Function-typed fields parenthesise the input list: `check : (int) -> bool`.

`[FLAVOR-ML-UNION-INLINE]` Inline union variants are separated by `|`.
Payloads may be positional or named:

```osprey-ml
type Tree = Leaf | Node Tree Tree
type Shape = Circle float | Rect(width : float, height : float)
```

`|` separates union variants in a type declaration and alternatives in an or-pattern
([PATTERN-OR](0007-PatternMatching.md#or-patterns--pattern-or)). It is not an expression operator.
Layout variants remain available. Positional payloads lower to numeric internal
field names shared with Default positional unions.

## Match

`[FLAVOR-ML-MATCH]` A match has an indented list of `pattern => body` arms. A catch-all that covers an `Error` is the `implicit-failure` warning ([ERR-MATCH](0007-PatternMatching.md#handling-a-failure--err-match); proved in [`ErrorModelKernelProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/ErrorModelKernelProofs.lean) and [`DocAuditProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/DocAuditProofs.lean) `wildcard_reaching_failure_always_rejected`).

```osprey-ml
label result =
    match result
        Success value => value
        Error error => error.kind
```

Patterns include `_`, literals, bindings, constructor patterns, rows, tuples and
list patterns such as `[]`, `[one]`, and `[head, ...tail]`. A constructor's
slots nest as its construction does: `Node (Node l _) Leaf` positionally, and
`Error(message = Fault f)` by field
([PATTERN-NESTED](0007-PatternMatching.md#nested-patterns--pattern-nested)).
`A | B => body` is an or-pattern; a nested one in a juxtaposed slot takes parentheses, as in
`Digit (0 | 1)` ([PATTERN-OR](0007-PatternMatching.md#or-patterns--pattern-or)).

A constructor payload binder takes its **column**, not the field that shares its
spelling, so `Node l r` may rename freely against a named payload as well as a
positional one — ML's one form is Default's `Node(l, r)`
([Union patterns](0007-PatternMatching.md#union-patterns)). `Success`/`Error` are
the exception, binding by role.

`[FLAVOR-ML-PATTERN-GROUP]` Parentheses around a **single** pattern group it and
disappear during parsing. They allow a constructor pattern in a clause head:

```osprey-ml
size : Tree -> int
size Leaf = 0
size (Node left right) = 1 + size left + size right
```

`[FLAVOR-ML-TUPLE]` A parenthesised comma list is a tuple, as in ML: `f (a, b)`
applies `f` to one tuple and `f a b` is curried application of two arguments.
In *pattern* position the same spelling reads a positional row
([TYPE-TUPLE](0004-TypeSystem.md#tuples--type-tuple)):

```osprey-ml
type Pair = Pair int string

describe : any -> string
describe v =
    match v
        (n, label) => "${label}=${n}"
        _ => "unknown"
```

ML's `*` type spelling (`int * string`) is not implemented — `*` is not a type
operator, and a tuple type has no surface syntax in either flavor.

A tuple destructured in a clause head lowers to a flat parameter list, so ML's
`pair (n, label)` and Default's `fn pair(n, label)` are the same function and
emit the same IR — the tupled head is what keeps the twins equivalent, where
curried application lowers to closures ([FLAVOR-IR-EQUIV],
[FLAVOR-ML-CURRY](#functions-and-currying)).

## Conditionals

`[FLAVOR-ML-IF]` `if` is an expression, and its condition ends at `=>`, the arrow every ML branch
uses. The `else` is mandatory, so every conditional yields a value.

```osprey-ml
sign x = if x < 0 => -1 else 1

describe n =
    if n < 0 => "negative"
    else if n == 0 => "zero"
    else "positive"
```

When `if` ends its line, the indented lines below it are cases, each `condition => result`, and the
last is `else => result`. This multi-way form follows GHC's `MultiWayIf` and the layout of Cheng &
Parreaux's *The Ultimate Conditional Syntax* (OOPSLA 2024):

```osprey-ml
tier score = if
    score >= 2000 => "Epic"
    score >= 500 => "Solid"
    else => "Starter"
```

A case's result may be an indented block, as a `match` arm's may. An `if` ending its line opens
layout inside brackets too, so `(if` followed by indented cases works within a call or a list. The
condition must be `bool`; only the chosen branch runs. Every form lowers to the Boolean match that
Default's `if` lowers to ([GRAMMAR-IF-ELSE](0007-PatternMatching.md#if--else-syntactic-sugar-grammar-if-else)),
so the twins emit identical IR ([FLAVOR-IR-EQUIV]). A missing `else` or `=>`, a case after the
`else`, and an `if` with only an `else` are syntax errors.

## Records

`[FLAVOR-ML-RECORD]` Named records and variants may use layout or an inline
field list:

```osprey-ml
point =
    Point
        x = 10
        y = 20

other = Point(x = 30, y = 40)
updated = point(x = 50)
```

Uppercase heads lower to `Expr::TypeConstructor`. A lowercase inline head is a
non-destructive record update and lowers to `Expr::Update`.
The legal type name `_` also constructs: `_(x = 1)` is a record construction, while `_` in a pattern is still a wildcard.

`[FLAVOR-ML-RECORD-UPDATE-FIELD]` A field access may head an update:
`one(inner = one.inner(gap = 4))` updates the record `one.inner` holds, at any
depth. The parser binds the field access to a fresh name and updates that name,
so it adds no AST node.

`[FLAVOR-ML-RECORD-ANON]` A headless brace literal is an anonymous record
([TYPE-RECORD-ANON](0004-TypeSystem.md#anonymous-records--type-record-anon)),
written ML-style with `=` between field and value. Braces are unambiguous in
this flavor because ML maps use `[k => v]` ([FLAVOR-ML-MAP](#collections-and-indexing)):

```osprey-ml
origin = { x = 0, y = 0 }
```

Inline and multiline brace records, nested records, trailing commas and record arguments are implemented. They lower to the same anonymous-object AST as Default literals. An empty brace literal remains an empty map, matching [TYPE-RECORD-ANON]; `[=>]` is also the explicit ML empty-map form. Field separators must be `=`; Default-style `:` fields and a lone `?` sigil are rejected. `?:` remains the Result-default operator in both flavors.

`anonymous_records_lower_to_objects_in_ml` asserts field names, values, nesting, application and the empty-map boundary. `anonymous_records_reject_malformed_fields_and_delimiters` pins malformed fields and missing delimiters. The `record_update_basic` corpus twins exercise nested anonymous captures through ordinary native and wasm execution and retain byte-identical non-debug IR.

Structural patterns use the same spelling with binders in place of values, and
`..` opens the row
([PATTERN-STRUCTURAL](0007-PatternMatching.md#structural-patterns--pattern-structural)):

```osprey-ml
title page =
    match page
        { heading, .. } => heading
        _ => "untitled"
```

`[FLAVOR-ML-CTOR-POSITIONAL]` A positionally-declared variant is constructed
and matched by juxtaposition:

```osprey-ml
tree = Node Leaf Leaf
depth : Tree -> int
depth Leaf = 0
depth (Node left right) = 1 + depth left + depth right
```

Constructors must be saturated; they do not curry. Positional patterns apply
only to positionally-declared payloads.

## Fibers and Channels

`[FLAVOR-ML-SPAWN]` `spawn expression`, `spawn (deadline: ms) expression` (for `div` bodies), or `spawn` followed by an indented block lowers to `Expr::Spawn`. No control operation crosses `spawn`; faulting bodies handle `Arith` inside (`spawn try work 1`, [ERR-FIBER](0011-LightweightFibersAndConcurrency.md#fibers-and-c-callbacks-err-fiber)).

`[FLAVOR-ML-CONCURRENCY]` The remaining forms are `await fiber`, bare or
valued `yield`, `send channel value`, and `recv channel`. Compound operands are
parenthesised. They lower to the corresponding shared AST nodes.

```osprey-ml
fiber = spawn work 1
result = await fiber
send channel result
next = recv channel
yield next
```

`select` takes indented arms, each `name = recv channel`, `recv channel`,
`send channel value`, `timeout milliseconds` or `_`, followed by `=> body`. It lowers
to `Expr::Select` ([CONCURRENCY-SELECT](0011-LightweightFibersAndConcurrency.md#choosing-among-channel-operations-concurrency-select)).

## Blocks

`[FLAVOR-ML-BLOCK]` A function body, match arm, handler arm, or spawned body may
be an indented sequence. Its final expression is the block value; preceding
lines are statements. It lowers to `Expr::Block { statements, value }`.

`[FLAVOR-ML-USE]` A `use` line passes the rest of its block to a call as a final
callback, as in the Default flavor
([BLOCK-USE](0008-BlockExpressions.md#flat-binding-with-use-block-use)):
`use p <- f (a, b)` is `f (a, b, \p => <rest>)`, `use p <- f (a)` is
`f (a, \p => <rest>)` and `use <- f ()` is `f (\() => <rest>)`. Two binders,
`use p, q <- f (a)`, make the uncurried callback `\(p, q) =>`. The `<` and `-` of
`<-` must touch (Default/ML lowering parity proved in [`MultiDeferredAndUseProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/MultiDeferredAndUseProofs.lean) `default_and_ml_use_lower_identically`).

```osprey-ml
total (a, b) =
    use x <- andThen (parseInt a)
    use y <- andThen (parseInt b)
    Success(value = x + y)
```

## Canonical Lowering Table

| ML surface | Canonical AST |
| --- | --- |
| `x = e` / `mut x = e` / `x := e` | `Stmt::Let` / mutable `Stmt::Let` / `Stmt::Assignment` |
| `f x y = e` / `f (x, y) = e` | curried chain / tuple head, flat `Stmt::Function` |
| `f a b` / `f (a, b)` | nested calls / one flat call on a tuple |
| `[a, b]` / `[k => v]` / `xs[i]` | `Expr::List` / `Expr::Map` / `Expr::Index` |
| `{ x = e }` / `{ x, .. }` | `Expr::Record` / structural pattern |
| `namespace`, `module`, `state`, `signature`, `import` | shared project AST nodes |
| `extern f (x : T) -> U` | `Stmt::Extern` |
| `type`, inline unions | `Stmt::Type` and `TypeVariant` |
| `try e`, `r ?: d` | sealed `Arith` handler, lazy `Error { message: _ }` match |
| `match` and equational clauses | `Expr::Match` |
| `if c => a else b`, `else if`, multi-way `if` | Boolean `Expr::Match` |
| uppercase record head / lowercase update head | `Expr::TypeConstructor` / `Expr::Update` |
| `effect`, `perform`, `handler`, `handle E as cap`, `resume` | shared effect semantics and lowering |
| `spawn`, `await`, `yield`, `send`, `recv` | shared concurrency AST nodes |
