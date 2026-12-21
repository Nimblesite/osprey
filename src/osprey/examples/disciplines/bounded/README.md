# `@osprey/bounded` — the reference interval discipline

`bounded` is the second reference discipline of [spec 0050](../../../../../docs/specs/language/0050-TypeDisciplines.md#reference-disciplines-types-discipline-reference): a deliberately small checker that reads an integer interval annotation, holds every call site inside the module to it, and erases the module to plain `int`. It is a template, not a product: a real discipline grows from here outside `src/toolchain/crates/`.

```osprey-ml
// osprey: types=bounded

namespace demo

module Percent
    // @bound p in 0..100
    export scale (p, total) = intDiv (total * p, 100)

    export half total = scale (50, total)
```

## What it checks

A **bound annotation** is a comment line directly above a function definition:

```text
// @bound <parameter> in <lo>..<hi>
```

A line that opens with `@bound`, `@requires` or `@ensures` in any letter case and is not a valid annotation is a `bounded/contract` error at that line, never a comment: a backwards range, an endpoint that is not an integer literal, a missing `in` or `..`, a name that is no parameter of the function, a parameter bounded twice or bound again by the body, a line shared with code, or a line above no function.

Several annotations may precede one definition; each bounds one parameter, and the interval is inclusive. The annotation applies to the next definition in the file — `name (a, b) = …` or `name a = …` at the top level of a module or namespace.

An **argument expression** at a call site is one of:

- an integer literal, including a negative one: `150`, `-5`;
- a parameter of the enclosing function **when that parameter is itself bounded**;
- `a + b`, `a - b` or `a * b` of such expressions;
- any of those in parentheses, or under a unary minus.

Literals are point intervals, bounded parameters keep their declared interval, and `+`, `-` and `*` use interval arithmetic (`[lo, hi] * [lo, hi]` is the hull of the four corner products). A multiplication or addition whose endpoint overflows `int` is treated as unbounded rather than guessed.

Every call to an annotated function, where the callee parameter carries a bound, is checked:

- the interval is inside the bound: the call is accepted;
- the interval is outside the bound: `bounded/out-of-range` with the computed interval, the declared bound and the line and column of the call;
- no interval can be established: `bounded/unknown` (`argument `x` to `f` has no bound`).

Parameters of the callee that carry no bound are not checked, so `scale (50, total)` above passes even though `total` is unbounded: only `p` is annotated.

## Effect contracts

An effect operation takes the same intervals as comment lines directly above it ([VERIFY-EFFECTS](../../../../../docs/specs/language/0058-ContractsAndVerifiedCode.md)):

```osprey-ml
    export effect Ledger
        // @ensures result in 0..100
        withdraw : int => int

    effect Till
        // @requires amount in 0..100
        // @ensures result in 0..10
        take : int => int
```

- `// @requires <name> in <lo>..<hi>` bounds the operation's parameters in order: the first line bounds the first parameter. Every `perform` in the module passes arguments inside the bound, and a handler arm may rely on it for its own parameters. A contract bounds every parameter or none, names no parameter twice and has at most one `@ensures`: anything else is a `bounded/contract` diagnostic, so a line can never land on the wrong parameter unnoticed. An arm that binds its parameter's name again (a `let`, a pattern, a lambda) loses that parameter's bound for the whole arm.
- `// @ensures result in <lo>..<hi>` bounds what a `perform` returns, so `scale (perform Ledger.withdraw n, total)` is accepted. Every handler arm must keep it: the argument of each `resume` in the arm, or the arm's own value when it resumes nothing. An arm of a `control` operation that never resumes aborts and answers nobody.
- An **exported** effect that promises a result is guarded: the response tags it in `effect_disciplines`, and the compiler refuses a handler for it in any module `bounded` did not check ([VERIFY-EFFECTS-ANYWHERE]). `../bounded_effects_roundtrip` proves both refusals end to end.
- `@requires` on an exported effect is refused (`bounded/contract`): performers outside the module are not checked, so no handler could rely on it. Keep the effect private, or promise only a result.
- A handler for an effect an *import* guards is refused: its contract is known only to the module that declares it.
- A contract line above no operation, or an `@ensures` that bounds anything but `result`, is `bounded/contract`, never a comment that silently does nothing.

A bound belongs to the name it was declared on. Code that binds the name again (a lambda parameter, a `let`, a handler arm) loses the bound for the whole function.

## Every flavor, every caller

The rules are the same in every flavor, because the checker reads the canonical AST. The marker and the annotations stand behind the flavor's own comment marker (`# osprey: types=bounded` and `# @bound p in 0..100` in Python flavor), and the erased module is answered in the flavor of the request. The suite runs a Python, a TypeScript and a Default module through the same accept and refuse cases as the ML ones.

A bound on an **exported** function holds for every caller ([TYPES-DISCIPLINE-FACTS], [#603](https://github.com/Nimblesite/osprey/issues/603)). The accepted response promises each exported bound in `facts`; the compiler hands those facts to every module that imports the function, whatever its discipline or flavor, and sends that module back to this checker in `caller` mode. The caller's calls are judged exactly as calls inside the module are, under every name it calls the function by: `Percent::scale`, an alias's `P::scale`, a member import's `scale` or `halved`, or Python's `Percent.scale`. A module of another discipline has no bounds of its own, so its `// @bound` lines promise nothing and only literals and arithmetic on them are known: anything else is `bounded/unknown`. `../bounded_roundtrip`'s `cross-range` and `cross-unknown` twins prove both refusals end to end.

A checked module may import any module of its project: the compiler signs the erased module with the modules it imports ([TYPES-DISCIPLINE-SIGNED]).

## Erasure and the response

The erased module is the source with the annotation lines removed and the marker rewritten to `// osprey: types=hm` (`# osprey: types=hm` in Python flavor). The checker answers with an empty `signature`: the compiler signs the erased module itself, with the modules it imports, so a checker never carries a second inference and never runs the compiler. An accepted response is `{version, result:"accepted", signature:"", erased:{flavor, source}, diagnostics:[], facts:{Module: "[...]"}}`, `facts` present only when the module exports a bounded function; a `caller` answer carries no signature and no erased module. A rejected one is `{version, result:"rejected", diagnostics:[{code, severity, line, column, message}]}`. Codes are unprefixed: the compiler prints them as `bounded/<code>`.

Any internal failure, such as a request that is not one JSON object, is a rejection with one `bounded/internal` diagnostic, exit status 0 and never an empty standard output.

## What it reads, and what it leaves out

The checker reads the module's canonical AST (`module.ast` of the request, [TYPES-DISCIPLINE-PROTOCOL-AST](../../../../../docs/specs/language/0050-TypeDisciplines.md)), never its text: a function is a `Function` node, a call is a `Call` node, and an argument is the expression node the frontend parsed. The comments beside the AST give the annotations, and a `// @bound` comment counts only when it stands alone on its line. A request with no AST is refused with `bounded/internal`.

Every use of a bounded function's name is judged:

- a call is checked argument by argument, nested calls included (`scale (scale (150, 1), 2)` reports the inner call at its own column);
- the name passed as a value (`mapList (xs, scale)`) is `bounded/unknown`: whoever calls it later is out of sight;
- the name inside a comment is not a use.

A call node carries no position of its own, so the checker places the n-th use of a name at the n-th whole-word occurrence of that name outside comments. When the two counts differ (a string literal that spells the name, say) every use of that name is reported at the function it sits in instead of a guessed column. The verdict never depends on the text.

It still does not:

- resolve scope: a call is matched by the bare name, so a local binding that shadows a bounded function's name is read as a use of it, and two modules of one file that define the same name share one bound set;
- bound an argument beyond the arithmetic above: a nested call, a record field, a `match` or a string interpolation as an argument is `unknown` (`argument 1 to `f` has no bound`), so the call is rejected, never silently accepted;
- read a call with named arguments: it is an arity mismatch, so it is rejected;
- narrow a value by a check already made: inside `match n >= 0 && n <= 127`, `n` is still unknown;
- track any operator other than `+`, `-`, `*` and unary minus;
- evaluate arithmetic at run time: an argument that is a bounded parameter *plus* a bounded parameter is bounded, but the values it actually takes are not.

## Layout

| Path | What it is |
| --- | --- |
| `osprey.toml` | the package, the `[discipline]` table, and this package's own suite project |
| `src/` | the checker project: one file per module, with `src/main.ospml` the entry |
| `tests/main.ospml`, `tests/checks.ospml` | the suite entry and the seam assertions, run by `osprey test src/osprey/examples/disciplines/bounded` |
| `tests/rate.ospml` | a module marked `// osprey: types=bounded` that the suite's own build checks |
| `tests/protocol.ospml` | the protocol cases: in-range, out-of-range, sum, product, unknown, nested calls, effect contracts and guards, annotation parsing, erasure and the exact JSON answers |
| `tests/shell.ospml` | the quoting the suite drives the built checker with on every host |

The checker is a project directory because the compiler builds a checker with `<compiler> <checker-directory> --compile`, exactly like any other project: `src/main.ospml` is the entry and each module of the checker lives in its own file under `src/`. Its suite therefore reaches the discipline the same way a user does: `tests/rate.ospml` is checked by the `src/` project during the suite's own build, and `tests/protocol.ospml` drives the checker binary that same build produced, one request per case, holding each answer to a byte-exact golden. It looks for the package beside the working directory the suite was started in, so run the suite from the checkout root or from the package directory. The compiler cannot run a suite inside the checker itself: naming `test` links the TAP reporter, which writes its plan after the response and would break the one-line protocol.

The checker never runs the compiler, so every protocol answer is deterministic. The compiler's signing of the erased module and its `caller` requests are proven end to end by `../bounded_roundtrip` in `_test_disciplines`.

## Running it

```bash
./target/release/osprey test src/osprey/examples/disciplines/bounded
./target/release/osprey src/osprey/examples/disciplines/bounded_roundtrip --run --memory=gc
```

The roundtrip project in `../bounded_roundtrip` is the end-to-end proof: an `hm` entry source links a module the discipline checked, under GC, ARC and wasm32, and an out-of-range variant of the same module is rejected with its golden stderr.
