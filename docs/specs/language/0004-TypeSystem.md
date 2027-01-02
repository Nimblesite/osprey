# Type System

- [Hindley-Milner Inference](#hindley-milner-inference--type-inference)
- [Generics and Variance](#generics-and-variance)
- [Built-in Types](#built-in-types)
- [`Result<T, E>`](#resultt-e--err-result)
- [Function Types](#function-types)
- [Record Types](#record-types--type-record) — including [anonymous records](#anonymous-records--type-record-anon) and [tuples](#tuples--type-tuple)
- [Union Types](#union-types)
- [Collection Types](#collection-types)
- [The `any` Type](#the-any-type--type-any)
- [Type Annotations](#type-annotations--type-annotation-check)
- [Redundant Annotations](#redundant-annotations--type-annotation-redundant)
- [Redundant callbacks](#redundant-callbacks-type-warnings-callbacks)

## Hindley-Milner Inference — [TYPE-INFERENCE]

Osprey uses Hindley-Milner inference over the canonical AST produced by Default, ML and Python frontends ([FLAVOR-BOUNDARY]). Examples below show Default and ML syntax. [Python Flavor Syntax](0041-PythonFlavorSyntax.md) specifies its supported annotation and declaration forms over the same type system.

Type annotations are optional everywhere they can be inferred:

```osprey
fn identity(x)         = x                       // <T>(T) -> T
fn add(a, b)           = a + b                   // (int, int) -> int
fn greet(name)         = "Hello, " + name        // (string) -> string
fn makeUser(n, a)      = User { name: n, age: a }  // (string, int) -> User
fn getName(u)          = u.name                  // (User) -> string
fn twice(f, x)         = f(f(x))                 // <T>((T) -> T, T) -> T
fn compose(f, g)       = fn(x) => f(g(x))        // <A,B,C>((B)->C,(A)->B) -> (A)->C
```

```osprey-ml
identity x       = x                        // <T>(T) -> T
add (a, b)       = a + b                     // (int, int) -> int
greet name       = "Hello, " + name          // (string) -> string
makeUser (n, a)  =
    User
        name = n
        age = a                             // (string, int) -> User
getName u        = u.name                    // (User) -> string
twice (f, x)     = f (f x)                   // <T>((T) -> T, T) -> T
compose (f, g)   = \x => f (g x)             // <A,B,C>((B)->C,(A)->B) -> (A)->C
```

`add` follows [ARITH-CHECKED](0037-ArithmeticEffects.md#try--arith-checked): integer `+ - *` return `int`. With a `float` operand, the integer is promoted and the IEEE-754 operation returns plain `float`.

Record fields and foreign declarations include types as part of their syntax;
annotations on bindings and functions constrain the inferred type. An
annotation that constrains nothing — one inference would have derived anyway —
is a defect the compiler reports
([TYPE-ANNOTATION-REDUNDANT](#redundant-annotations--type-annotation-redundant)).

A polymorphic function is monomorphised independently at each call site:

```osprey
let i = identity(42)        // identity<int>
let s = identity("hello")   // identity<string>
```

```osprey-ml
i = identity 42          // identity<int>
s = identity "hello"     // identity<string>
```

A lambda that a `let` binds is polymorphic in the same way, also inside a
generic function: each call gives it the type of that call.

`[TYPE-BINDING-ORDER]` Source order does not decide what generalizes. Each top-level
function is checked after the functions it calls, so a caller defined above
its helper still uses the caller at several types. Functions that call each
other form one recursive group, which is checked together and stays
monomorphic inside the group. A function that reads a top-level `let` which has
not run yet is checked at its own position.

`[TYPE-BINDING-MUT]` A `mut` is never generic. Its uses write and read one cell, so
they share one type: `mut xs = List()` filled with strings is a `List<string>`
everywhere, and reading it as a `List<int>` is a type error. The empty value needs no
annotation when a use fixes its type. An immutable `let none = List()` stays generic.

### Effects are proved once — [TYPE-EFFECT-PROOF-COUNT]

A build solves its whole-program effect proofs once. The gate and codegen read that one proved result, so a staged source's export verdicts outlive its residual, and the backend never proves an effect row again. The pipeline counts effect solves and its tests assert exactly one per build.

### Reporting a Partly Inferred Type — [TYPE-RENDER-HOLES]

A tool reports every part of a type the checker proved, and writes `_` for a
part it proved nothing about.

```osprey
fn bothArms(f) = if f { Success { value: 1 } } else { Error { message: "e" } }
// reported: fn bothArms(f: bool) -> Result<int, string>

fn onlySuccess() = Success { value: 1 }
// reported: fn onlySuccess() -> Result<int, _>
```

Reporting is a property of the canonical AST, so both surfaces report the same
signature for the same program ([FLAVOR-IR-EQUIV]).

`onlySuccess` builds no `Error`, so its `E` is undecided
([ERR-RESULT](0004-TypeSystem.md#resultt-e--err-result)) and is reported as `_`.

A declared record is reported by its **name and its row** together:

```osprey
type Box<T> = { value: T }
fn boxed() = Box { value: 1 }
// reported: fn boxed() -> Box { value: int }
```

Either half alone loses something. The row alone drops the name its author
wrote — and for a record declared with `type`, the row is not even an
annotation they may write back. The name alone drops the instantiation: a
record carries no type arguments, so `Box<int>` cannot be reconstructed from
`Box`, and the `int` the checker proved simply disappears. Saying both costs
nothing.

Two spellings are forbidden. A tool must not print the checker's internal
variable name — `t5` is private, its number is an artefact of one inference run
and it moves when an unrelated line is edited. A tool must not substitute
`Unit`, which is a positive claim the checker itself refutes: annotating
`onlySuccess` with `-> Unit` fails to unify. Where a type is nothing but a hole
there is nothing to report, and the slot is left as the author wrote it —
bare — rather than decorated with `_`.

A hole is a reporting spelling, not syntax. The annotation grammar has no
wildcard, so `_` written in a type position is read as an ordinary nominal name
like any other capitalized-or-not identifier, and it unifies only where the slot
was already free. `-> Result<int, _>` therefore happens to check on `onlySuccess`,
while `fn f(x: int) -> _ = x` is rejected — `cannot unify _ with int` — exactly
as a misspelled type name would be. A reported signature containing a hole is
not guaranteed to be a valid annotation, and reporting one is not a suggestion
to write it down: an annotation the checker can prove adds no information and is
redundant ([Type Annotations](#type-annotations--type-annotation-check)).

### Rows and Record Type Unification — [TYPE-ROW]

A **row** is an unordered set of `name: type` fields. It is the one structure
behind every product in the language: a named record, an anonymous record, a
tuple, and a union variant's payload are all rows, and they unify by the same
rule. Field order is irrelevant in declaration, construction and matching.

A row is **closed** (it has exactly these fields) or **open** (it has at least
these fields, written `..`). Two closed rows unify iff they carry the same field
names and each corresponding field type unifies. An open row unifies with any
row that carries its named fields.

```
unify(R1, R2) :=
    if closed(R1) and closed(R2) and names(R1) ≠ names(R2) then FAIL
    if open(R1) and names(R1) ⊄ names(R2) then FAIL
    else for each f ∈ names(R1) ∩ names(R2): unify(typeOf(R1, f), typeOf(R2, f))
```

Open rows appear only in patterns ([Structural
patterns](0007-PatternMatching.md#structural-patterns--pattern-structural)) and
in `any` narrowing ([TYPE-ANY](#the-any-type--type-any)). A declared `type` is
always closed.

> **Status:** closed-row unification is implemented and is what makes two
> identically-shaped records interchangeable today. Open rows exist exactly
> where this section places them — a `..`-opened structural pattern and `any`
> narrowing — and nowhere in type annotations.

### Polymorphic Variables vs `any`

Inference produces polymorphic variables (`<T>`, `<A>`, …), not `any`. The `any` type is opt-in; see [The `any` Type](#the-any-type--type-any).

## Generics and Variance

**Implementation status:** Declared generics, declaration-site variance, generic effects, generic function values and explicit call-site type arguments are implemented in both flavors. Plan 0015 is retired. [PR #237](https://github.com/Nimblesite/osprey/pull/237) merged on 2026-09-10 after all 14 required checks passed on `38098b7f73f3bd744454d15952475424489632ab`, including native default/GC/ARC corpora, Windows, WebAssembly, Rust/C/editor coverage and integration tests. The contract is pinned by `generics_apply_tests.rs`, `generics_decl_tests.rs`, `generics_variance_tests.rs`, `generic_effects_tests.rs`, the paired generics runtime corpus and explicit-application rejection fixtures. A fresh check during retirement passed all 37 call-site type-application checker tests.

> **Flavor layer — shared core.** Both surfaces lower to the same
> variance-carrying `TypeParam` nodes ([FLAVOR-BOUNDARY]); the ML spellings are
> specified in [ML Flavor Syntax](0024-MLFlavorSyntax.md#generics-flavor-ml-generics).

`[TYPE-GENERICS-DECL]` **Type declarations bind type parameters; constructions
may pin them explicitly.** `type Pair<T, U> = …` binds `T`/`U` across every
variant field. A construction site may apply explicit type arguments —
`Pair<int, string> { first: 1, second: "a" }` — which unify with the
instantiation the fields would otherwise infer; an argument that contradicts a
field is a type error.

`[GENERICS-CTOR-ARITY]` **Explicit constructor type arguments must match the
declaration's arity.** `Box<int> { v: 1 }` against `type Box<T>` is well-formed;
`Box<int, string> { v: 1 }` is rejected with
``takes 1 type argument, but 2 were given``. Writing the arguments out is a contract with
the declaration, so a count mismatch is an error rather than a silently ignored
annotation.

`[TYPE-GENERICS-FIELD-BARE]` **A declared `Fiber` or `Channel` field names its
element type.** A field written with a bare `Fiber` or `Channel`, at any depth of
its type (`type Holder = { fib: Fiber }`), is rejected at the declaration. The
message tells the author to write the element type (`Fiber<int>`) or make the
record generic (`type Holder<T> = { fib: Fiber<T> }`). Codegen needs that type
at `await` and `recv`, and no use can supply it once the field has lost it. The
check used to pass such a field, and codegen then refused the program (#340,
[COMPILER-RED-FAILS]). A bare `Map` field still checks and runs. A function
parameter written bare is different: it reads as fresh arguments, as if left to
inference. Rejected by
`src/osprey/examples/failscompilation/bare_constructor_record_field.ospo`.

`[TYPE-GENERICS-FN]` **Functions bind type parameters with `fn name<T, …>`.**
A binder makes every use of `T` in the signature the SAME inference variable;
without it, `T` in an annotation names a nominal type. The binder is
load-bearing exactly when a parameter must relate two or more positions
(`fn pick<T>(first: T, second: T)` pins both arguments to one type) or when a
caller must pin an otherwise-unconstrained variable. HM inference is
unchanged: unannotated functions stay implicitly polymorphic, and a
polymorphic function is monomorphised independently at each call site.
A declared binder closes the signature, so the scheme is quantified at the
declaration — before any call site is inferred — whatever order the files are
checked in and across a mutually recursive group: every call site, including
one in an earlier file or a sibling of a recursive cycle, instantiates fresh
variables. The Default/ML `generic_mutual_recursion` pair pins a two-function
cycle used at two types in one program.
A declared binder is rigid: the body must work for every type it stands for.
A body that fixes a binder to a concrete type (`fn bump<T>(x: T) -> T = x + 1`)
or merges two binders (`fn pick<A, B>(a: A, b: B) -> B = a`) is less general than its declaration and is rejected with "less general than
its declared type". The same holds for a binder a module signature supplies
to an unannotated implementation ([MODULES-SIGNATURE]). Annotated type
variables are skolems (Peyton Jones, Vytiniotis, Weirich and Shields,
"Practical type inference for arbitrary-rank types", JFP 2007).
A binder that appears only in the result (`fn fail<T>(code: int) -> T`)
is fixed by what the caller does with the value; a caller that discards it
leaves `T` free. No argument can supply a `T`, so such a function only
"returns" one by diverging or recursing, and the free instantiation compiles
with a `Unit` result slot. The Default/ML `abort_vs_resume` pair pins a
discarded generic abort under a handler.
Variance markers are **not** permitted on function binders (variance is
declaration-site on types and effects only — [TYPE-VARIANCE-DECL]).

Specialization preserves lexical binding identity. A named function reads bindings from its declaration scope, including when it is passed as a callback or stored in a record; caller bindings with the same spelling cannot replace them. Arguments are evaluated exactly once in their caller scope, in application order. In a curried call, a function body runs before the arguments of the next application. Nested applications of the same generic function have independent type substitutions; nesting alone is not recursion. The Default/ML `src/osprey/tests/modules/file_scope_generic_binding.test` pair pins shadowing, ordinary closure captures, live global storage, nested instantiations and effect order. C callback lowering is also pinned by `generic_c_callbacks_do_not_capture_shadowing_callers`.

```osprey warns=unused-parameter
fn pick<T>(first: T, second: T) = first
let n = pick(10, 20)
let s = pick("left", "right")
```

```osprey-ml warns=unused-parameter
pick<T> : (T, T) -> T
pick (first, second) = first
n = pick (10, 20)
s = pick ("left", "right")
```

In the ML flavor the binder lives on the signature line (`pick<T> : …`); a
binding without a signature cannot declare type parameters.

`[TYPE-GENERICS-APPLY]` **A call site may apply type arguments explicitly.**
`identity<int>(5)` pins the callee's declared binders positionally, left to
right, and the written arguments unify with the instantiation the value
arguments and the expected type would otherwise infer. This is the direct
spelling of what an annotated binding (`let x: int = identity(5)`) can only say
indirectly. An expected result type can also pin a binder absent from the
parameters: `let xs: List<int> = empty()` fixes `T` for
`fn empty<T>() -> List<T> = []`. Explicit type arguments are the only spelling
that can pin a phantom binder absent from both parameter and result types.

`[TYPE-GENERICS-NO-WRAP]` **A bare value is wrapped in `Success` only where the
`Result` is written.** That is a parameter, field or return annotated as a
`Result`, or a type argument that is one: `Box<Result<int, string>> { value: 5 }`
holds `Success { value: 5 }`. Where the other arguments alone make a type
parameter a `Result`, as in `listAppend([half(1)], 5)`, a bare value is refused.
A number that nothing has sized yet is as bare as any other: `listAppend([some(5)], 5)`
is refused whatever `some` is. Where the bare value comes first, as in
`pair(5, half(1))`, the `Result` after it is the mismatch.
`expect` still compares a bare value as its `Success`, on the expected side alone.

`[TYPE-GENERICS-EMPTY]` **An empty value under a name is of the type each use
gives it.** After `let words = []`, `listGet(words, 0) ?: "none"` is a string and
`listGet(words, 0) ?: 2.5` a float, and both may stand in one program. The same
holds for `Map()`, a bare `Error` and a bare `Success`; through a function, a
closure, a field, a fiber or a return; and where the type is a record, a union, a
list or a `Result`. No use changes the name: after `listAppend(words, "x")`,
`words` is still empty and still of any type.

A `let`-generalized variable carries its resolution to the published site
types: a closure inside the initializer keeps the binding's quantified
variable while inference runs, and the one instantiation every later use of
the binding agrees on settles it — so a lambda handed to a generic function
still lowers at the ABI its only consuming use pinned, even when that use
appears after the binding. Uses that disagree leave the variable open, and
so does a use inside a generic function, which is a different type at each of
that function's instantiations: the closure is then specialised per use, or
rejected as still generic, never pinned to one caller's type.

```osprey warns=redundant-annotation,unused-parameter
fn identity<T>(x: T) -> T = x
fn pick<T, U>(first: T, second: U) -> T = first
print("${identity<int>(5)} ${pick<int, string>(1, "two")}")
```

```osprey-ml
identity<T> : T -> T
identity x = x
print "${identity<int> 5}"
```

The form is recognised when the `<` immediately follows the callee name and the
matching `>` immediately precedes the call's argument list — `(` in the Default
flavor, the juxtaposed argument in ML. Everywhere else `<` is the comparison
operator, so `a < b` and `f(a) < g(b)` are unaffected; a relational chain that
would otherwise read as type application must parenthesise.

Applying type arguments is a contract with the declaration, checked the same way
[GENERICS-CTOR-ARITY] checks a construction site:

- The count must equal the callee's declared binder count. `identity<int, string>(5)`
  against `fn identity<T>` is rejected with
  ``The function `identity` takes 1 type argument, but 2 were given. Pass exactly 1.``.
- A callee that declares no binders — an unannotated function, a lambda, a
  parameter holding a function value — takes no type arguments, and is rejected
  with the same diagnostic at count 0.
- A written argument that contradicts the value arguments or the expected type is
  a type error, not a silently ignored annotation: `identity<int>("text")`
  reports `cannot unify int with string`.
- Variance markers are not permitted, exactly as on the binder itself
  ([TYPE-VARIANCE-DECL]): `identity<out int>(5)` is rejected.

A generic function used as a VALUE is specialised wherever its ABI can be
fixed: by a consuming slot, by a call alias, or — when a generic function
returns a lambda — at each call site of the binding, which is inlined and
specialised there. `fn pick() = |x| => x` followed by `let f = pick()`
therefore serves `f(7)`, `f("os")` and `f(2.5)` from one binding. A lambda so
returned may close over the producing call's parameters
(`fn constly(v) = |x| => v`); those are evaluated **once**, at the binding, so
the call's effects happen as often as the source performs it, not once per
instantiation.

One shape has no ABI to fix and is rejected rather than guessed: a
still-generic lambda used as a bare value, with no call site to specialise
against — `print("${mk(1)}")` for `fn mk(x) = |y| => x`. The compiler answers
`a closure value with a still-generic type`. This is a permanent restriction,
not a missing feature: one runtime closure has one representation, and lowering
an unresolved type variable as a machine word would read a `string` or `float`
instantiation as an integer.

`[TYPE-VARIANCE-DECL]` **Type parameters declare variance at the declaration
site**: `out T` (covariant — `T` only flows out), `in T` (contravariant — `T`
only flows in), unannotated (invariant — exact match). `out` and `in` are
contextual keywords, reserved only inside type-parameter lists
([Lexical Structure](0002-LexicalStructure.md#keywords--lex-reserved)).

```osprey
type Feed<out T> = Feed { supply: T } | Dry
type Gate<in T>  = Gate { admit: (T) -> bool } | Open
```

```osprey-ml
type Feed out T =
    Feed
        supply : T
    Dry
type Gate in T =
    Gate
        admit : T -> bool
    Open
```

`[TYPE-VARIANCE-POSITIONS]` **Variance is position-checked.** Walking a
declaration's field (or effect-operation) types: fields and function results
are OUTPUT positions; function parameters flip the polarity (INPUT); a nested
constructor's argument composes the position with that constructor's declared
variance (an invariant argument position demands both directions, so only
invariant parameters may sit there). A covariant parameter in an input
position, or a contravariant parameter in an output position, is a compile
error. Effect operations check the same way: operation parameters are inputs,
operation results outputs ([Algebraic Effects](0017-AlgebraicEffects.md#generic-effects)).

`[TYPE-VARIANCE-ASSIGN]` **Variance directs assignability structurally.** Plain HM unification is unchanged. At assignment sites (call arguments, annotated bindings and return positions), covariant (`out`) arguments recurse expected-accepts-actual, contravariant (`in`) arguments recurse with the roles flipped, and invariant arguments unify exactly. Recursion through same-name variance-declared constructors preserves that direction. Ordinary leaves unify exactly; permitted erasure to `any` also requires the representation adaptation below.

`[TYPE-VARIANCE-COERCION]` **Implicit `Success` promotion applies at direct value sites, never inside a constructor argument.** A bare `T` satisfies a `Result<T, E>` slot; the inverse never holds. `Feed<int>` therefore does not satisfy `Feed<Result<int, string>>`, regardless of its variance marker. A `Feed<(int) -> Result<int, string>>` cannot satisfy `Feed<(int) -> int>` either. Direct function assignments still compare parameters contravariantly and returns covariantly, with direct-site promotion where allowed: `(Result<int, string>) -> bool` satisfies an `(int) -> bool` slot.

Erasure to `any` is a separate conversion. Supported list, Result and nominal record/union adapters rebuild the affected representation recursively rather than reinterpreting its pointer. For example, `List<List<int>>` can satisfy `List<List<any>>` by boxing the inner elements; `Result<List<int>, string>` can satisfy `Result<List<any>, string>` by adapting a success payload while preserving an error and its payload. Neither conversion inserts nested `Success` wrappers.

For `Feed<out T>` with a field containing `T`, `Feed<int>` can satisfy `Feed<any>`. For `Gate<in T>` with an `(T) -> bool` field, `Gate<any>` can satisfy `Gate<int>`: its callable adapter boxes the supplied integer for the original consumer. This does not recover an arbitrary `any` as an integer. Function-valued payloads require the corresponding callable adapters. Rebuilding a record or union preserves its constructor tag, fields and original immutable value, including nullary variants; recursive nominal conversions reuse a memoized converter.

Variance markers therefore constrain both legal parameter positions and which erasure assignments are accepted. A pointer-sized ABI alone is not evidence that two payload representations agree. The [Default](../../../src/osprey/tests/regressions/basics/types/type_equality_comprehensive.test.osp) and [ML](../../../src/osprey/tests/regressions/basics/types/type_equality_comprehensive.test.ospml) regressions cover nominal conversion and preservation of the original values; the [pattern corpus](../../../src/osprey/tests/regressions/basics/pattern_matching/pattern_matching_complete.test.osp) and both [Default](../../../src/osprey/tests/effects/resume/answer_transform.test.osp) and [ML](../../../src/osprey/tests/effects/resume/answer_transform.test.ospml) resume regressions cover nested list and Result transport. Full acceptance still requires the combined compiler and provenance checks; a conversion's isolated backend result does not establish that wider acceptance.

Built-in constructors' declared variance: `Result<out T, out E>`, `Option<out T>`,
`List<out T>`, `Fiber<out T>`, `Map<K, out V>` (keys invariant); `Channel<T>`
and `Ptr` are invariant. Function types are structurally contravariant in
parameters and covariant in returns.

### Built-in constraints — [TYPE-CONSTRAINTS]

A type variable may carry a built-in constraint. The constraint is part of the function's type scheme: generalization keeps it, instantiation copies it to the fresh variable, and it is discharged where a concrete type is supplied. So an obligation a built-in places on its argument travels through every generic function to the call that decides the type, and the error is reported there.

| Constraint | Types that satisfy it | Placed by |
| --- | --- | --- |
| `printable` | every type made of data ([BUILTIN-PRINT](../runtime/0012-Built-InFunctions.md#printvalue-printable---unit--builtin-print)) | `print`, `toString`, interpolation, assertion operands |
| `comparable` | `int`, `float`, `string`, `bool`; for `==` and `!=` also a payload-free union variant | `==`, `!=`, `<`, `>`, `<=`, `>=`, `listContains` |
| `sortable` | `int`, `string` as a list element ([BUILTIN-LIST-SORT](../runtime/0012-Built-InFunctions.md#listsortlist-listt---listt--builtin-list-sort)) | `listSort` |
| `sized` | `string`, `List<T>`, `Map<string, V>` | `length`, `isEmpty` |
| `number` | every numeric type ([TYPE-NUMERIC-SIZED](#sized-numeric-types--type-numeric-sized)) | arithmetic operators and numeric built-ins |

```osprey
fn show(x) = "<${toString(x)}>"     // show : (printable) -> string
print(show(Overflow { by: 3 }))     // <Overflow { by: 3 }>
print(show(|n| => n + 1))           // rejected here: a function is not printable
```

The rejection names the value, the function the obligation came through and the constraint: ```` `(int) -> int` values cannot be converted to a string. … (`show` needs a printable argument.) ````, at the line of the call, however many generic functions lie between that call and the built-in.

```osprey-ml
show x = "<${toString x}>"          // show : printable -> string
print (show (Overflow(by = 3)))     // <Overflow { by: 3 }>
print (show (\n => n + 1))          // rejected here: a function is not printable
```

The set of constraints is closed and each is derived structurally by the compiler: a program cannot declare a constraint or an instance, and no value's meaning depends on which instance is in scope. Osprey has no type classes. Behaviour a program chooses is not a constraint: it is an effect whose handler supplies it ([Algebraic Effects](0017-AlgebraicEffects.md)), a module signature ([Modules and Namespaces](0025-ModulesAndNamespaces.md)), or a record of functions passed as a value. An effect selects an implementation by where the code runs; a constraint selects one by the type of the value, which a handler cannot do.

`number` is the one constraint that does not travel. A definition whose operands carry a pending arithmetic overload is not generalized over them: its uses choose ONE numeric type for it, so `fn plus(a, b) = a + b` folded over a float buffer is float addition, and calling it at both `int` and `float` in one program is a type mismatch at the second call rather than two silent instantiations (`Checker::generalize_with_obligations`). A non-numeric operand is reported at the operator.

A constraint is inferred and never written in an annotation. Hover and inferred signatures show it in place of the variable it constrains (`show : (printable) -> string`, `sort : (List<sortable>) -> List<sortable>`); error messages name it.

## Built-in Types

Primitive spellings are case-sensitive.

| Type             | Description                                                        |
| ---------------- | ------------------------------------------------------------------ |
| `int`            | 64-bit signed integer (LLVM `i64`); the default integer type       |
| `float`          | 64-bit IEEE 754 binary64 (LLVM `double`); the default float type   |
| `int8` `int16` `int32` | Signed integers at 8, 16 and 32 bits ([TYPE-NUMERIC-SIZED](#sized-numeric-types--type-numeric-sized)) |
| `uint8` `uint16` `uint32` | Unsigned integers at 8, 16 and 32 bits                      |
| `float16` `float32` | IEEE 754 binary16 and binary32                                  |
| `string`         | UTF-8 encoded                                                      |
| `bool`           | `true` \| `false`                                                  |
| `Unit`           | The single value `()`; the return type of a function with no result|
| `never`          | [Bottom type](#the-never-type--type-never-bottom) with no values |
| `any`            | A value of any type, read by matching on its type or its fields ([TYPE-ANY](#the-any-type--type-any)) |
| `Result<T, E>`   | Error-handling sum type ([ERR-RESULT](#resultt-e--err-result)) |
| `Option<T>`      | Optional value `Some { value: T } \| None` ([ERR-RESULT](#resultt-e--err-result)) |
| `List<T>`        | Immutable sequential collection                                    |
| `Map<K, V>`      | Immutable key/value collection                                     |
| `Iterator<T>`    | Opaque range pipeline (see [Iterators](0010-LoopConstructsAndFunctionalIterators.md)) |

### Built-in type names are reserved — [TYPE-BUILTIN-NAMES]

A program cannot declare a file-scope type named after a built-in type, in any flavor (`type`, `class` or `interface`): a primitive (`int`, every sized width such as `int8` or `float32`, `float`, `string`, `bool`, `any`, `never`) or `Unit`, `List`, `Map`, `Iterator`, `Fiber`, `Channel`, `Ptr`, `SignalSnapshot`, `GpuBuffer`, `Capability` or `DaemonToken`. A type inside a `namespace` may take one of these names: its name is qualified by the namespace, so it never meets the built-in. The compiler reports the declaration: "`Unit` is a built-in type, so a type with that name would be mistaken for it. Rename this type." Each of these names already means a built-in type, and a declaration that shared one was treated as that type. A record named `Unit` was stored as the unit word, so a list of them was built as a list of scalars and the memory manager freed records the list still held ([#672](https://github.com/Nimblesite/osprey/issues/672)). `Function` stays declarable ([TYPE-ANY-FAMILY]), and the prelude's own types (`Option`, `ArithFault` and the rest) attach only to programs that do not declare them.

Mixed arithmetic between `int` and `float` promotes the `int` to `float`; that is the only implicit numeric conversion ([TYPE-NUMERIC-SAME-TYPE](#one-type-per-operation--type-numeric-same-type)). Integer `+`, `-`, `*`, `%`, and unary `-` have the operand's integer type; `/` has type `float` for every integer type; floating-point `+`, `-`, `*`, `/` and unary `-` have the operand's float type. Arithmetic is checked: no trap, no panic, no silent wrap, no unspecified value, and no undischarged fault ([ARITH-CHECKED](0037-ArithmeticEffects.md#try--arith-checked), [ARITH-TOTAL](0037-ArithmeticEffects.md#the-guarantee--arith-total)).

### The `never` type — [TYPE-NEVER-BOTTOM]

A `never` expression fits any expected type. An expected type of `never` accepts only `never`, so `fn impossible() -> never = 42` is a compile error. Assigning `never` to an open type variable leaves it undecided. If the function's return type is still that variable at generalization and only `never` reached it, it settles to `never` when absent from the parameters. A parameter that mentions it can still generalize. See [Pierce, *Types and Programming Languages*, §16.4](https://mitpress.mit.edu/9780262162098/types-and-programming-languages/).

Here `7` fixes `choose`'s shared argument type to `int`. Evaluating the abort argument leaves the call and the handler supplies `-1`.

```osprey
effect Refuse { control abort refuse: fn(string) -> never }

fn choose(flag, left, right) = if flag { left } else { right }
fn recover(fail) = {
    handle Refuse { refuse _ => -1 }
    if fail { choose(true, 7, perform Refuse.refuse("missing")) } else { 7 }
}

print("${recover(false)}, ${recover(true)}") // 7, -1
```

### Sized numeric types — [TYPE-NUMERIC-SIZED]

Ten numeric types share one description: a kind (signed, unsigned or binary floating point) and a width. Every rule in this section is stated once over that description, and the compiler holds it in one table (`src/toolchain/crates/osprey-types/src/numeric.rs`), so no type has a rule of its own.

| Type | Kind | Bits | Range or format | LLVM | C |
| --- | --- | --- | --- | --- | --- |
| `int8` | signed | 8 | −128 … 127 | `i8` | `int8_t` |
| `int16` | signed | 16 | −32768 … 32767 | `i16` | `int16_t` |
| `int32` | signed | 32 | −2^31 … 2^31 − 1 | `i32` | `int32_t` |
| `int` | signed | 64 | −2^63 … 2^63 − 1 | `i64` | `int64_t` |
| `uint8` | unsigned | 8 | 0 … 255 | `i8` | `uint8_t` |
| `uint16` | unsigned | 16 | 0 … 65535 | `i16` | `uint16_t` |
| `uint32` | unsigned | 32 | 0 … 2^32 − 1 | `i32` | `uint32_t` |
| `float16` | binary | 16 | IEEE 754 binary16 | `i16` (bits) | `uint16_t` (bits) |
| `float32` | binary | 32 | IEEE 754 binary32 | `float` | `float` |
| `float` | binary | 64 | IEEE 754 binary64 | `double` | `double` |

There is no `uint64`: it would need its own division and comparison rules against `int`. There is no `bfloat16` type: a `BF16` tensor widens exactly into `float32` ([GPU-BUFFER-TENSOR](../runtime/0034-GPUComputation.md#gpuloadtensorpath-string-name-string---resultgpubuffert-string--gpu-buffer-tensor)).

The sized types are ordinary primitives. They appear in records, unions, lists, maps, `Result` payloads, effect operations, closures, pattern literals, string interpolation and `extern` signatures ([FFI-NUMERIC-WIDTH](../compiler/0019-ForeignFunctionInterface.md#numeric-widths-ffi-numeric-width)). Inside `List`, `Map`, `Result`, an `any` box or a closure environment a sized value occupies the uniform 8-byte word — integers sign- or zero-extended by kind, floats as their bit pattern zero-extended — and reads back at its own type ([TYPE-NUMERIC-WORD]). A `GpuBuffer<T>` is the dense form: it stores each element at the table's width ([GPU-BUFFER-ELEM](../runtime/0034-GPUComputation.md#element-restriction--gpu-buffer-elem)).

### One type per operation — [TYPE-NUMERIC-SAME-TYPE]

A binary arithmetic or comparison operator takes both operands at one numeric type and, for arithmetic other than integer `/`, returns it. `int32 + int` is a type error (`cannot unify int32 with int`), as is `float32 < float`. The one exception is the long-standing promotion of `int` to `float`, which is unchanged and does not extend to any sized type. Conversions are explicit and named for their target ([BUILTIN-CONVERT-INT](../runtime/0012-Built-InFunctions.md#integer-conversions--builtin-convert-int), [BUILTIN-CONVERT-FLOAT](../runtime/0012-Built-InFunctions.md#float-conversions--builtin-convert-float)). [FLOAT-OPERANDS] applies to every numeric type: a helper such as `fn plus(a, b) = a + b` serves one numeric type per program, selected by its uses.

### Literals — [TYPE-NUMERIC-LITERAL]

An integer literal has the integer type its context requires and `int` when nothing requires one; a float literal likewise ranges over the float types and defaults to `float`. An operator between two float literals, or a float literal and an operand of no decided sized type, is at `float`. The requirement flows from annotations, parameter slots, operator siblings, record fields and match scrutinees in the same way an open arithmetic overload resolves ([GPU-KERNEL-ELEM-TYPING](../runtime/0034-GPUComputation.md#kernel-element-typing--gpu-kernel-elem-typing)), so `let x: uint8 = 200` and `fn bump(n: int16) = n + 1` need no suffix and no conversion.

A literal outside the range of the type it resolves to is a compile error at the literal: ``The literal `300` does not fit in `uint8`. Use a value in its range or a wider type.``, ``The literal `-1` does not fit in `uint32`. …`` and ``The literal `1e40` does not fit in `float32`. …`` for a float literal whose rounded value is infinite. A float literal that fits rounds to nearest, ties to even, exactly as source text rounds to `float` today. Pattern literals take the scrutinee's type under the same rule. [ARITH-EFFECT-CONST] folds constant expressions at the resolved width, so `uint8` `200 + 100` is ``The constant arithmetic `200 + 100` overflows `uint8`. Use smaller values or a wider type.``

### Arithmetic at width — [TYPE-NUMERIC-ARITH-WIDTH]

Integer arithmetic is checked at the operand type's width under [ARITH-TOTAL](0037-ArithmeticEffects.md#the-guarantee--arith-total): `+`, `-`, `*`, unary `-`, `%`, `intDiv` and `abs` abort `Arith` as at 64 bits when the result does not fit the type. Unary `-` on an unsigned type aborts `Overflow` for every nonzero operand. The backend emits `llvm.sadd.with.overflow.iN` and `llvm.uadd.with.overflow.iN` and their subtract and multiply forms for the type's `N` and kind. `wrapAdd`, `satAdd` and the rest of [BUILTIN-TOTAL-ARITH] and the bitwise builtins of [BUILTIN-BITWISE] are open over every integer type: wrapping, clamping and shift limits are taken from the width, so `wrapAdd` on `uint8` `255, 1` is `0` and `shiftLeft` on `int16` is `0` for a count outside `0..15`.

Float arithmetic at `float32` is the native binary32 operation, correctly rounded, with no contraction into fused multiply-add on any backend. Arithmetic at `float16` computes the operation in binary32 and rounds the result to binary16 once; for `+`, `-`, `*`, `/` and `sqrt` that is the correctly rounded binary16 result, because 24 significand bits exceed twice binary16's 11 plus two. [FLOAT-COMPARE] holds at every float width. [FLOAT-IEEE-RESULTS] holds at every width: `sqrt` and the four operations have one byte-exact answer everywhere; the transcendental functions are each host's `libm` at that width (`expf`, `tanhf`).

### Printing — [TYPE-NUMERIC-PRINT]

An integer of any type interpolates in decimal. A float of any width interpolates as the shortest decimal that reads back as the same value **at that width**, with the `.0` marker rule of `float`: `toFloat32(0.1)` prints `0.1`, not `0.10000000149011612`, and `toFloat16(1.0) / 3.0` prints `0.3333`. NaN and the infinities print as they do for `float`.

### Container words — [TYPE-NUMERIC-WORD]

A sized scalar stored in a `List`, `Map`, `Result` payload, `any` box, fiber result or closure environment is one 8-byte word: a signed integer sign-extended, an unsigned integer zero-extended, a `float32` or `float16` its bit pattern zero-extended. The container tag names the element (`List#i32`, `Gpu#u8`, `[]f16`), so a read recovers the value at its type and `(listGet(xs, 0) ?: toUint8(0)) == toUint8(7)` compares two `uint8`s. The cost of a list element is therefore unchanged; code that needs dense storage uses a buffer.

### Numeric operand constraints — [FLOAT-OPERANDS]

The float-producing branches of `+`, `-`, `*`, `/` and `%` require numeric
operands. Known operands obey [TYPE-NUMERIC-SAME-TYPE], including sized numeric
values. An undecided arithmetic helper carries the default `int`/`float`
requirement through function generalization and each call-site instantiation. The same `fn scale(x) = x * 1.5` can therefore serve integer
and float callers, while `scale("text")`, `scale(true)` and `scale([1])`
fail type checking before code generation. Aliases and higher-order calls
preserve the requirement. Division constrains both operands even when neither
is already known to be float.

Arithmetic operands must be numeric values, not `Result` values. A caller must
match a `Result` or use `?:` to obtain a number before applying an arithmetic
operator. The operator's own fault aborts `Arith`; only `try` makes it a `Result`.

### Floating-point comparison — [FLOAT-COMPARE]

When either operand is NaN, the comparison operators have these results:

| Operator | Result |
| --- | --- |
| `==` | `false` |
| `!=` | `true` |
| `<`, `<=`, `>`, `>=` | `false` |

Consequently `(a != b) == !(a == b)` holds for every float pair. Finite values
and infinities retain numeric ordering; positive and negative zero compare
equal. The backend uses LLVM's unordered-or-not-equal predicate for `!=` and
ordered predicates for the other five operators. Both-flavor truth tables in
`src/osprey/tests/regressions/basics/operators/boolean_consolidated.test.*` pin NaN in
either operand, equality complements, finite controls, infinities and signed zero.

### Internal numeric narrowing — [FLOAT-CONVERT]

The type checker rejects implicit float-to-integer narrowing at every width.
The backend's internal coercion also has defined behavior if a future caller
supplies a float: finite values truncate toward zero, out-of-range values
clamp to the target integer type's bounds, and NaN becomes zero. It emits
`llvm.fptosi.sat.iN.fM` (`llvm.fptoui.sat` for an unsigned target), never
poison-producing bare `fptosi`.
The codegen conversion tests assert this path for signed NaNs, infinities,
both range boundaries, signed zeros and fractional values. These semantics
follow the [LLVM conversion contract](https://llvm.org/docs/LangRef.html#llvm-fptosi-sat-intrinsic).

## `Result<T, E>` — [ERR-RESULT]

```osprey
type Result<T, E> = Success { value: T } | Error { message: E }
type Option<T> = Some { value: T } | None
```

`Option<T>` is an absent value, not a failure: `discardError` and `input()` return it.

`E` is any type: a `string`, a record, a union, another `Result`. **[ERR-PAYLOAD]** Matching `Error { message }` binds the exact value the producer built, on every backend and memory mode. Where nothing settles one side of a `Result`, as in `Error { message: 7 }` alone, the value is read by the side it does say, and never as a value of the other side. Where `E` is `any`, `message` is the value converted to `any`: the arm that selects the value itself selects it here, whatever way the failure took ([TYPE-ANY-REIFIED](#matching-on-type--type-any-reified)).

A `Result` is never unwrapped implicitly and has no `unwrap`: an argument, binding, plain-`T` return, comparison or function-value call keeps the whole `Result` or is rejected. It is consumed only by `match` ([ERR-MATCH](0007-PatternMatching.md#handling-a-failure--err-match)), `?:`, `orDefault`, `discardError` ([ERR-DROP](0007-PatternMatching.md#dropping-a-failure-on-purpose--err-drop)), `andThen`, `mapError` or a user-written `orFail` ([BLOCK-USE-RESULT](0008-BlockExpressions.md#sequencing-results--block-use-result)). The one implicit step runs the other way, a bare `T` promoted to `Success` ([TYPE-VARIANCE-COERCION](#generics-and-variance)). Arithmetic faults abort `Arith` until a `try` ([ARITH-CHECKED](0037-ArithmeticEffects.md#try--arith-checked)).

### Formatting — [ERR-RESULT-FORMAT]

A `Result` prints as `Success(<value>)` or `Error(<error>)`, each side rendered at its own type, and interpolation shows the whole value. It is printable when both `T` and `E` are. Rendering is injective when the payload renderings are, so equal renderings mean equal values.

## Function Types

```ebnf
functionType ::= "(" (type ("," type)*)? ")" "->" type
```

```osprey
(int) -> int
(int, string) -> bool
() -> string
(string) -> (int) -> bool          // higher-order
```

```osprey warns=redundant-annotation
fn applyFunction(value: int, transform: (int) -> int) -> int = transform(value)

let doubler: (int) -> int = fn(x: int) => x * 2

fn createAdder(n: int) -> (int) -> int = fn(x: int) => x + n
```

```osprey-ml warns=redundant-annotation
applyFunction : (int, (int) -> int) -> int
applyFunction (value, transform) = transform value

doubler : int -> int
doubler = \x => x * 2

createAdder : int -> int -> int
createAdder n = \x => x + n
```

Multi-argument calls accept positional arguments or a fully named argument
list, as specified in [Function Calls](0005-FunctionCalls.md).

### Closures — [TYPE-FN-CLOSURE]

A lambda (`fn(...) => expr` or `|x| => expr`) captures every free identifier from its enclosing lexical scope by reference to its value at capture time. Captured bindings are immutable, so by-reference and by-value capture are observationally identical and the implementation MAY choose either. A captured binding outlives the surrounding stack frame: a closure returned from a function remains callable and continues to read the captured values.

The same holds for a lambda whose type is still generic. It has no single closure value and is specialised at each call site, but it reads the bindings it captured where it was written, whether it is called there, from a nested lambda, from a handler arm or from a fiber, and it keeps them alive for as long as it can be called.

Every `Result` has one block shape whatever its `T` and `E` ([TYPE-RECORD-RESULT](#result-fields--type-record-result)). A closure whose only undecided type is the `E` of a `Result` it builds no `Error` for is therefore concrete, and a generic `with`-suite handler value needs no `Result` annotation to compile.

```osprey
fn makeAdder(n: int) -> (int) -> int = fn(x: int) => x + n

let add5    = makeAdder(5)
let add10   = makeAdder(10)
print(add5(3))     // 8
print(add10(3))    // 13

let prefix  = "hello "
let greet   = fn(name: string) => prefix + name              // captures prefix
print(greet("world"))                                         // "hello world"
```

```osprey-ml
makeAdder : int -> (int) -> int
makeAdder n = \(x : int) => x + n               // captures n

add5    = makeAdder 5
add10   = makeAdder 10
print (add5 3)     // 8
print (add10 3)    // 13

prefix  = "hello "
greet   = \(name : string) => prefix + name     // captures prefix
print (greet "world")                                         // "hello world"
```

Closures and named functions are interchangeable wherever their complete
function types match, including iterator callbacks and record fields. A
`Result<T, E>` returned through a function-value call remains a `Result<T, E>`
and must be handled explicitly ([ERR-RESULT](#resultt-e--err-result)).

A function type contains its ordered parameter types and return type. Parameter names are not part of its identity and do not travel with a value assigned to that type. Calls through function values therefore use the argument-slot rule in [CALL-ARGUMENTS](0005-FunctionCalls.md#argument-forms-call-arguments), including calls through record fields.

### Higher-order calls — [TYPE-FN-HIGHER-ORDER]

Any expression with a function type is callable. The callee may be a local,
record field, returned closure, or another call expression; it need not be a
top-level function name. Chained application evaluates one function result per
call, so `makeAdder(1)(2)` calls the closure returned by `makeAdder(1)`.

## Record Types — [TYPE-RECORD]

```ebnf
recordType ::= "type" ID "=" "{" field ("," field)* "}" constraint?
field      ::= ID ":" type
constraint ::= "where" function_name
```

```osprey
type Point   = { x: int, y: int }
type Person  = { name: string, age: int, active: bool }
```

```osprey-ml
type Point =
    x : int
    y : int

type Person =
    name : string
    age : int
    active : bool
```

### One declaration for each name — [TYPE-NAMES-ONCE]

In every flavor, a record or variant declares each field once, a record literal assigns each field once, a union declares each variant once and an effect each operation once. A program declares each type and each effect once. A second one is an error, whatever its type: with two types under one field name, the checker and the generated code could disagree about what the slot holds.

Implemented in `osprey-types/src/repeated_names.rs`. Must-reject: `src/osprey/examples/failscompilation/field_declared_twice.ospo` and its ML, TypeScript, Dart and Python twins.

### A type nothing has decided reads `_` — [TYPE-UNDECIDED-SHOWN]

In every flavor, an error message writes `_` for each part of a type that nothing in the program decides: `[]` is a `List<_>`, and `fn(x) => x` is a `(_) -> _`. The decided parts keep their names, and a number literal reads as the type it will have. The checker's own number for an undecided type, as in `List<t24>`, is never shown.

Implemented by `Type::shown` in `osprey-types/src/ty.rs`. Tested by `osprey-types/tests/promises/undecided_names.rs`, and over every must-reject program by `osprey-cli/tests/examples_compile.rs`.

### Anonymous Records — [TYPE-RECORD-ANON]

A row written without a `type` declaration is an anonymous record. The type
spelling is the declaration's right-hand side, and the value spelling is the
construction form without a head:

```osprey
fn describe(p: { x: int, y: int }) = "${p.x},${p.y}"

let origin = { x: 0, y: 0 }
```

An anonymous record is a type of its own. It becomes a declared record only
where a declared type is written for it ([TYPE-RECORD-CONTEXT](#contextual-record-literals--type-record-context)):
`let origin: Point = { x: 0, y: 0 }`, `sum({ x: 0, y: 0 })` for a declared
parameter, or the constructor `Point { x: 0, y: 0 }`. Bound with no declared
type, `origin` above stays anonymous, and passing it where a `Point` is
expected is a type mismatch. Codegen lays an anonymous record out by sorted
field name and a declared one in declared field order, so accepting it would
need an implicit conversion the language does not make (#405). Inference holds
the same line where a constructed record meets an anonymous row, as when a
parameter's type comes from an anonymous fallback: two records of different
names unify only when codegen lays their fields out in the same order, and
otherwise it is a type mismatch rather than a field read from the wrong slot
(#503). Both are rejected by
`src/osprey/examples/failscompilation/anonymous_record_where_declared_expected.ospo`.
Field keys are **bare identifiers**;
that is what separates a record from a map literal, whose keys are strings,
written literally or computed (`{ "Dave": 28 }`); any other key is rejected
with its type (`src/osprey/examples/failscompilation/map_non_string_key.ospo`). A brace literal with no fields is the
empty map, not the empty record.

ML writes the same nonempty anonymous row with `=` separators: `origin = { x = 0, y = 0 }`. Nested fields and captures retain the actual record layout through projection; an unnamed inferred row must not erase the concrete layout identity needed for a later field access. Both-flavor `record_update_basic` assertions pin this behavior.

### Contextual record literals — [TYPE-RECORD-CONTEXT]

An anonymous record literal takes the declared record type of the context it is written in, in every flavor:

```osprey
type Point = { x: int, y: int }
fn sum(p: Point) = p.x + p.y
fn origin() -> Point = { x: 0, y: 0 }

let annotated: Point = { x: 1, y: 2 }
let total = sum({ x: 10, y: 20 })
let many: List<Point> = [{ x: 5, y: 6 }, { y: 9, x: 7 }]
```

The contexts are declared types, never inferred ones: an annotated binding, a function's declared return type (through blocks and match arms in tail position), a declared parameter of the function a call names, a declared field of a record being constructed, and the elements of a list whose element type is a record. In each, a literal whose fields are exactly the record's is rewritten into that record's constructor before checking and code generation, so both see the record's declared layout and field order. A literal with a missing or extra field stays anonymous and the checker reports the mismatch (`src/osprey/examples/failscompilation/contextual_record_wrong_fields.ospo`). A name shared by two functions is not read as a call context. Regression: `src/osprey/tests/regressions/basics/types/contextual_records.test.osp` and its TypeScript twin.

### Result fields — [TYPE-RECORD-RESULT]

A field of type `Result<T, E>`, in any record or union, stores the whole `Success` or `Error`. Every way of moving the value — a field read, a pattern, an argument, a closure capture, a shared cell, a permitted conversion to `any` ([TYPE-ANY](#the-any-type--type-any)), an update of another field — MUST keep which case it is and its payload.

The native and wasm32 backends use one Result block for every `T` and `E`: a 64-bit success payload word, a byte discriminant and an error payload slot. Each payload keeps its exact value: floats their IEEE bits, booleans their truth value, pointers their ownership and concrete type. An aggregate field holds a pointer to the block.

The `resultRecordCase`, `genericResultRecordCase`, `anonymousResultRecordCase`, `resultTransportCase` and `genericUnionResultCase` assertions in both `record_update_basic` twins pin failure preservation, promotion, nested payloads, erasure, pattern binding and live captures. The cross-flavor IR test pins the common block and bit-preserving float/boolean conversions.

### C ABI record layout — [TYPE-RECORD-C-ABI]

The built-in `HttpResponse` record uses the runtime's C layout, without an Osprey discriminant and with a byte-sized C boolean. Construction, field access, immutable updates, structural and constructor patterns, `any` boxing and native debug inspection must agree on that layout. Updating a field preserves the source and every untouched field. Layout differences cannot change a field's Osprey type or value.

The `httpRecordLayout` assertions in both `record_update_basic` twins exercise reads, boolean and string updates, pattern bindings, preservation of the original and erased-row rendering. Native LLDB-DAP cases inspect every C ABI field by name and exact value.

### Tuples — [TYPE-TUPLE]

A tuple is a row whose field names are the decimal positions `0`, `1`, …, the
same encoding a positionally-declared union payload already uses
([TYPE-UNION-POSITIONAL](0003-Syntax.md#type-declarations)):

A positionally-declared union payload IS such a row, and is what a tuple pattern
reads today — the standalone `(1, "a")` value and its `(int, string)` type
spelling do not parse yet (see the status note below):

```osprey
type Pair = Pair(int, string)

let described = match erased {
    (n, label) => "${label}=${n}"
    _          => "unknown"
}
```

A decimal string is not a valid identifier in either flavor, so a tuple field
cannot be named in source — `pair.0` does not parse. Tuples are read by pattern
matching ([Tuple patterns](0007-PatternMatching.md#tuple-patterns--pattern-tuple)),
which keeps them consistent with the rule that unions and `any` are read by
matching rather than by projection.

A one-element parenthesis is grouping, never a tuple: `(x)` is `x`.

> **Status:** anonymous record *values* construct, project fields and match
> structurally, but cannot be erased into `any` — narrowing selects among
> DECLARED rows, so `let v: any = { x: 1 }` is rejected with
> `declare its row as a named type first`. Tuple *patterns* are implemented in
> both flavors as the positional row spelling; tuple *values* and the
> `(int, string)` type spelling are not, so a tuple pattern today selects a
> positionally-declared record (`type Pair = Pair(int, string)`), plain or
> erased.

### Construction

```osprey
let point  = Point  { x: 10, y: 20 }
let person = Person { name: "Alice", age: 30, active: true }

// Field order at construction is irrelevant
let person2 = Person { active: true, name: "Bob", age: 22 }
```

```osprey-ml
point =
    Point
        x = 10
        y = 20
person =
    Person
        name = "Alice"
        age = 30
        active = true

// Field order at construction is irrelevant
person2 =
    Person
        active = true
        name = "Bob"
        age = 22
```

All fields are required. Missing or unknown fields, or type mismatches, are compilation errors.

### Field Access — [TYPE-FIELD-ACCESS-NON-RECORD]

Direct field access is permitted only on a record value. A `Result`, a union or
an `any` must be matched to a concrete payload or row before field access
([TYPE-ANY](#the-any-type--type-any)).

Field access on a type that can never carry fields — `int`, `float`, `string`,
`bool`, `Unit` — is rejected by the type checker with
`cannot access field '<field>' on non-struct type <type>`, naming the offending
source line. The check is deliberately narrow: `any` unifies with records, a
collection's element may be a record, and an unresolved type variable may still
infer to one, so none of those are rejected here. Without the check, codegen
emitted invalid LLVM and the failure surfaced from `clang` against a temporary
`.ll` file instead of the user's source.

A receiver whose inferred type names a record takes THAT record's layout: for
a generic record the instantiation's layout follows from the declaration
([TYPE-GENERICS-DECL](#generics-and-variance)), wherever the value was constructed,
so two records sharing a field name never make the read ambiguous. Choosing a
record by field name alone is a fallback for an untracked receiver and fails
loudly when two records declare the name. The type checker applies the same
fallback once inference has settled: a receiver that nothing in the program
typed, such as the element of an empty list passed to a generic helper that only
reads its elements' fields, takes the one record that declares the field, so the
helper's closures get a concrete type. A field that several records declare
leaves the receiver unresolved.

```osprey
let n = person.name        // ok

// Result: match before access
match personResult {
    Success { value }   => print(value.name)
    Error   { message: error } => print(error)
}

// Union: discriminate first
let area = match shape {
    Circle    { radius }         => 3.14 * radius * radius
    Rectangle { width, height }  => width * height
}
```

```osprey-ml
n = person.name        // ok

// Result: match before access
match personResult
    Success value => print value.name
    Error error => print error

// Union: discriminate first
area =
    match shape
        Circle radius => 3.14 * radius * radius
        Rectangle width height => width * height
```

Codegen resolves a **named-field** payload by name, never by declaration order, so reordering fields in a `type` cannot silently rebind a pattern. A **positionally-declared** variant ([TYPE-UNION-POSITIONAL](0003-Syntax.md#type-declarations)) has no field names to resolve against and is the one case resolved by index — the binder in column *i* binds payload slot *i*.

### Immutability and Non-Destructive Update — [TYPE-RECORD-UPDATE]

Records cannot be modified. To produce a record that differs in some fields from an existing one, use the update form. The base must be a bound record — a union, a scalar or an erased `any` is rejected (match it first). Each named field is checked as a field read plus an assignment: the field must exist on the record (``The record type `Point` has no field `z`. Use one of its declared fields, or add `z` to the type. ``), the value must be assignable to it, and a field may be written at most once (``This record update assigns field `x` more than once. Keep one assignment of `x`.``; a construction is held to the same rule). An update through a still-generic parameter is deferred to the call that fixes the record, exactly as a `.field` read is, and keeps the assignment rules there: a bare value still fills a `Result` field, any value still erases into an `any` field. Generic records update like any other, including through a generic function. In both flavors the head's spelling decides the form: a capitalised, qualified or type-applied head constructs, a lowercase head updates the binding it names, and both frontends lower an update to the same `Expr::Update`.

The identifier `_` may also name a declared record type. In a construction such as `_ { x: 1 }`, it names that type; it remains a wildcard in pattern position. It never refers to a discarded binding as an update base.

```osprey
let p2 = point  { x: 15 }                // y carried over
let p3 = person { age: 26, active: false }
```

```osprey-ml
p2 = point(x = 15)               // y carried over
p3 = person(age = 26, active = false)
```

### Nested Records

```osprey
type Address = { street: string, city: string, zipCode: string }
type Company = { name: string, address: Address }

let company = Company {
    name:    "Tech Corp",
    address: Address { street: "456 Tech Ave", city: "Sydney", zipCode: "2000" }
}

let companyCity = company.address.city
```

```osprey-ml
type Address =
    street : string
    city : string
    zipCode : string

type Company =
    name : string
    address : Address

company = Company(name = "Tech Corp", address = Address(street = "456 Tech Ave", city = "Sydney", zipCode = "2000"))

companyCity = company.address.city
```

## Union Types

A union type (also "sum type", "tagged union", "discriminated union") declares a closed set of named variants. Each variant is nullary (no payload), carries a record-style named payload, or carries a positional payload ([TYPE-UNION-POSITIONAL](0003-Syntax.md#type-declarations)). Grammar in [Syntax](0003-Syntax.md#type-declarations); pattern-matching rules in [Pattern Matching](0007-PatternMatching.md).

```osprey
type Color  = Red | Green | Blue
type Shape  = Circle    { radius: float }
            | Rectangle { width:  float, height: float }
            | Triangle  { a: float, b: float, c: float }
```

```osprey-ml
type Color =
    Red
    Green
    Blue

type Shape =
    Circle
        radius : float
    Rectangle
        width : float
        height : float
    Triangle
        a : float
        b : float
        c : float
```

A union value carries a runtime discriminant identifying its variant; the compiler emits one branch per variant in any `match`. Field access on a union requires `match` to narrow it to a single variant first.

### Recursive Variants — [TYPE-UNION-REC]

A variant's payload MAY reference the union type itself, either directly or through a built-in collection. Recursive payloads represent trees such as ASTs, file trees, scene graphs, and parsed JSON.

```osprey
type Tree = Leaf | Node { value: int, left: Tree, right: Tree }

type JsonValue =
    JNull
    | JBool { v: bool }
    | JNum  { v: float }
    | JStr  { v: string }
    | JArr  { items:   List<JsonValue> }
    | JObj  { entries: Map<string, JsonValue> }
```

```osprey-ml
type Tree =
    Leaf
    Node
        value : int
        left : Tree
        right : Tree

type JsonValue =
    JNull
    JBool
        v : bool
    JNum
        v : float
    JStr
        v : string
    JArr
        items : List<JsonValue>
    JObj
        entries : Map<string, JsonValue>
```

A recursive union is laid out indirectly — variant payloads referencing the same type, or containing a `List<Self>` / `Map<K, Self>`, MUST be stored behind a pointer so the type's size is finite. Construction, pattern-matching, and field access use the same syntax as other variants. Mutually recursive unions follow the same rule.

## Collection Types

`List<T>` and `Map<K, V>` are immutable runtime collections. Collection
operations return a new value and leave their inputs unchanged. Their builtin
signatures are listed in [Built-in Functions](../runtime/0012-Built-InFunctions.md#collection-functions).

### `List<T>` — [TYPE-LIST]

`List<T>` is a homogeneous indexed sequence. Index access is bounds-checked
and returns `Result<T, IndexOutOfBounds>` ([BUILTIN-LIST-GET](../runtime/0012-Built-InFunctions.md#listgetlist-listt-index-int---resultt-indexoutofbounds--builtin-list-get)).

```osprey
let numbers = [1, 2, 3, 4, 5]            // List<int>
let names   = ["Alice", "Bob"]           // List<string>

// Empty literal cannot infer its element type unless the context provides it
let empty: List<int> = []                // ok
let total = sumOfInts([])                // ok if sumOfInts: (List<int>) -> int

match numbers[0] {
    Success { value }   => print(value)
    Error   { message: error } => print("no element ${error.index} in ${error.length}")
}
```

#### Operations — [TYPE-LIST-OPS]

```osprey
let withSix  = listAppend(numbers, 6)
let reversed = listReverse(numbers)
let combined = numbers + [6, 7, 8]
forEachList(numbers, fn(x) => print(toString(x)))
```

`+` is equivalent to `listConcat`. `listAppend`, `listPrepend`,
`listReverse`, and concatenation return new lists.

#### Patterns — [TYPE-LIST-PATTERNS]

```osprey warns=unused-pattern-binding
fn classify(xs: List<int>) = match xs {
    []                 => "empty"
    [single]           => "one"
    [first, second]    => "two"
    [head, ...tail]    => "many starting with ${head}"
}
```

A list pattern matches exactly the listed length unless its final element is a
rest binder (`...name`). The rest binder receives the remaining `List<T>`.

### `Map<K, V>` — [TYPE-MAP]

`Map<K, V>` is an associative collection. The constructors and map
literals create string-keyed maps, so their concrete public type is
`Map<string, V>`. Iteration order is unspecified.

#### Literals — [TYPE-MAP-LITERAL]

```osprey
let ages = {
    "Alice":   25,
    "Bob":     30,
    "Charlie": 35
}                                                 // Map<string, int>
```

The ML spelling is `["Alice" => 25, "Bob" => 30]`. Use `Map()` in Default
syntax or `[=>]` in ML syntax for an empty map.

```osprey
let scores = Map()
```

Entries are inserted left to right; the last value wins when a literal repeats
a key.

#### Lookup — [TYPE-MAP-LOOKUP]

Index lookup returns `Result<V, string>`:

```osprey
match ages["Alice"] {
    Success { value }   => print(toString(value))
    Error   { message: error } => print(error)
}
```

#### Operations — [TYPE-MAP-OPS]

All operations return a new map and never mutate the receiver.

```osprey
let updated    = mapSet(ages, "Alice", 26)
let withoutBob = mapRemove(ages, "Bob")
let merged     = ages + { "Dave": 28 }
let names      = mapKeys(ages)
let values     = mapValues(ages)
```

`mapMerge` and map `+` are right-biased: the right map wins on duplicate keys.

## The `any` Type — [TYPE-ANY]

`any` holds a value of any type. Every type converts to `any`, so an `any`
parameter accepts values of different static types:

```osprey warns=unused-parameter
fn ignore(value: any) = "ignored"

let a = ignore(42)
let b = ignore("text")
```

The conversion is one-way. A value of type `any` is read only through a
`match`, and every arm that reads it tests the value at run time first. A
match over `any` is never exhaustive, so it requires a catch-all arm
([TYPE-MATCH-EXHAUSTIVE](0007-PatternMatching.md#exhaustiveness-and-unreachable-arms-type-match-exhaustive)).

**[TYPE-ANY-ZERO-COST]** A program that does not use `any` pays nothing for
it. A statically typed value carries no runtime type information: no tag, no
header word, no hidden type argument and no check. A type is reified only
where a value is converted to `any`, and that conversion is the only place a
runtime type tag exists. A change to `any` MUST leave the generated code of
every program that does not use `any` unchanged.

**[TYPE-ANY-INSIDE]** An `any` inside another type, as in `List<any>` or
`Option<any>`, holds boxed values, and a `List<int>` does not. So the two are
different types wherever nothing converts one to the other: in the branches of
an `if` or a `match`, the elements of a literal, `==`, and two arguments that
one type parameter joins. Each is a compile error. A value is converted
where its slot has a written type: an annotated binding, a parameter, a return
type, a field, or a `mut` variable that a handler's arm writes. A field of a
type parameter counts as written where its type argument is, as in
`Held<any> { items: [1] }`. A generic function
returns its return type, so its `List<int>` becomes the `List<any>` it says. A
value read from a record that is not known yet is converted once a call says
what it is: in `fn f(j) = spelled(j.prompt)`, where `spelled` takes a
`List<any>`, `j` may hold a `List<int>`. A fiber makes its value later and a channel passes
on what it was sent, so nothing converts what they hold: a `Fiber<List<int>>` is
never a `Fiber<List<any>>`. Nothing converts what is inside a failure either: a
`Result<int, List<int>>` is never a `Result<int, List<any>>`, and a
`Result<int, any>` is never a `Result<int, string>`. An `Error` built around a
value of any type may stand where the failure is an `any`. An `any` that a type
parameter stands for takes a value of any type, and boxes it, and a field of
type `List<T>` then holds boxes too. A function that takes an `any` may be
called with a value of any type. It is not a function that takes an `int`, so a
list cannot hold both:

```osprey
type Pair<T> = { left: T, right: T }

fn boxed(x: any) -> List<any> = [x]
fn whole(x) -> List<int> = [x]
fn erased(x: any) -> any = x

let written: List<any> = whole(1)
let joined = [boxed("a"), written]
let pair = Pair { left: erased("a"), right: 2 }
```

`[boxed("a"), whole(1)]` does not compile, because no element says which list
the literal holds.

**[TYPE-ANY-NOT-IN-AST]** The AST knows nothing about `any`. It has no node,
field, flag, method or special case for it: to the AST, `any` is a type name
like `int`. Only the checker and code generation give it a meaning.
`osprey-ast/tests/no_any.rs` reads the AST's definition and sources and fails
on a name with `any` in it.

### Turning `any` off — [TYPE-ANY-OFF]

A project turns `any` off in its `osprey.toml`:

```toml
[lints]
any-type = "deny"
```

Then every written type that names `any` is an error in the compiler and the
editor, in every flavor: `dynamic` and `Object` in Dart, `unknown` in
TypeScript and `Any` in Python are the same type. A Clojure file writes no type
and holds every value as `any`, so it is one error. Inference never picks `any`,
so a project without a written one has none. Passing a value to a builtin that
takes a value of any type, such as `print`, writes no type and is allowed. The
rule is `allow` by default and takes every level of
[LINT-LEVELS](0026-DocumentationComments.md#lint-levels-lint-levels).

### Matching on type — [TYPE-ANY-REIFIED]

A value converted to `any` carries a tag naming its exact static type,
type arguments included. An arm `name: T` over `any` selects the value when
its type is `T` and binds `name` at type `T`. Every other value declines the
arm. A literal arm (`0`, `1.5`, `"ab"`, `true`) tests for the literal's type
and then compares the value.

```osprey
type Shade = Light | Dark { depth: int }
type Point = { x: int, y: int }

fn describe(v: any) = match v {
    0                    => "zero"
    n: int               => "int ${n + 1}"
    s: string            => "string of ${length(s)}"
    xs: List<int>        => "${length(xs)} ints"
    ws: List<string>     => "${length(ws)} strings"
    m: Map<string, int>  => "map of ${length(m)}"
    c: Shade             => match c {
        Light          => "light"
        Dark { depth } => "dark ${depth}"
    }
    o: Option<int>       => match o {
        Some { value } => "some ${value}"
        None           => "none"
    }
    p: Point             => "point ${p.x},${p.y}"
    f: (int) -> int      => "function giving ${f(1)}"
    _                    => "other"
}
```

`T` is one of:

| Type | The arm selects |
|---|---|
| `string`, `bool` | a value of that type |
| `int`, `float` and every sized numeric type | a value of exactly that numeric type |
| `List<E>` | a list whose element type is `E` |
| `Map<string, V>` | a map whose value type is `V` |
| `Result<T, E>` | a `Result` of exactly those two types |
| a declared union, with every type argument | a value of that union at those type arguments |
| a declared record, with every type argument | a record with that record's field names, each field of its declared type |
| a function type | a function with exactly that signature |
| `Fiber<T>`, `Channel<T>`, `GpuBuffer<T>` | that handle with exactly that element type |
| `Iterator<int>` | a range. It is the only iterator that is a value: a `map` or `filter` pipeline never leaves the function that built it ([BUILTIN-ITER-FUSION]) |
| a type parameter of the enclosing function, alone or as a type argument | the type each call gives it |
| `Ptr` | a foreign pointer |
| `any` | every value: the arm is a catch-all and binds the value unchanged |

Type arguments nest to any depth: `List<Opt<string>>`,
`Map<string, List<Point>>`, `Result<List<int>, string>` and
`Box<(int) -> bool>` are arm types.

The test is on the exact type. `List<int>` does not select a `List<float>`,
`Opt<int>` does not select an `Opt<string>`, and `int` does not select an
`int32`.

An arm that names a type parameter tests the type the call gives it. A
generic function is specialized for each call, so the arm compares with a
constant like every other arm and the caller passes nothing extra
([TYPE-ANY-ZERO-COST]):

```osprey
fn isA<T>(v: any, like: T) = match v {
    x: T        => "the type"
    xs: List<T> => "a list of it"
    _           => "another"
}

isA(5, 1)        // "the type"
isA(5, "s")      // "another"
isA([1, 2], 1)   // "a list of it"
```

A value holds no payload of a type argument that nothing determined, so it
is a value of every type that fills that argument. The first arm whose type
does selects it:

- An empty list or map (`[]`, `List()`, `Map()`) is selected by the first
  list or map arm.
- A variant with no payload (`None`) is selected by the first arm of its
  union.
- The same holds at any depth: `Some { value: None }` is selected by the
  first `Opt<Opt<T>>` arm, `[None]` by the first `List<Opt<T>>` arm, and
  `mapSet(Map(), "a", None)` by the first `Map<string, Opt<T>>` arm. An
  `Opt<int>` arm selects none of them.
- A variant that gives one type argument of its union and leaves another open
  is selected by the known one. With `type Side<A, B> = L { a: A } | R { b: B }`,
  the value `L { a: 5 }` is selected by the first `Side<int, B>` arm.

Values that share a type say together what it is: the elements of a list, the
entries of a map, the fields of one type parameter and the arms of a `match`.
`[Success { value: None }, Success { value: Some { value: 5 } }]` is selected by
a `List<Result<Opt<int>, E>>` arm and by no `List<Result<Opt<string>, E>>` arm,
because one of its elements holds an `int`.

A partly known `Result` is selected by its known type argument. For example,
`Success { value: 7 }` matches `Result<int, E>` and an `Error` with payload
type `Fault` matches `Result<T, Fault>`, also inside another value: `[Error {
message: 404 }]` is selected by a `List<Result<T, int>>` arm. A fully known
`Result` matches on both arguments.

What is known stays known on every way to the `any`: through a field, a list or
map read, a `match`, `?:`, a fiber's result and an operation's result.

A call can also leave a type parameter open: in `isA(5, None)`, `T` is `Opt<_>`.
No value has the open type, so an arm of `T` selects the values that leave the
same argument open (`None`) and no `Opt<int>`.

An arm tests for every partly known type that its own type fills. A type whose
arguments nest so deep that there are more than 1024 of them is rejected.

A record is selected by its row ([TYPE-ROW](#rows-and-record-type-unification--type-row)):
two declared records with the same field names and field types are the same
row, so an arm naming either selects both.

Calling a function recovered from `any` is effect-checked like any other
call: the checker finds the function's effects from the argument each caller
passes. An argument whose static type is not a function contributes none,
because the arm that would call it declines it. A caller that passes an `any`
whose origin the checker cannot follow is rejected, as it is for every
function value ([EFFECTS-PROVENANCE]). Selecting such a function without
calling it has no such limit.

### Matching on a family — [TYPE-ANY-FAMILY]

An arm that names a generic type without its type arguments selects every
instantiation of it: `xs: List` selects every list, `m: Map` every map,
`r: Result` every `Result`, and `o: Opt` every `Opt<T>`. `f: Function`
selects a function of every signature, unless the program declares a type
named `Function`. The arm proves no
type argument, so the name it binds stays `any`; match it again to read it.

```osprey
fn shape(v: any) = match v {
    xs: List => match xs {
        ints: List<int> => "${length(ints)} ints"
        _               => "a list"
    }
    m: Map    => "a map"
    o: Opt    => "an option"
    r: Result => "a result"
    _         => "other"
}
```

A flavor's type predicate over a dynamic value (`x is List`, `list?`, `fn?`)
is a family arm.

A generic record named without its arguments selects by its row, like a
structural arm. A type that takes no arguments is already exact, so `c: Shade`
is a type arm and binds `c` as a `Shade`.

### What a type arm cannot name

These are rejected at compile time, each with its own diagnostic:

- A handle type without its element (`c: Channel`) and a capability.
- A name that is neither a declared type nor a type parameter of the
  enclosing function.
- A map whose key is not `string`: every map has `string` keys.
- A variant, constructor or list pattern written directly over `any`
  (`Light => …`, `[a, b] => …`). Bind the value with its type first, as in
  `c: Shade`, and match the typed binder.

### Matching on structure

A structural arm selects any record carrying the named fields, whatever its
declared name:

```osprey
let described = match value {
    { message, .. } => message
    { code, .. }    => "code ${code}"
    _               => "unknown"
}
```

Each bound field is itself `any`, so reading it needs its own match. A
scalar, list, map, union, `Result` or function carries no fields, so every structural
arm declines it. Structural arms select among the declared record rows;
converting an anonymous record to `any` is rejected
([TYPE-RECORD-ANON](#anonymous-records--type-record-anon)).

### Reads that are rejected

Every other read of an `any` is a compile error, because nothing tests the
value first: an annotation that recovers a type (`let n: int = value`), an
operator (`value == x`, `value + 1`, `!value`), field access (`value.name`)
and indexing (`value[0]`).

A handle's element is never converted. `Fiber<T>` and `Channel<T>` hand `T`
back through `await` and `recv` unconverted, so a handle with a concrete
element passed where `Fiber<any>` or `Channel<any>` is declared is rejected.
Leave the parameter to inference, or write its element type
(`failscompilation/fiber_any_element.ospo` and its ML twin).

### Printing

`print` and `toString` render an `any` to the same text as the typed value
([BUILTIN-PRINT-FORM](../runtime/0012-Built-InFunctions.md#printvalue-printable---unit--builtin-print)):
records as their row (`{ x: 1, y: "a" }`), unions by variant, lists by
element and a `Result` as `Success(…)` or `Error(…)`. A map renders as
`<map>` and a function or foreign handle as `<handle>`.

> **Status: implemented** on the GC and ARC memory backends in both flavors.
> A converted value is a pointer to a two-word box `{ tag, payload }`. The tag
> is a pointer to a compile-time constant, one per distinct type, so a type
> arm is one pointer comparison. A family arm compares the family word the
> constant holds. A record arm also tests each field and builds the record.
> Pinned by
> `src/osprey/tests/regressions/basics/types/any_checked_scalar_arms.test.osp`
> and `any_partly_known.test.osp` (accepted arms) and, for the rejections,
> `failscompilation/any_narrowing_rules.ospo` with its ML twin,
> `any_type_parameter_arm.ospo` and `any_deep_arm.ospo`. A value with an open
> side is found by `any_open_generic_record.test.osp`.
> Open work is tracked in [the `any` type-matching plan](../../plans/language/any-type-matching.md).

## Type Annotations — [TYPE-ANNOTATION-CHECK]

An annotation constrains inference and is checked against the expression. A
primitive spelling is case-sensitive, so `Int` is not `int`: an unknown
capitalized name is a nominal type, and assigning an `int` to a variable
annotated `Int` is a type mismatch rather than a silent alias.

```osprey
let xs: List<int> = []
fn doubled(n) -> Result<int, ArithFault> = checkedAdd(n, n)
```

Writing `-> int` for `doubled` would be a type error; a return annotation cannot
erase the body's `Result` ([ERR-RESULT](#resultt-e--err-result)).

## Redundant Annotations — [TYPE-ANNOTATION-REDUNDANT]

An annotation the inferrer would have derived on its own carries no
information. It cannot change what the program means — by construction the
solver reaches the same type without it — so it can only go stale, disagree
with the body a later edit produces, and cost a reader a second reading to
confirm it says nothing. Osprey reports every one of them.

**A separate pass.** The check is an analyser of its own, never part of a plain
build, test or run: it re-infers the whole program once per proof, and a build
must not wait for advice. `--analyse` runs it and prints its findings with the
other warnings. `--warnings-as-errors` runs it too and fails on any finding, so
a gate on removable annotations holds. The editor runs it in the background.
Without either flag only the cheap warnings (unused bindings, undocumented
exports) are computed, and `--no-warnings` computes none.

**The rule.** A written type is *redundant* when erasing it leaves the solved
type unchanged. Redundancy is not a syntactic property and cannot be decided by
reading the annotation: `string -> int -> string` is redundant on one function
and load-bearing on the next. It is decided by inference, and only by
inference.

**The decision procedure.** Replace the annotations under test with fresh type
variables, solve, and generalise. Compare every type the solver publishes to
the types it published for the untouched program, up to renaming of bound type
variables. Equal ⇒ redundant. Different, or no solution ⇒ the annotations were
constraining something and are kept.

A flavor's frontend can read an annotation before inference. In Python flavor,
`return None` is `Unit` under `-> None` and `Option.None` without it, so the body
that inference sees already depends on it. Such an annotation is kept. A `-> None`
that no `return None` reads is judged like any other.

The comparison includes local, lambda, and list types, declared binders,
operation and handler instantiations, and generalized field or callable
constraints. It also preserves each dotted call's selected field, free
function, or deferred selection rule ([BUILTIN-STRING-UFCS]). Matching only
the enclosing function's parameter and return types is insufficient: removing
an annotation must not change a callback's requirements or the implementation
selected by a call with the same result type.

**Redundancy is a property of a set, not of one annotation.** Annotations pin
each other. In `fn pick(a: int, b: int) -> int = match a <= b { ... }` the body
only compares, so nothing forces `int` except the annotations themselves — and
each one alone is removable, because the other two still hold the type down.
Judged one at a time, all three report; delete all three and `pick` generalises,
which is a different program. A reader acts on the whole list, so the whole list
is what gets solved for: the rule reports a set it has verified can be deleted
together, growing it in source order and dropping any annotation that stops
being removable alongside the ones already reported. What it reports is
therefore always true of the report as a whole — delete every warning it gives
you and the program's types are unchanged.

The same coupling is why a lowered signature is judged whole. ML writes a
signature as one arrow type, and lowering splits it across a parameter, a
curried function-typed return and a nested lambda holding the rest. Those
fragments hold each other up, so judging them apart reports a header that
cannot be deleted at all — four warnings for one line, one of them blaming a
`<lambda>` for a parameter the reader named. Fragments of one written type are
one unit: judged together, erased together, and reported once.

An ML header that also declares generic binders or an effect row is retained.
The current erasure pass removes type constraints, not those declarations, so
it cannot prove that deleting such a header preserves the complete contract.
An inline parameter annotation alongside a standalone header remains a separate
constraint: both are checked, disagreement is rejected, and removing either
annotation leaves the other present.

```mermaid
flowchart LR
  A["written annotations"] --> B["erase the whole set → fresh vars"]
  B --> C["infer + generalise"]
  C --> D{"solved types, constraints<br/>and dispatch vs baseline"}
  D -- "equivalent" --> E["the set is redundant — report it"]
  D -- "differs, or no solution" --> F["drop the last one and retry"]
  F --> B
```

**Where it applies.** Function parameter annotations, function return
annotations, lambda parameter annotations, and binding annotations, in both
surfaces ([FLAVOR-BOUNDARY]). Both use the same type-equivalence rule. An ML
`f : string -> int` header is one source annotation; a Default
`fn f(x: string) -> int` contains two independently removable annotations.
Their diagnostic counts therefore need not match.

```osprey-ml warns=redundant-annotation
(** Both slots are inferred as string from concatenation. *)
decorate : string -> string
decorate text = text + "!"

(** Kept: the empty literal constrains nothing on its own. *)
seen : List<int>
seen = []
```

**What is never redundant.** Five constructs carry types as part of their
declaration rather than as a constraint on an inferred one, and no annotation
in them is ever reported:

- an exported module member's signature: its parameter, return and header annotations are the module's API, consumed by projects the analysis cannot see. Whether one program still needs them says nothing about the next, so they are held fixed while the rest is judged. Annotations inside the member's body, and the signatures of private members and namespace-level functions, are judged as usual;
- a `signature` block's members ([MODULES-SIGNATURE](0025-ModulesAndNamespaces.md#signatures-modules-signature)) — a signature *is* the module's public contract. Elaboration copies a signature's types onto the members that left them off, and it marks every type it supplies, so a member that wrote nothing is never blamed for the copy. A member that *writes* the same type again is judged like any other function: that duplicate is a real line, and deleting it changes nothing;
- record field declarations and union variant payloads, whose types are their definition;
- `extern` and foreign declarations ([Foreign Function Interface](../compiler/0019-ForeignFunctionInterface.md)), which have no body to infer from;
- an annotation whose erasure changes a type variable's constraints or its relationship to a declared binder.

Types inserted by module-signature elaboration are compiler-generated constraints and never receive a redundancy warning. A written annotation in a private member's body or signature is checked normally, even if its spelling equals the module's signature; an exported member's signature is held fixed as above. The compiler records this provenance when it inserts a constraint; matching member names or type spellings is not evidence that an annotation was generated.

An annotation that would erase a `Result` is not redundant either — it is a
type error ([ERR-RESULT](#resultt-e--err-result)), reported as one.

**An ill-typed program reports none.** The types inferred for a program that
does not typecheck are the checker's best effort at code it has already
rejected, and no comparison drawn from them would be trustworthy. Type errors
come first; the redundancy pass runs on programs that pass.

**Severity.** The diagnostic is a **Warning**. It changes no exit code and no
generated code: a program whose only diagnostics are redundant annotations
compiles and runs exactly as it did. Severity is fixed today and becomes
configurable per rule; the rule identifier is `redundant-annotation`, and it is
that identifier a future configuration names.

**The message** identifies the written annotation and prints the type inference
derives without it. There is one line per written annotation the rule judges:

```
The type `string` on parameter `key` of `numField` is not needed because Osprey already infers it. Remove it.
The return type `string` on `numField` is not needed because Osprey already infers it. Remove it.
The type `List<int>` on `seen` is not needed because Osprey already infers it. Remove it.
The type signature on `decorate` is not needed because Osprey already infers `(string) -> string`. Remove it.
The type signature on `combine` is not needed because Osprey already infers `(int) -> (int) -> int`. Remove it.
```

The last shape is one whole curried signature. Its nested arrows are preserved:
`int -> int -> int` takes one argument and returns another function, whereas
`(int, int) -> int` takes two arguments in one call. These types have different
call conventions and diagnostics must not flatten one into the other.
ML spells a signature as a single arrow
type on its own line, and lowering splits it across a parameter, a curried
function-typed return and a nested lambda holding the rest. Those fragments are
one written line: they are judged together, erased together, and reported once,
naming the function. Judging them apart is not merely noisier, it is wrong —
each fragment looks derivable while the others still hold the type down, so a
header that cannot be deleted gets reported anyway.

An annotation written on an anonymous function names `<lambda>` as its owner;
an implicit curry lambda is not a written anonymous function. A name that
assembly mangled is reported in its source spelling
([MODULES-ABI](0025-ModulesAndNamespaces.md#name-mangling-and-abi-modules-abi)),
so `bank::Api::json` is never shown as its encoded symbol.

Every front end reports it: `osprey build` and `osprey FILE --check` on stderr,
grouped by source file under an aligned `line:column` gutter and closed by a
count and the rules that raised it; and the language server as a Warning
diagnostic spanning the written annotation ([LSP-DIAGNOSTICS](../tooling/0020-LanguageServerAndEditors.md#diagnostics-lsp-diagnostics)). An ML signature range starts at the signed name and ends after its final type token, excluding the newline. An inline annotation range includes its `:` or `->` and its type. The source parser records these ranges; diagnostic wording is never parsed to recover an edit.

The editor offers **Remove redundant type signature** for a standalone ML header and **Remove redundant type annotation** for an inline constraint. The edit removes only that proven redundant annotation. It preserves function bodies, parameter names, separators, comments and exports. A comment-free ML header line is removed completely; comments within or beside a header remain. An `export` on a removed header is transferred to the definition so visibility is unchanged. **Remove all redundant type annotations** applies the already-proven jointly removable set in the current document. Necessary annotations, generic/effect declarations and foreign contracts have no deletion action.

For an assembled project, the compiler chooses the safe set for all of the project's own files. The editor chooses it for the annotations of one open file, with every other annotation kept ([LSP-PROOF-IDLE]), so its edits are safe without touching another file. The editor checks current open source buffers when deciding the set. Each action is checked again when requested and carries the document version it was computed from; the VS Code extension rejects a cached action after the checked source changes. See [LSP-CODE-ACTIONS-ANNOTATIONS](../tooling/0020-LanguageServerAndEditors.md#annotation-quick-fixes-lsp-code-actions-annotations).


## Redundant callbacks `[TYPE-WARNINGS-CALLBACKS]`

The analyzer reports `redundant-callback` for an anonymous zero-argument lambda passed directly to a proven callable handler or a relay that only invokes its callback. The lambda must only call a known zero-argument function, and passing that function directly must preserve the inferred types and effect requirements.

```osprey warns=redundant-callback
fn work() = 41
fn relay(callback) = callback()
print(relay(|| => work())) // warning: pass `work` directly
```

Write `print(relay(work))` to remove the wrapper. The same rule applies to `\() => work ()` in ML syntax. The diagnostic names the replacement: `This callback only wraps ` followed by the function name in backticks and `, which already takes no arguments. Pass ` followed by the function name in backticks and ` directly.`. The CLI reports the source location; the editor shows a Warning and marks the wrapper unnecessary. Warnings do not change generated code or exit status.

This is a conservative simplification. A callback that supplies arguments, performs additional work, installs a handler, or reads a mutable or shadowed callee is not reported. Stored callbacks and consumers that could retain the callback are excluded. Comparing functions is a compile error ([BOOL-EQUALITY](0009-BooleanOperations.md#what--and--compare-bool-equality)), so no comparison can observe whether a wrapper was removed. Both the consumer and the forwarded function must resolve to unambiguous immutable declarations. Explicit lambda return constraints, unresolved generic types, and contexts that adapt the callback's result representation are also excluded. Unrelated comparisons, interpolation and foreign declarations do not suppress the rule.

A handler still needs a callback to delay execution until its scope is installed: `policy(work)` preserves that delay. `policy(work())` does not.

## Repeated literals `[TYPE-WARNINGS-REPEATED-LITERAL]`

A string of 12 or more characters, or a non-empty list of literals spelled in 12 or more characters, written 3 or more times in one source file is a constant that was never named. Every copy must change together, and a missed copy drifts silently. The compiler's warning listing and the language server report `repeated-literal` once per literal, at the statement that holds its first use, with how many times it is written:

```osprey warns=repeated-literal
fn refused() = "connection refused"
fn retry() = "connection refused"
fn report() = "connection refused" // warning: The literal `"connection refused"` is written 3 times in this file. Name it once as a constant and use that.
```

Write `let refusal = "connection refused"` once and use the name. Literals in patterns are not counted, because a pattern cannot name a constant. Neither are the words a flavor adds while it lowers a file, such as the name of a Clojure function or keyword, because they stand nowhere as a string. Two literals that differ in any character are different literals. A message quotes at most 32 characters of the literal. The count is per file as written, before project assembly, so two files that each write a literal twice are not reported. Implemented in `osprey-types/src/repeated_literal.rs`.

## Consecutive prints `[TYPE-WARNINGS-CONSECUTIVE-PRINT]`

Osprey writes one interpolated `print` where other languages write a run of them: the output is one value the reader sees whole. Two or more `print` calls in a row, with no other statement between them, at the top level, in a namespace or in any block (a block's trailing value included), are one `consecutive-print` warning at the first call of the run, in every flavor:

```osprey
print("total")
print("${total}") // warning (at the line above): 2 `print` calls run in a row. Join them into one `print` that uses string interpolation.
```

Write `print("total\n${total}")`. A `print` separated from the next by any other statement starts a new run. The compiler's warning listing and the language server both report it (`osprey-types/src/consecutive_print.rs`).

## Closing runs `[LINT-NESTING-LAMBDA]`

Code that ends in a pile of closing brackets is nested too deep to read: a callback pyramid always ends in one, and the same steps written as `use` lines ([BLOCK-USE]) never do. Eight or more `)`, `}` or `]` on one line, with only spaces between them, are one `closing-run` warning at the first bracket, in the Default and ML flavors:

```osprey
fn chain(n) = andThen(step(1, n), fn(a) => andThen(step(2, a), fn(b) => andThen(step(3, b), fn(c) =>
    andThen(step(4, c), fn(d) => andThen(step(5, d), fn(e) => andThen(step(6, e), fn(f) =>
        andThen(step(7, f), fn(g) => Success { value: a + b + c + d + e + f + g })))))))
// warning (at the `}`): 8 brackets close here at once, so this code nests 8 levels deep. Flatten its callbacks into `use x <- f(...)` lines and give its inner values names.
```

Write each step as `use a <- andThen(step(1, n))` on its own line. Deeply nested data is reported the same way (`[[[[[[[[1]]]]]]]]`); name its inner values. Brackets in strings and comments are text and are not counted. Closers split over two lines are two runs, so layout that puts each closer on its own line is not reported. The Python and TypeScript flavors keep their own bracket conventions and are not checked. The compiler's warning listing and the language server both report it (`osprey-syntax/src/closing_runs.rs`, `osprey-types/src/source_warnings.rs`). The Result plan makes it an error once the tree has no runs left.

## Unused symbols `[TYPE-WARNINGS-UNUSED]`

A program that passes type checking reports a Warning for each unread lexical binding below. Unused `Result` bindings, parameters, statements and `Error` payload bindings are reported by [ERR-LINT-UNUSED](0008-BlockExpressions.md#discarded-values-block-discard) (`allow`, `warn`, `deny`, default `warn`). Ordinary warnings do not change compilation, evaluation, generated code or exit status. The CLI includes them in the same source-grouped listing as redundant annotations; the editor reports the same rule and message on the written identifier and marks it unnecessary.

| Rule | Binding | Message |
| --- | --- | --- |
| `unused-variable` | A local `let` or `mut` whose value is never read | ``The variable `x` is never used. Remove it.`` |
| `unused-parameter` | A function or lambda parameter never read by its body | ``The parameter `x` is never used. Remove it, and the argument from every call. Only if the signature must stay, rename it `_x`.`` |
| `unused-pattern-binding` | An unread match or select pattern binder | ``The pattern binding `x` is never used. Remove it from the pattern. Only if the pattern must keep that slot, write `_` there.`` |
| `unused-handler-parameter` | An unread effect operation argument in a handler arm | ``The parameter `x` of handler `E.op` is never used. Remove it. Only if the operation's signature requires it, rename it `_x`.`` |

Usage is resolved by lexical binding identity. A shadowing declaration cannot count as a read of the outer binding. The initializer of `let x = x` reads the previous `x`, before introducing the new one. Captures in nested functions, handlers and spawned fibers count as reads. Assignment to a mutable local alone does not read it. Pattern names belong to their own arm; a name used in another arm cannot discharge its warning. Reading an actual callable field does not read a same-named free function.

Names beginning with `_` explicitly opt out. Module and top-level declaration names are excluded because they can be used through exports or native entry points; a private module member is checked by [TYPE-WARNINGS-UNUSED-PRIVATE] instead. Parameters in their function bodies are still checked. Pattern binders inside a top-level expression remain local to that expression and are checked normally. Foreign declarations, effect operation declarations and signature members have no body to analyze and do not receive unused-parameter warnings. Compiler-generated curry or annotation-checking bindings are not user declarations and must not be reported as unused variables. An invalid program receives no speculative unused-symbol warnings.

A method's receiver parameter `this`, which the Dart flavor adds to every lowered instance method, is part of the calling convention: it is never reported as an unused parameter.

Unused warnings offer no automatic deletion: an unread binding can still evaluate an effectful initializer, and a parameter can be part of a call contract. Removing either would require a separate proof.

### Bundled library code is not the user's `[TYPE-WARNINGS-BUNDLED]`

Code the compiler bundles or synthesizes into a program is the compiler's, not the user's, so no lint reports it: no redundant annotation, unused binding, namespace-folder spread warning or undocumented export in it ever reaches the user. Today that covers the Dart flavor's `dart_core` namespace (`dart:core` and `dart_core::Errors`, even when emitted across multiple folders) and every type annotation synthesized by Dart lowering (mutable-store runners `__store`/`__acc`/`__item`, cascades `__dart#cascade`, typed list/cast/nullable helpers, lowered receivers and constructor helpers, #664, #687), and the Clojure flavor's runtime and library, whose top-level names stand in `clojure_core`. Diagnostics always render types and symbols in source form, never internal `__osp_…` linkage names.

## Unused private module members `[TYPE-WARNINGS-UNUSED-PRIVATE]`

A module is a closed boundary. The compiler reports one `unused-private` warning at each unreachable private function and each unread private value, in every flavor:

```osprey warns=unused-private
module Cart {
    fn orphan(x) = x * 2 // warning: The private function `Cart::orphan` is never used. Delete it.
    export fn total(x) = x
}
```

Function reachability starts at exported definitions, initializers, and nested modules. It follows each referenced private function through the other functions its body names, so an isolated recursive group is reported. An identifier, path segment, field, method or updated record of the same spelling counts as a reference. A private value is reported when no expression names it. A Python-flavor file exports the names in `__all__`. Exported items, top-level declarations, types, and modules ascribed a signature are outside this check. The compiler and language server share the pass in `osprey-types/src/unused_private.rs`. The tracked-program check treats these warnings as failures ([CI-PROGRAMS-COMPILE]).
