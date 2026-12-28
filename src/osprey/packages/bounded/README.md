# `@osprey/bounded` — the reference interval discipline

`bounded` is the shipped interval discipline of [spec 0050](../../../../docs/specs/language/0050-TypeDisciplines.md#reference-disciplines-types-discipline-reference): a checker that reads integer interval annotations (`@bound`, `@requires`, `@ensures`), checks every call site across modules and packages by interval arithmetic and branch narrowing, and erases the module to plain `int`. [A test](tests/rules.ospml) holds each interval rule to the numbers themselves, on every pair of small intervals and at the ends of `int`. No proof covers them for every `int` yet.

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

A line that opens with `@bound`, `@requires` or `@ensures` in any letter case and is not a valid annotation is a `bounded/contract` error at that line, never a comment: a backwards range, an endpoint that is not an integer literal, a missing `in` or `..`, a name that is no parameter of the function, a parameter bounded twice or bound again by the body, a line shared with code, or a line above no function. `@law` and `@demands` are contracts `bounded` does not check, so it refuses them too.

Three more lines are `bounded/contract` errors, because their author meant a contract and nothing would check it ([#850](https://github.com/Nimblesite/osprey/issues/850)):

- a word one slip from a contract word: one letter added, dropped, changed or swapped, or up to two letters on the end (`@bounds`, `@bounded`, `@require`, `@ensure`). The message names the word to write.
- a contract word that opens a line of a doc or block comment (`/// @bound p in 0..100`, `(* @bound p in 0..100 *)`, `## @bound p in 0..100` in Python flavor). Only a line comment is read.
- a whole contract line without its `@` (`// bound p in 0..100`): a contract word, one name, `in` and a range, with nothing after it.

A comment that only mentions a contract word in prose stays a comment.

Several annotations may precede one definition; each bounds one parameter, and the interval is inclusive. The annotation applies to the next definition in the file — `name (a, b) = …` or `name a = …` at the top level of a module or namespace.

An **argument expression** at a call site is one of:

- an integer literal, including a negative one: `150`, `-5`;
- a parameter of the enclosing function **when that parameter is itself bounded**;
- a `let` that is bound once, or an exported module constant, whose value is such an expression;
- `a + b`, `a - b`, `a * b` or `a % b` of such expressions (`%` only for a left side that is never negative and a right side that is at least 1);
- a call of a function that carries `@ensures`, or a `perform` of an operation that does;
- a call of `satAdd`, `satSub`, `satMul`, `min`, `max`, `length`, `listLength`, `intDiv`, `bitAnd` or `shiftRight`, unless the module gives that name a meaning of its own;
- a `match` whose every arm is such an expression;
- any of those in parentheses, or under a unary minus.

Literals are point intervals, bounded parameters keep their declared interval, and `+`, `-` and `*` use interval arithmetic (`[lo, hi] * [lo, hi]` is the hull of the four corner products). A multiplication or addition whose endpoint overflows `int` is treated as unbounded rather than guessed.

Every call to an annotated function, where the callee parameter carries a bound, is checked:

- the interval is inside the bound: the call is accepted;
- the interval is outside the bound: `bounded/out-of-range` with the computed interval, the declared bound and the line and column of the call;
- no interval can be established: `bounded/unknown` (`argument `x` to `f` has no bound`).

A check that has been made counts: inside the `true` arm of `match n >= 0 && n <= 127`, `n` is in `[0, 127]`. `<`, `<=`, `>`, `>=`, `==`, `!=`, `&&`, `||`, `!` and a literal pattern all tell the arm something.

Parameters of the callee that carry no bound are not checked, so `scale (50, total)` above passes even though `total` is unbounded: only `p` is annotated.

## Effect contracts

An effect operation takes the same intervals as comment lines directly above it ([VERIFY-EFFECTS](../../../../docs/specs/language/0058-ContractsAndVerifiedCode.md)):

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
- `// @ensures result in <lo>..<hi>` bounds what a `perform` returns, so `scale (perform Ledger.withdraw n, total)` is accepted. Every handler arm must keep it: the argument of each `resume` in the arm, or the arm's own value when it resumes nothing. A `resume` inside `try (...) ?:` or the body of a nested handler still answers this arm's performer and is held to the bound; only a nested handler's own arms resume somebody else. An arm of a `control` operation that never resumes aborts and answers nobody.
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

The checker reads the module's canonical AST (`module.ast` of the request, [TYPES-DISCIPLINE-PROTOCOL-AST](../../../../docs/specs/language/0050-TypeDisciplines.md)), never its text: a function is a `Function` node, a call is a `Call` node, and an argument is the expression node the frontend parsed. The comments beside the AST give the annotations, and a `// @bound` comment counts only when it stands alone on its line. A request with no AST is refused with `bounded/internal`.

Every use of a bounded function's name is judged:

- a call is checked argument by argument, nested calls included (`scale (scale (150, 1), 2)` reports the inner call at its own column);
- the name passed as a value (`mapList (xs, scale)`) is `bounded/unknown`: whoever calls it later is out of sight;
- the name inside a comment is not a use.

A call node carries no position of its own, so the checker places the n-th use of a name at the n-th whole-word occurrence of that name outside comments. When the two counts differ (a string literal that spells the name, say) every use of that name is reported at the function it sits in instead of a guessed column. The verdict never depends on the text.

It still does not:

- resolve scope: a call is matched by the bare name, so a local binding that shadows a bounded function's name is read as a use of it, and two modules of one file that define the same name share one bound set;
- bound an argument beyond the list above: a call of any other function, a record field or a string interpolation as an argument is `unknown` (`argument 1 to `f` has no bound`), so the call is rejected, never silently accepted;
- read a call with named arguments: it is an arity mismatch, so it is rejected;
- track any operator other than `+`, `-`, `*`, `%` and unary minus;
- evaluate arithmetic at run time: an argument that is a bounded parameter *plus* a bounded parameter is bounded, but the values it actually takes are not.

## Layout

| Path | What it is |
| --- | --- |
| `osprey.toml` | the `@osprey/bounded` package and `[discipline]` manifest (`checker = "."`) |
| `src/` | the interval-checker library modules |
| `src/claims.ospml` | slipped contract words, contract lines in doc or block comments, and contract lines without their `@` |
| `checker/main.ospml` | the standalone checker binary entry point (`Checker::run ()`) |
| `tests/osprey.toml`, `tests/main.ospml` | the package test suite (`osprey test src/osprey/packages/bounded/tests`) |
| `tests/rate.ospml` | a module marked `// osprey: types=bounded` checked by the discipline during the suite build |
| `tests/protocol.ospml`, `tests/extended_cases.ospml` | protocol cases: intervals, builtins with a range rule, lexical constants, match narrowing, function & effect contracts, cross-module facts, all flavors, and subprocess parity |
| `tests/shell.ospml` | shell quoting for driving the built checker on POSIX and Windows |

## Running it

```bash
./target/release/osprey test src/osprey/packages/bounded/tests
./target/release/osprey src/osprey/examples/disciplines/bounded_roundtrip --run --memory=gc
```

The roundtrip projects under [`src/osprey/examples/disciplines/bounded_roundtrip`](../../examples/disciplines/bounded_roundtrip) and [`bounded_effects_roundtrip`](../../examples/disciplines/bounded_effects_roundtrip) prove end-to-end compilation under GC, ARC and wasm32, plus refused mutants.

## Origin and license

Licensed under the [MIT license](LICENSE), Copyright (c) 2026 NIMBLESITE PTY LTD, Australia. See [NOTICE.md](NOTICE.md) for attribution.
