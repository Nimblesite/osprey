# Introduction

Osprey is a statically typed functional language built around algebraic effects. Application code requests typed operations; handlers supply their implementation. Osprey compiles through LLVM to native code, WebAssembly, and C ABI libraries for iOS, macOS and Android. Default (`.osp`), ML (`.ospml`), [Python flavor](0041-PythonFlavorSyntax.md), [TypeScript flavor](0054-TypeScriptFlavorSyntax.md) and [Dart flavor](0057-DartFlavorSyntax.md) lower to `osprey_ast::Program` before type checking and code generation. Their shared language and flavor-specific boundaries are defined in [Language Flavors](0023-LanguageFlavors.md). Python flavor implements a documented subset of Python syntax; CPython libraries use the separate [interop boundary](../platforms/0042-PythonInterop.md).

## Language shape

- Callable algebraic-effect handlers: `handler E { ... }` creates a reusable handler, and `h(work)` runs a callback under it. `handle E { ... }` handles the rest of its block.
- Hindley-Milner inference with optional, constraining type annotations.
- Immutable bindings and explicit mutable bindings.
- Expression-oriented branching through `match`, ternaries, and the Default
  flavor's `if`/`else` expression.
- Checked operation requirements and explicit value/control operation modes. The [effects contract](0017-AlgebraicEffects.md) defines scoped rows and continuation semantics; [the effects plan](../../plans/safety/algebraic-effects-and-structured-concurrency.md) distinguishes current support from unfinished requirements.
- `Result<T, E>` values for structured failures.

## Guarantees you can define yourself

Other languages with verified guarantees build one contract syntax and one proof system into the language. In Osprey a guarantee system is a package: it brings its own notation, rules and checker, one package serves every flavor, and the editor supports it with IntelliSense. Use Osprey's, or write your own without changing the language. Contract: [TYPES-DISCIPLINE-PLUGGABLE](0050-TypeDisciplines.md#guarantees-are-pluggable-never-baked-in-types-discipline-pluggable).

## Failure safety — [FAILURE-EXPLICIT]

Every failure appears in the static type as `Result<T, E>` or as a typed abort in the effect row. See [`Result`](0004-TypeSystem.md#resultt-e--err-result).

Osprey has no panic, abort or exit operation, and none may be added: no
builtin, prelude function, runtime entry point or `extern` binding may end the
program in place of returning an error. Source that binds a native function
which panics, aborts or exits violates this rule wherever it appears,
including published packages.

`[ENTRY-EXIT-STATUS]` A program ends by returning. When a user-written `main`
yields an `int`, that value is the process exit status, truncated by the
operating system to its status width; any other `main` and a program without a
`main` exit `0`. A failed test outranks `main`'s status ([TESTING-EXIT]).

`try` turns a sealed `Arith` abort into a `Result`; `?:` supplies an explicit
fallback ([ARITH-CHECKED](0037-ArithmeticEffects.md#try--arith-checked); proved across all five flavors in [`TrySurfaceProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/TrySurfaceProofs.lean) and [`DocAuditProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/DocAuditProofs.lean)).

Raw foreign declarations may expose a C integer status as ABI data. Safe
Osprey-facing APIs MUST translate a failing status into `Result` or a typed
effect before returning it to ordinary language code.

## Runtime and platforms

- Fibers and typed channel communication.
- Native builds use tracing GC by default; Perceus ARC tracks shared owners. Compile-time ownership checks moves and borrows and rejects unproved transfers. See the [ownership contract](../compiler/0018-MemoryManagement.md#compile-time-ownership-mem-ownership-static).
- Native C interoperability and built-in HTTP and WebSocket runtimes.

Each later chapter states narrower availability or platform limits beside the
feature it specifies.
