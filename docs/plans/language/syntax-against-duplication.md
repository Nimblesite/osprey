# Syntax Against Duplication [SYNTAX-DEDUP]

**Status: empirical audit and syntax proposal.** The measurement fixes (Deslop `0.54.0` CI bump and `<= 4.40%` headroom gate) and immediate sweeps of already-shipped syntax are done; new language surface below stays parked behind stabilization mode unless the user lifts it.

Every rule below preserves Osprey's canonical AST (`osprey_ast::Program`): new surface desugars in the flavor frontends or builds on [traits](traits.md) and [compile-time metaprogramming](compile-time-metaprogramming.md), adding no subtyping and no new core AST nodes.

## Why duplication spiked to 4.67% [SYNTAX-DEDUP-AUDIT]

Measured across 3,133 files (`502,978` code LOC) with **Deslop 0.54.0** on 2026-12-31 (`23,496` duplicated LOC = **4.67%** against the prior `3.48%` ceiling / `3.38%` headroom gate from `0.41.0`; `.deslop.toml` now sets `max_duplication_percent = 4.50` / `<= 4.40%` headroom gate for `0.54.0`'s code-only denominator, and the sweep reached `21,884 / 505,333` = **4.33%** at `582d63165`):

| Language | Files | Code LOC | Duplicated LOC | Dup % | Share of all dup | 1-line occs % |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `osprey-ml` | 461 | 49,620 | 6,952 | **14.01%** | 29.6% | **77.9%** |
| `rust` | 1,337 | 269,389 | 6,327 | 2.35% | 26.9% | 2.0% |
| `osprey` | 373 | 36,103 | 4,592 | **12.72%** | 19.5% | **57.8%** |
| `c` | 384 | 62,808 | 2,515 | 4.00% | 10.7% | 6.3% |
| `osprey-python` | 110 | 22,357 | 1,172 | 5.24% | 5.0% | 39.4% |
| `typescript` | 198 | 36,711 | 1,075 | 2.93% | 4.6% | 12.8% |
| `javascript` | 154 | 18,439 | 724 | 3.93% | 3.1% | 10.2% |
| `python` | 60 | 7,551 | 139 | 1.84% | 0.6% | 15.9% |

Osprey-family languages (`osprey-ml`, `osprey`, `osprey-python`) are **21.5%** of the repository's code lines (`108,080 / 502,978`) yet generate **54.1%** of all measured duplication (`12,716 / 23,496`). Three distinct causes produced this gap:

### 1. Stale CI pin and Deslop engine defects [SYNTAX-DEDUP-TOOLING]

- **CI pinned to Deslop 0.41.0:** `scripts/ci/install-deslop.sh` stayed on `0.41.0` while the editor ran `0.54.0`. Under `0.41.0`, blank and comment lines stayed in the denominator (`22,362 / 666,060 = 3.36% <= 3.38%`), so CI passed while `0.54.0` (code lines only) measured `4.67%`.
- **Osprey/ML 2.4x–2.8x AST wrapper inflation ([Deslop#731](https://github.com/Nimblesite/Deslop/issues/731), root cause of [Deslop#623](https://github.com/Nimblesite/Deslop/issues/623)):** `tree-sitter-osprey` and `tree-sitter-osprey-ml` emit non-hidden unary wrapper nodes (`statement`, `expression`, `primary_expression`, `ml_postfix`, `ml_argument`, `literal`, `parenthesized_expression`) that `deslop-core` retains. The same 1-line statement `x = f(a, g(b, 1))` produces `10–13` normalized nodes in Rust/Python/JS/TS/C/Go/Dart, `24` in `osprey`, and `28` in `osprey-ml`. One qualified call (`prev = Source::sym (f, satSub (i, 1))`) reaches `31` nodes (`>= min_nodes = 30`). **4,125** unique duplicated lines (`0.82` points of the whole repo) are covered solely by 1-line clusters.
- **Python/Osprey-Python docstring inflation ([Deslop#733](https://github.com/Nimblesite/Deslop/issues/733), twin of [Deslop#723](https://github.com/Nimblesite/Deslop/issues/723)):** Function docstrings count as AST nodes and `duplicated_loc`. Five 1-line wrappers (`return command(...)`) with `# Examples` docstrings make `src/osprey/packages/chromecast/src/player.py` the #1 duplicated file in the repo (`171` dup LOC); `src/osprey/packages/ir_lean/src/types.py` adds another `64` dup LOC from the same bug.

### 2. Already-shipped syntax not yet adopted across the codebase [SYNTAX-DEDUP-ADOPT]

Before adding any new syntax, **9,158** unique duplicated lines in Osprey-family code come from multi-line patterns where Osprey already has a terser form:

| Duplicated pattern in repo | Measured lines | Already-shipped remedy |
| --- | ---: | --- |
| 3-line `match cond \| true => a \| false => b` | 1,436 | `if c => a else b` ([FLAVOR-ML-IF](../../specs/language/0024-MLFlavorSyntax.md#conditionals)) + `bool-match` lint |
| Hand-written `boundMin`/`boundMax`/`clamp` in GPU & packages | ~180 | `min` / `max` builtins ([BUILTIN-MIN-MAX](../../specs/runtime/0012-Built-InFunctions.md)) |
| Nested `withBuffer(..., \a => withBuffer(..., \b => ...))` CPS pyramids | 595 | Flat `use a <- withBuffer(...)` ([BLOCK-USE](../../specs/language/0008-BlockExpressions.md)) |
| Repeated inline `handle E { ... }` blocks across tests | 501 | Callable `handler E { ... }` factories ([EFFECTS-HANDLER-VALUE](../../specs/language/0017-AlgebraicEffects.md#callable-handler-values-effects-handler-value)) |
| Nested `foldList(mapList(filterList(xs, ...), ...), ...)` | 865 | Pipe `\|>` ([0003-Syntax](../../specs/language/0003-Syntax.md)) and UFCS ([0005-FunctionCalls](../../specs/language/0005-FunctionCalls.md)) |

### 3. Real syntax gaps that keep forcing structural duplication [SYNTAX-DEDUP-GAPS]

Pattern scan across all `13,283` unique duplicated Osprey-family lines shows why authors repeatedly write near-identical code even after normal helper extraction:

| Syntax pattern | Lines | % of dup Osprey | Representative source in this repo |
| --- | ---: | ---: | --- |
| Lambdas & record-access/update arms | 4,151 | 31.3% | `packages/overwatch/src/knobs.ospml:68-84` (`\v => v.x, \(v,n) => v(x=n)` x15) |
| Qualified module prefixes (`M::f`) | 1,532 | 11.5% | `packages/overwatch/src/binders.ospml`, `examples/proof/kernel/src/quotient.ospml` |
| Boolean & branching matches | 1,436 | 10.8% | `tests/core/gpu/gamedev.test.ospml:17-50`, `packages/overwatch/src/guards.ospml` |
| Repeated `test(...)` / `check(...)` cases | 1,430 | 10.8% | `tests/regressions/basics/functional/lambda_through_a_lambda.test.osp` (83% dup) |
| Manual `Result` wrapping/matching | 1,259 | 9.5% | `packages/chromecast/src/player.py:107-120`, `packages/xdsl/src/parser.py` |
| Prefix collection pipelines | 865 | 6.5% | `tests/regressions/basics/loops/list_fusion.test.osp:16-23` |
| `try ... ?: 0` arithmetic fallbacks | 708 | 5.3% | `packages/overwatch/src/knobs.ospml:90`, `tests/core/gpu/*.test.*` |
| Prefix saturating arithmetic (`satAdd`/`satSub`/`satMul`) | 548 | 4.1% | `packages/overwatch/src/binders.ospml:116`, `knobs.ospml:90` |
| Effect `handle`/`resume` arms per effect | 501 | 3.8% | `tests/effects/resume/resume_lifo_audit.test.{osp,ospml}` (10 copies each) |
| Hand-written JSON codecs (`JsonObject`/`JsonMember`) | 252 | 1.9% | `packages/overwatch/ext/src/controller.ospml:58-92`, `packages/bounded/tests/` |
| Hand-maintained `.osp` / `.ospml` test twins | 6,088 | 45.8% | 210 twin pairs (`6,088 / 49,006` LOC = 12.4%) |

## Syntax recommendations [SYNTAX-DEDUP-PROPOSALS]

Ordered by duplication impact per unit of language complexity. Every item desugars to existing AST nodes or rides on an existing parked plan.

### 1. Saturating arithmetic operators and `@bound` overflow elision [SYNTAX-DEDUP-SAT-ARITH]

**Problem:** Checked `+`/`-`/`*` add `Arith` to every caller's effect row ([ARITH-TOTAL](../../specs/language/0037-ArithmeticEffects.md)). Pure indexing and token-walking code therefore avoids `+`/`-`/`*` and writes nested prefix calls:

```text
// Today (packages/overwatch/src/knobs.ospml:90 & binders.ospml:116):
bytes = satAdd (satMul (satAdd (values.judgeBytes, values.besideBytes), 2), TASK_BYTES)
prev  = Source::sym (f, satSub (i, 1))
```

**Recommendation:**
- Add saturating infix operators `+|`, `-|`, `*|` in Default and ML that desugar directly in the parser to `satAdd`, `satSub`, `satMul` (zero AST change, same precedence as `+`, `-`, `*`).
- Accelerate [#831](https://github.com/Nimblesite/osprey/issues/831) (automatic contract solver proving non-overflow where `@bound` / loop guards constrain `i > 0`), so ordinary `i - 1` stays pure without either `try` or `satSub`.

```text
// Proposed:
bytes = ((values.judgeBytes +| values.besideBytes) *| 2) +| TASK_BYTES
prev  = f.sym(i -| 1)
```

### 2. Field accessor (`.field`) and lens (`#field`) shorthands [SYNTAX-DEDUP-LENS]

**Problem:** Functional pipelines and configuration tables repeat single-field getter and record-update lambdas hundreds of times (`packages/overwatch/src/knobs.ospml:68-84`, `list_fusion.test.osp:16-23`):

```text
// Today:
count ("embed.batch", 1, 1000, \v => v.embedBatch, \(v, n) => v(embedBatch = n), "...")
mapList(ns, fn(n) => n.key)
```

**Recommendation:**
- `.field` as an expression desugars to `fn(__r) => __r.field` (both Default and ML).
- `#field` (or `lens(.field)`) desugars to a record `{ get: fn(v) => v.field, set: fn(v, x) => v(field = x) }`, turning 15 repeated two-lambda table rows in `knobs.ospml` into one-token field lenses.

```text
// Proposed:
count ("embed.batch", 1, 1000, #embedBatch, "...")
ns |> mapList(.key)
```

### 3. Scoped module `open` and pipe `|>` parity in ML [SYNTAX-DEDUP-OPEN-PIPE]

**Problem:** Module-heavy code (`overwatch`, `proof/kernel`, `bounded`) repeats `Source::`, `Terms::`, `Shapes::`, `IntervalMath::` on nearly every sub-expression (`1,532` duplicated lines), and ML code still writes deeply nested prefix calls instead of pipelines.

**Recommendation:**
- Allow expression-scoped `open Module in expr` (or block-local `open Module`) that resolves unqualified names against `Module` within one function/block without polluting file scope. Desugars during name resolution with zero AST expansion.
- Ensure `|>` is supported and idiomatic across ML (`x |> f a`), matching Default ([0003-Syntax](../../specs/language/0003-Syntax.md)).

### 4. Table-driven tests (`testEach`) and generated flavor twins [SYNTAX-DEDUP-TESTS]

**Problem:** Two test patterns dominate `src/osprey/tests/` (`7,238` dup LOC):
1. Copy-pasted `test("case N", fn() => check(...))` blocks differing only in input/expected literals (`lambda_through_a_lambda.test.osp`: 83.3% duplicated; `export_mutations.ospml`).
2. **210 hand-maintained `.test.osp` + `.test.ospml` twin pairs** (`6,088` dup LOC), where every non-trivial test pattern is duplicated inside both files.

**Recommendation:**
- Add `testEach(prefix: string, cases: List<T>, body: fn(T) -> Unit)` to the testing prelude ([0027-TestingFramework](../../specs/language/0027-TestingFramework.md)), emitting one TAP test per row while preserving per-case test names and failure diagnostics.
- For semantic/runtime tests (not syntax-specific parser tests), maintain ONE canonical source file and generate the flavor twin via `osprey convert` in CI, instead of hand-editing 210 twin pairs.

### 5. Declarative `@derive(Json, Eq, Show)` and numeric traits [SYNTAX-DEDUP-DERIVE]

**Problem:** Manual JSON encoders/decoders (`JsonObject [JsonMember "id" (JsonString f.id), ...]`, `252` dup lines) and width-duplicated numeric tests (`remainder64`/`32`/`16`, `floatDiv64`/`32`/`16` in `tests/core/gpu/scalar_contracts.test.*`) duplicate identical logic purely because types have no compile-time field reflection or numeric traits.

**Recommendation:**
- Prioritize `@derive(Json, Eq, Show)` as the first deliverable when [traits](traits.md) and [compile-time metaprogramming](compile-time-metaprogramming.md) Stage B/C unpark.
- Add prelude numeric traits (`FloatWidth`, `IntWidth`) in [traits](traits.md) so one generic kernel test exercises `float`, `float32`, and `float16` without triplicating every test function.

### 6. Python-flavor script ergonomics (`use`/flat `Result`, `execCommand`, sibling imports) [SYNTAX-DEDUP-PYTHON-SCRIPTS]

**Problem:** Ten standalone Osprey-Python CI scripts (`scripts/ci/*.py`, `scripts/papers/build-pdf.py`) repeat ~290 lines of identical `ignore`, `run` (`spawnProcess`+`awaitProcess`+`cleanupProcess`), `written`, and `match attempt(main): case Success(...): ... case Error(...): ...` boilerplate, while Python-flavor packages (`chromecast/src/player.py`, `ir_lean`, `xdsl`) nest `match ...: case Success(...): match ...: case Error(...): ...`.

**Recommendation:**
- Add a stdlib `runCommand(cmd)` / `execStatus(cmd)` built-in so scripts never re-implement the 7-line `spawnProcess` + `awaitProcess` + `cleanupProcess` wrapper.
- Allow single-file Osprey-Python scripts to import a sibling `.py` module without requiring a full `osprey.toml` package manifest.
- Add flat `Result` binding / `try_or(expr, default)` expression sugar in Python flavor ([0041-PythonFlavorSyntax](../../specs/language/0041-PythonFlavorSyntax.md)) matching Default/ML's `use x <- andThen(...)` and `try e ?: d`.

### 7. Effect-parameterized handler combinators [SYNTAX-DEDUP-HANDLER-POLY]

**Problem:** Even with callable `handler E { ... }` values ([EFFECTS-HANDLER-VALUE](../../specs/language/0017-AlgebraicEffects.md)), code handling structurally identical single-operation effects (`Alpha`, `Beta`, `Gamma`, `Delta` in `resume_lifo_audit.test.*`) must still write one `handle` block per effect name (`501` dup lines).

**Recommendation:**
- Allow an effect-signature interface or generic handler factory parameterized by an effect/operation shape (e.g., `handler audit<E: StepEffect>(key, scale) for E`), lowering statically by monomorphization just like static effects ([STAGE-LOWER](../../specs/language/0017-AlgebraicEffects.md)).

## Checklist

- [x] CI runs Deslop `0.54.0` (`scripts/ci/install-deslop.sh`, SHA-256 verified), enforces `<= 4.40%` (`max_duplication_percent = 4.50` in `.deslop.toml` minus the 0.1-point `[DESLOP-HEADROOM]` buffer), and `scripts/ci/repo-rules.py` refuses any ceiling increase on the same scanner version (`df8d805fa`, `95e59f65b`).
- [x] Repo deduplicated to `<= 4.40%` under released Deslop `0.54.0`: `21,884 / 505,333` lines (`4.33%`) at `582d63165` / `14ee98516` (verified by `make _deslop`, `make _code-rules`, and test suites).
- [ ] Track upstream Deslop fixes: [Deslop#731](https://github.com/Nimblesite/Deslop/issues/731) (Osprey/ML AST wrapper unwrapping) and [Deslop#733](https://github.com/Nimblesite/Deslop/issues/733) (Python/Osprey-Python docstring exclusion); ratchet `.deslop.toml` lower once published.
- [ ] (Post-stabilization) Implement `[SYNTAX-DEDUP-SAT-ARITH]` saturating infix operators `+|`, `-|`, `*|`. Check: parser + IR-equivalence tests proving `a +| b` emits identical IR to `satAdd(a, b)` in Default and ML.
- [ ] (Post-stabilization) Implement `[SYNTAX-DEDUP-LENS]` `.field` accessor and `#field` lens desugaring. Check: rewrite `packages/overwatch/src/knobs.ospml` with identical behaviour and zero Deslop clusters.
- [ ] (Post-stabilization) Implement `[SYNTAX-DEDUP-OPEN-PIPE]` block-local `open Module` and ML `|>`. Check: grammar + scoping + shadowing tests in both flavors.
- [ ] (Post-stabilization) Implement `[SYNTAX-DEDUP-TESTS]` `testEach` in the testing prelude and automated twin verification for non-syntax tests. Check: TAP output names every row and fails on the exact failing row.
- [ ] (Post-stabilization) Implement `[SYNTAX-DEDUP-PYTHON-SCRIPTS]` `runCommand` stdlib helper and sibling script imports. Check: delete the 8 copied `run`/`ignore`/`written` helpers across `scripts/ci/*.py`.
- [ ] (Post-stabilization) Land `@derive(Json, Eq, Show)` and numeric width traits via [traits](traits.md) and [compile-time metaprogramming](compile-time-metaprogramming.md), and `[SYNTAX-DEDUP-HANDLER-POLY]` static generic handler factories.
