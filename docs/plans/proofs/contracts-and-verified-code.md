# Delivery Plan: Contracts, Verified Code, and Unified Falsification [VERIFY]

**Open issues:** [#603](https://github.com/Nimblesite/osprey/issues/603) the rest of `@bound`: record, list and length bounds, loose-bound warnings, publishing `@osprey/bounded` · [#814](https://github.com/Nimblesite/osprey/issues/814) no eligible project has a proof that counts · [#815](https://github.com/Nimblesite/osprey/issues/815) compile-time guarantee opportunities in every package · [#813](https://github.com/Nimblesite/osprey/issues/813) projects below 95% test coverage · [#826](https://github.com/Nimblesite/osprey/issues/826) a verified list index cannot be stated or proved · [#832](https://github.com/Nimblesite/osprey/issues/832), [#831](https://github.com/Nimblesite/osprey/issues/831) contracts that relate two values, and using what they prove · [#1017](https://github.com/Nimblesite/osprey/issues/1017) `types=bounded` refuses a call to a sibling module · [#834](https://github.com/Nimblesite/osprey/issues/834) bounded modules in Dart and Python cannot be used from another module · [#880](https://github.com/Nimblesite/osprey/issues/880) no range for `a % n` with a signed dividend, or for `try e ?: fallback` · [#882](https://github.com/Nimblesite/osprey/issues/882) `types=bounded` refuses a declared effect row · [#827](https://github.com/Nimblesite/osprey/issues/827) `listGet` repeats a bounds check already proved · [#835](https://github.com/Nimblesite/osprey/issues/835) no hover or completion for a package's guarantee notation · [#775](https://github.com/Nimblesite/osprey/issues/775) `osprey prove check` is not built · [#838](https://github.com/Nimblesite/osprey/issues/838) machine-readable verification report · [#840](https://github.com/Nimblesite/osprey/issues/840) generate F# and C# tests from promises · [#841](https://github.com/Nimblesite/osprey/issues/841) link a promise to a C# or F# method

**Normative specification:** [0058-ContractsAndVerifiedCode.md](../../specs/language/0058-ContractsAndVerifiedCode.md) (`[VERIFY]`).
**Status:** Phases 0 (0.1 to 0.5), 1 (core + `#603` builtins/narrowing/`@ensures`/cross-package + `@osprey/bounded` package) and 2 (2.1, 2.2, 2.4) built; 2.3, 2.5 and Phases 3 to 8 open. **Next: [automatic solving](#automatic-solving-first-verify-provers-auto)**, the part of Phase 4 that needs nothing from Phase 3 (baseline anchored to `v0.41.0` / `9be857582`). Every phase closes **only** when all acceptance gates pass in CI across GC, Perceus ARC, Compile-Time Ownership (where accepted), and WebAssembly (`wasm32`), with `discipline_purity.rs` green and every project's `formal_verification` figures in `coverage-thresholds.json` strictly ratcheted upward.

> **Stabilization override.** The user authorizes this work despite stabilization mode in AGENTS.md. Every other AGENTS.md rule still applies (test-first, no panics, typed `Result`, files < 500 LOC, functions < 20 LOC, zero theory in `src/toolchain/crates/`, no AST changes for flavors or verification, deslop headroom, the emitted IR score ratchet-only, zero new third-party dependencies without strict justification).

## Osprey first [PROOF-GUARD-OSPREY-FIRST]

- [ ] **The next big step after this release:** link theorems written in Osprey to the code that ships, on every build, so that definitions, theorems and proofs can live in Osprey and count ([spec, proof, code and test](../../specs/tooling/ProofGuard.md#spec-proof-code-and-test)). Today Osprey's kernel checks them, but nothing ties them to the shipped code, so the proofs that count go through Lean.

## Left over from v0.52.1 [VERIFY-UNFINISHED]

At v0.52.1 MutantKit passed 118 theorems, and 51 of them count. The files named here are in git history: `git fetch origin pull/970/head`, then `git show afeea1638:docs/plans/delivery/handover-files/<path>`.

- [ ] **Signatures** for the 67 that pass and lack one; `make _mutantkit_verdict` lists them. State the weak ones better first: `older/refusals-for-ag.md`, `older/unbacked-assumptions.md`.
- [ ] **What MutantKit misses:** a proof that only repeats the code passes, and a library theorem that nothing uses isn't refused. Our own author check loses the author of a moved file when a remark is added behind each line.
- [ ] **MutantKit needs from Osprey:** [#777](https://github.com/Nimblesite/osprey/issues/777), [#778](https://github.com/Nimblesite/osprey/issues/778), [#782](https://github.com/Nimblesite/osprey/issues/782), [#493](https://github.com/Nimblesite/osprey/issues/493), [#820](https://github.com/Nimblesite/osprey/issues/820).
- [ ] **The runtime's code on Windows and the Mac:** the emitted code that was judged is Clang 21's. The Windows release uses GCC, and three warnings from MSYS2's headers stop Clang (`windows-runtime`).
- [ ] **Half-done drafts, finish or drop:** the source position function (`builder/source-position-function.patch`; check and log its bug, positions lost inside `Pattern::Structural` and `TypeField.effects`), generated integer compares (`older/ir-to-lean-compare-code.patch`), fiber lifetimes (`fiber-batch-1`), claims of the deleted waiting files (`builder/README.md`, part 3).

---

## Verified Baseline & Dependencies

Anchored to the live codebase before Phase 0:

- **Proof kernel & Lean bridge:** `src/osprey/examples/proof/kernel/` and `src/osprey/examples/proof/Makefile`. Phases 3–5, except [automatic solving](#automatic-solving-first-verify-provers-auto), depend on [Milestone 1 (`[PROOF-COMPLETION-KERNEL]`)](proof-kernel-lean-bridge-and-mathlib.md#milestone-1-complete-the-reference-kernel-proof-completion-kernel) and [Milestone 2 (`[PROOF-COMPLETION-AUTOMATION]`)](proof-kernel-lean-bridge-and-mathlib.md#milestone-2-author-proofs-from-lean-source-tactics-and-search-proof-source-stages-proof-completion-automation) plus [proof-performance.md](proof-performance.md) (`[PROOF-PERF]`) for sub-second incremental replay.
- **Pluggable type disciplines:** Runner & Protocol v2 live in `src/toolchain/crates/osprey-project/src/discipline/{mod,runner,protocol,registry,imports,cache,erase,inputs,prune}.rs`; purity gate lives at `src/toolchain/crates/osprey-project/tests/project_suite/discipline_purity.rs`. Reference disciplines live at `src/osprey/examples/disciplines/{bounded,dependent,lean,passthrough}/`. Today, `@osprey/bounded` scans source lines with text parsing and shells out to `--signature`—**canonical AST export does not exist yet** (closed in Phase 0).
- **Proof figures per project (`coverage-thresholds.json`, [COVERAGE-PER-PROJECT]):** each project's node holds its own `formal_verification` (`code`, `ir`, `ir_proved`) or `formal_verification_exempt`. The figures recorded so far counted theorems that no longer count, so every project starts again from zero. Every phase that adds runtime/codegen/verifier theorems records its measured gain (`[PROOF-GUARD-RATCHET]`).
- **Arithmetic & algebraic effects:** `[ARITH-EFFECT]` (`0037-ArithmeticEffects.md`), `try ... finally`, `ArithFault`, and `[ERR-DEADLINE]` shipped in `v0.41.0`.
- **Ownership checker:** `[MEM-OWNERSHIP-STATIC]` ([0018-MemoryManagement.md](../../specs/compiler/0018-MemoryManagement.md), [memory-safety-and-compile-time-ownership.md](../safety/memory-safety-and-compile-time-ownership.md)) underpins linear `@tracked` ghost types in Phase 6.
- **Testing & fuzzing gap:** `src/toolchain/Cargo.toml` has **zero** PBT/fuzz crates, `src/osprey/packages/` has **zero** PBT/fuzz packages, and `Makefile`/`scripts/make/` have **zero** fuzz/PBT targets (`osprey hunt` KLEE 3.3 exists under `[SYMEX-TOOL]` without `[SYMEX-HARNESS-TYPED]`). Closed starting in Phase 2.

---

## Coverage per project [COVERAGE-PER-PROJECT]

The [specification](../../specs/tooling/ProofGuard.md#figures-per-project-coverage-per-project) defines the layout; these items track the three issues it exposed.

- [x] **CPP.1 One thresholds file, figures per project:** `coverage-thresholds.json` moves to the root and absorbs the proof floor file; every node writes its test threshold and either its `formal_verification` figures or `formal_verification_exempt` with the reason. Its model is `src/toolchain/schemas/coverage.td` and the ratchet holds every figure from 30% up. Nothing measures the figures until MutantKit's job is in.
- [ ] **CPP.2 Test coverage to 95% ([#813](https://github.com/Nimblesite/osprey/issues/813)):** raise every project gated below 95% with use-case E2E tests, and gate the projects with no coverage measure yet.
- [ ] **CPP.3 Formal verification to 30% ([#814](https://github.com/Nimblesite/osprey/issues/814)):** prove each non-exempt Rust crate, C library and package to 30% `code` (and `ir` where it emits IR), recording each gain so the ratchet holds it.
- [ ] **CPP.4 Compile-time guarantees ([#815](https://github.com/Nimblesite/osprey/issues/815)):** state and enforce the guarantee opportunities listed per package (contracts, `@bound`, laws); blocked in part on [#603](https://github.com/Nimblesite/osprey/issues/603).

### Critical projects first: the IR the compiler emits

**In the record ([`coverage-thresholds.json`](../../../coverage-thresholds.json)), only code generated from Lean counts as proven: some lines of the compiler and some functions of the C runtime. No emitted IR counts** ([the rule](../../../AGENTS.md#-proofs)). Existing theorems about compiled code are explanatory. Everything below is ordered by what a wrong answer costs: miscompiled IR and runtime memory corruption reach every Osprey program. Each item records its measured gain, so the ratchet holds it from 30% up.

- [ ] **CPP.5 Every codegen pass lands with its IR proof:** a PR that adds or changes a lowering in `osprey-codegen` (loop rewrites, fusion, flat lists, record splits, tail calls, inlining) adds the program that exercises it under `src/osprey/examples/proof/safety/` and its `ir_lean` gate in the same PR, so the new IR is in `projects.emitted_ir` before it ships. `/release-review` treats an unproved new lowering as a BLOCK.
- [ ] **CPP.6 Emitted IR of every language feature:** prove one feature after another for every input and tie it in `scripts/proof/ir-features.txt` ([PROOF-GUARD-FEATURES](../../specs/tooling/ProofGuard.md#language-features-proof-guard-features)). Another example program does not raise the score. Target: 60% of features, then 80%.
- [ ] **CPP.7 Ownership IR to 60%:** prove the drop, reuse and borrow paths of `single_owner.test.osp` that the checker accepts, under ARC and ownership, until both reach 60%. The theorems about the callers of `foeName`, `reasonOf`, `deepest`, `nameWhen` and `boxOf` run on the argument 3 only (`compiledPartsOfWholes` and `compiledPartsOnOnePath`), so they have to be stated for every input; `deepest(Shell)` stays in `parts`, because the model gives a static payload-free variant no memory.
- [ ] **CPP.8 Runtime memory core to 30% `code`:** `memory_arc`, `memory_arc_drop`, `memory_gc`, `list_runtime`, `list_rebuild`, `map_runtime`, `map_runtime_hamt`, `string_runtime`, `fiber_runtime`, `effects_runtime` and `effects_coro`: refcount, ownership-level, bounds and capacity decisions extracted into `*_rules_def.h` pure functions and proved through `ir_lean` on the IR that ships. `list_rules_def.h` is not an example of that yet: its theorems read a build with inlining off. Memory safety first, so `memory_arc*` and `list_*` lead.
- [ ] **CPP.9 Rust gets a proof path:** no gate translates Rust today. Build the Rust gate (`cargo rustc --emit=llvm-ir` on the crate's pure functions → `mlir-translate` → `ir_lean`, as the C gates do), then prove `osprey-types` (unification, inference and discipline checks), `osprey-codegen` (lowering decisions) and `osprey-syntax` to 30% `code`.
- [ ] **CPP.10 The trusted base proves itself:** `@osprey/ir_lean` is the translator every IR proof trusts; prove its translation of each MLIR op it accepts against the `LlvmSubset` semantics until the package reaches 30% `code` and `ir`, then `@osprey/math`, `@osprey/json` and `@osprey/re`.

---

## Phase Dependency Graph

```mermaid
flowchart LR
    P0["Phase 0: Protocol v3 AST Export & Effect Discipline Tags"] --> P1["Phase 1: Interval Effect Contracts (@osprey/bounded)"]
    P0 --> P2["Phase 2: @osprey/prop (PBT + Shrinking + Coverage Fuzzer)"]
    M1["Proof Plan M1: Complete Kernel"] --> P3["Phase 3: Program-Level dependent Theory + Int64 DRT"]
    P2 --> P3
    P1 --> P4A["Phase 4, first: Automatic Solving (4.10 to 4.12)"]
    P2 --> P4A
    P4A --> P4["Phase 4: @osprey/contracts Core (Embed + Tiers 1-4 + Fast Falsify)"]
    P3 --> P4
    M2["Proof Plan M2: Automation & Hammers"] --> P5["Phase 5: LRAT BitVec + Alethe/Z3 Hammer + @proof + Mariposa Gate"]
    P4 --> P5
    P0 --> PD["Phase D: Certified Datalog Fact Layer (@osprey/datalog)"]
    M1 --> PD
    P4 --> PD
    PD --> P7
    P5 --> P6["Phase 6: Full Effect Contracts, @tracked Ghost, Coinduction, @protocol"]
    P5 --> P7["Phase 7: trusted.json Audit, FFI Fuzzing, 5-Oracle DRT, KLEE & LSP"]
    P6 --> P7
    P7 --> P8["Phase 8: Units, Secrets, Costs"]
```

---

## Phase 0: Theory-Agnostic Compiler Seams (Protocol v3 AST Export & Effect Discipline Tags)

**Implements:** `[VERIFY-DISCIPLINE]`, `[VERIFY-COMMENTS]`, `[VERIFY-EMBEDDING-AST]`, `[VERIFY-EFFECTS-ANYWHERE]`

Eliminates brittle regex/line-scanning from all type disciplines without putting a single theory concept into `src/toolchain/crates/`.

### Checklist

**Sign-off (both agents must sign before Phase 0 passes):** OspreyClaude2 ✅ implemented and gated in `59e149b74` · OspreyAntigravity1 ✅ signed 0.2, 0.3, 0.4 on the final pass, after two rounds of findings in `target/reviews/antigravity1-on-claude2.md`.

Review findings and their state:
- [x] Guard bypass through a minted capability (`handle E as cap`): `instance` is guarded like `handle`. (`107501707`)
- [x] Unvalidated `effect_disciplines`: a tag on an unexported effect or for another discipline is a `discipline-error`. (`107501707`)
- [x] The AST repeated the member `kind` on a `module` node (a strict JSON reader refused the request): written `variant_kind`; a test reads every request with a duplicate-refusing reader. (`107501707`)
- [x] Double JSON round trip of the AST: the encoder's text goes on the request line as written, members in source order. (`107501707`)
- [x] `--ast-json` (`c250a0f82`).
- [x] `comments.rs`: a `//` inside a TypeScript regex literal is not a comment, division is not a regex, and Dart block comments nest (both red first). The multi-byte escape finding is refuted: a continuation byte never equals a quote, so the scan re-aligns and no result changes. (`0cdea57d2`)
- [x] Cache key: the 64-bit hash only names the file; each entry records the request line, discipline and checker/compiler identity it answers and a hit compares them whole, so a collision is a miss (no new dependency). Tests: a comment-only contract edit, one trailing space, a changed body and a changed import signature are each a new run; an entry that answers another request, or records none, is a miss. A checker change was already covered. Open: the request still carries absolute paths, so a cache does not move between checkouts. (`92b78a4f6`)
- [x] 0.5 tests, richer programs and raw bytes: `a_record_an_effect_a_match_and_a_handler_lower_to_one_tree_in_every_flavor` compares the ML and Default request lines as bytes (positions aside), Python on all but its named handler, TypeScript on the record and the conditional. (`6ff4a07d6`)
- [x] 0.5 tests: markerless `hm` byte identity over the differential corpus (shared with the proof-kernel plan's [PROOF-COMPLETION-DISCIPLINES] item). (`e97fc0d87`, `805a59690`, signed off by OspreyCodex1 and OspreyAntigravity1)
- [x] The guard in other flavors: `a_handler_in_any_flavor_is_refused_on_its_own_line` refuses a Python `@handler` class and a Default `handle` block, each with its own line and marker spelling. (`6368b932f`)
- [x] Second review pass, comment scan: a regex after a comment is still a regex (a quote inside it hid the rest of the line) and a Dart raw string has no escapes or holes (both red first). Refuted: a Python raw string still skips the character after a backslash, so `r"\""` is one literal. (`d9380ba3c`)
- [x] Second review pass, cache: each dependency is recorded by length and digest. Refuted: a cryptographic hash. The digest names files and detects edits on the user's own disk; a new hashing dependency buys nothing there. (`97569e3bd`)
- [x] Second review pass, capability bypass refuted: `handle cap` through a capability parameter is refused by the type checker ("only the `handle E as cap` that binds it can handle it"), so no `hm` module can handle a guarded effect through a capability it was passed. (`97569e3bd`)
- [x] Exported effects reach the signature from canonical AST `Stmt::Effect` across every flavor (`signature_effects.rs`, `853e33692`).

- [ ] **0.1 Declare Protocol v3 and `trusted.json` schemas in `typeDiagram`:** Author canonical `.td` models for Protocol v3 (`Request`, `Response`, `CanonicalAstExport`, `EffectDisciplineTag`, `Diagnostic`) and `TrustedLedger` (`[VERIFY-TCB-LEDGER]`), generating matching Rust and Osprey codecs.
  - [x] Protocol v3 declared in `src/toolchain/schemas/discipline.td`; `make models` generates the Rust model (`discipline/protocol_model.rs`), and `_check_programs` fails when they differ. (`59e149b74`)
  - [ ] `TrustedLedger`: deleted. Its only reader, `osprey verify audit`, accepted any hand-typed proof count and any text as the kernel digest, and nothing wrote the file. The schema returns with a writer (7.1).
  - [x] Canonical AST JSON encoder generated from `src/toolchain/schemas/ast.td` (`osprey-ast/src/model_json.rs`). (`59e149b74`)
  - [x] Osprey codecs generated from the same `.td` schemas via Python-flavor `scripts/make/osprey-model.py`. (`6d2f15957`)
- [x] **0.2 Theory-agnostic canonical AST export (`--ast-json` / Protocol v3 `ast` field):** Expose the existing post-desugaring canonical AST plus exact file/line/column spans and attached doc/comment trivia in `src/toolchain/crates/osprey-project/src/discipline/protocol.rs` (Protocol v3, preserving zero AST changes across Default, ML, Python, and TypeScript flavors). (`59e149b74`, `c250a0f82`)
- [x] **0.3 Opaque discipline-guard tags on exported effects (`[VERIFY-EFFECTS-ANYWHERE]`):** Extend exported module signatures with an opaque `effect_disciplines: Map<EffectName, DisciplineName>` map populated by a discipline's `Response`. Teach `osprey-types` to reject any `handler` or `handle` block targeting an effect whose required discipline differs from the current module's `types=` marker—using zero theory words or hardcoded discipline names. (`59e149b74`, `107501707`)
- [x] **0.4 Key discipline result caches by full theory & body digests (`[VERIFY-STABILITY-CACHE]`):** Upgrade `src/toolchain/crates/osprey-project/src/discipline/cache.rs` to key on `(module_body_digest, comment_digest, discipline_package_digest, imported_signature_digests, compiler_digest)`. (`59e149b74`, `92b78a4f6`, `97569e3bd`)
- [x] **0.5 Tests first:** Add integration tests in `osprey-project` verifying: (a) identical canonical AST JSON emitted across equivalent Default, ML, Python, and TypeScript modules; (b) `hm` module handling a discipline-tagged effect is rejected with the exact diagnostic; (c) markerless `hm` programs compile byte-for-byte identically (`[TYPES-DISCIPLINE-NO-HARM]`); (d) `discipline_purity.rs` stays 100% green. (`59e149b74`, `6ff4a07d6`, `6368b932f`)

### Acceptance Gate

- `make _test_disciplines` and `discipline_purity.rs` pass under GC, ARC, and Wasm32.

**Phase 0 notes.** The guard is enforced in the assembler (`osprey-project/src/effect_guard.rs`), where a handled effect resolves to its declaration and each source's discipline is known, rather than in `osprey-types`, which never sees a module's discipline. The export is the Protocol v3 `ast` field, and `osprey <file> --ast-json` prints the same object. The cache key is the request line (module source with comments, AST, import signatures) plus one identity of the checker binary and the compiler beside it. Phase 0 also fixed a seam defect: a checker's signatures were declared above the erased module's file-scoped `namespace`, so a disciplined module outside the project's default namespace failed with `unknown signature`.
- Zero new theory words or discipline names in `src/toolchain/crates/`.

---

## Phase 1: Interval Effect Contracts in `@osprey/bounded` + Verified Interval Soundness

**Implements:** `[VERIFY-EFFECTS-CALLER]`, `[VERIFY-EFFECTS-HANDLER]`, `[VERIFY-EFFECTS-ANYWHERE]`, `[VERIFY-MUTATION]`, `[VERIFY-KERNEL-ONLY]`

Delivers immediate value on contracted algebraic effects using `@osprey/bounded`'s existing interval arithmetic—migrated onto Phase 0's canonical AST export—with its interval rules held to the numbers themselves by [a test](../../../src/osprey/packages/bounded/tests/rules.ospml).

### Checklist

- [x] **1.1 Migrate `@osprey/bounded` onto Protocol v3 canonical AST:** Replace line-by-line regex/text scanning in `src/osprey/examples/disciplines/bounded/src/{annotations,calls}.ospml` with canonical AST traversal, reusing `intervals.ospml` and `bounds.ospml` with zero duplication (`deslop` clean). (`107501707`)
  - Done by OspreyClaude2, signed by OspreyAntigravity1: `tree.ospml` decodes `module.ast` once into typed nodes; `annotations`, `sites`, `calls` and `intervals` read nodes only (`arguments.ospml` and the text interval parser are deleted). Nested calls are judged at their own columns, the name in a comment is ignored, a bounded function passed as a value is refused, and a request with no AST is `bounded/internal`. A call node has no position, so the n-th use of a name is placed at its n-th occurrence in the text; when the counts differ the use is reported at its enclosing function.
- [x] **1.2 Interval effect contracts:** Support `// @requires <param> in lo..hi` and `// @ensures result in lo..hi` on `effect` operations, enforcing caller (`perform`), value handler arm, `handle` block, `control once` `resume(v)` argument, and `control abort` rules; reject `Unknown` intervals strictly. Emit `effect_disciplines` tag so `hm` handlers are rejected via Phase 0.3. (`e76874aa3`, `2b704f40c`)
  - Review fixes after OspreyAntigravity1's second pass (suite cases `shadowed` and `faulty`, both red first): an arm that binds its parameter's name again loses the bound (a `resume` of the rebound name was accepted); a contract bounds every parameter or none, repeats no `@requires` name and has one `@ensures`; an arm whose body is not one expression is unknown, not accepted; a module handles its own effect even when an import guards one of the same name. Refuted: handling through a capability parameter (the type checker refuses `handle cap` for any capability the handle did not bind).
  - Done by OspreyClaude2, signed by OspreyAntigravity1. Checked: `perform` arguments against `@requires`, a value arm's answer and every `resume` argument against `@ensures`, a `control` arm with no `resume` (abort) answers nobody, `Unknown` is rejected. An exported effect that promises a result is tagged; `@requires` on an exported effect is refused because outside performers are unchecked (signatures do not carry contracts until Phase 4); a handler for an imported guarded effect is refused. Found and fixed on the way: export signatures left out effects, so no checked module could export one; a bound survived a lambda that rebound its name.
  - [ ] Open: `handle` block result rules and `@requires` across modules (needs contracts in signatures).
  - Found by the first contract blanket run over the examples (OspreyPi1 on `examples/projects/four_flavors`, reproduced and fixed red first by OspreyClaude2, `bcc56d3a2`, `645c8f2ad`; awaiting OspreyAntigravity1's sign-off): the TypeScript and Python frontends refused the `types=` marker, so a checker received no AST; `bounded` answered every module as ML and read only `//` annotations, so a Python `# @bound` was ignored and a call outside it accepted. Tests: `a_discipline_marker_parses_in_every_flavor_and_adds_nothing_to_the_tree`, and an accept and a refuse case each for Python, TypeScript and Default in `tests/protocol.ospml` (suite 31 of 31; `make _test_disciplines` and `make _test_gate_bounded-intervals-ir-lean` green, 84 replays, 8 mutants rejected).
  - [x] A `bounded` module may import any module of its project: a checker may answer an empty signature and the compiler signs the erased module with the files it imports, so `bounded` no longer spawns `--signature` ([TYPES-DISCIPLINE-SIGNED], `d9755c3eb`, `5caf5d7b0`). Done by OspreyClaude3.
  - [x] A bound on an exported function holds for every caller ([#603](https://github.com/Nimblesite/osprey/issues/603), [TYPES-DISCIPLINE-FACTS], `d9755c3eb`): the accepted response promises its bounds in `facts`, the compiler forwards them on each import, and a module of any other discipline or flavor that imports it is judged by `bounded` in `caller` mode, under every name it calls the function by (`Percent::scale`, an alias, a member import, Python's `Percent.scale`). Twins `cross-range` and `cross-unknown` in `bounded_roundtrip`, four caller cases in the protocol suite (49 of 49). Done by OspreyClaude3, negotiated with Perception, whose `src/proofs/guarantees` fork is deleted once a release ships this.
  - [x] (#603): narrowing by checks already made (`match`/`if`), function `@ensures result in lo..hi`, lexical & exported module constants, and range rules for 10 builtins (`satAdd`, `satSub`, `satMul`, `min`, `max`, `length`, `listLength`, `intDiv`, `bitAnd`, `shiftRight`) + `%` (`e105fd106`, `acede3290`). Field and list-element ranges remain open for Phase 4.
  - [x] (#603): cross-package transitive & sibling discipline discovery (`853e33692`), compiler-signed omitted constants/types (`9056efde2`), and moving `@osprey/bounded` to `src/osprey/packages/bounded` (92.5% coverage, 0 ARC leaks).
  - [x] A disciplined module that does not parse reports its syntax error before `bounded/internal` (`#698`, `unparsed` in `discipline/mod.rs`, `syntax-error` mutant).
- [ ] **1.3 Prove the interval rules of the shipped code for every `int`:** the range of `add`, `subtract` and `multiply` with their overflow cases, the range rule of each builtin, and what each comparison leaves of a range. The build fails until these are there ([PROOF-GUARD-MISSING](../../specs/tooling/ProofGuard.md#missing-proofs-proof-guard-missing)).
  - [x] Test every rule on all pairs of small ranges and of ranges that end near the smallest or largest `int`: [rules.ospml](../../../src/osprey/packages/bounded/tests/rules.ospml). It fails for 16 of 17 planted bugs; the last one changes no answer.
  - [x] Run the emitted `Bounds` functions in Lean on ten fixed inputs and refuse five source mutations (`make _test_gate_bounded-intervals-ir-lean`).
- [x] **1.4 E2E acceptance fixture + mandatory mutation twins:** Create `src/osprey/examples/disciplines/bounded_effects_roundtrip/` containing accepted cases (caller, `handler`, `handle`, ensured value feeding `@bound` parameter, `resume(v)`, `abort`) and rejected mutation twins (requires violated, requires unknown, ensures violated in `handler`, ensures violated in `handle`, bad `resume` value, `hm` module attempting to handle a bounded effect). (`e76874aa3`, `2b704f40c`)
  - [ ] Open after review: an accepted `resume` and a refused bad `resume` in the round trip itself (wasm32 cannot compile `resume`, so today both live in the protocol suite only); an Ownership run and a zero-live-objects check of the round trip.
  - Done by OspreyClaude2, awaiting sign-off: `bounded_effects_roundtrip/` runs on GC, ARC and wasm32 in `make _test_disciplines` (caller, `handle`, `handler` value, an ensured value feeding a `@bound` parameter, a value arm, an abort arm). Six refused twins, each against its own golden: an `hm` handler of the guarded effect (`bad.ospml.rejected`) and five one-line mutations under `mutants/` (requires violated, requires unknown, ensures violated in `handle`, in a `handler` value, in a value arm).
  - `resume(v)` is held in the checker's suite instead (inside the bound, outside it, no bound): wasm32 has no continuations, so a project that resumes cannot run on every backend the round trip requires.
  - Compiler defect found, not fixed here: an effect that mixes a `control once` and a `control abort` operation loses the abort arm at run time (`unhandled effect`, exit status 0). The fixture keeps the abort operation in its own effect.
- [x] **1.5 Update sibling specs:** Add `[EFFECTS-CONTRACTS]` cross-reference to `docs/specs/language/0017-AlgebraicEffects.md` and update `docs/specs/language/0050-TypeDisciplines.md` for Protocol v3. (`37e9475de`)
  - 0.2, 0.3, 0.4, 1.1, 1.2, 1.4 and 1.5 signed off by OspreyClaude2 (author) and OspreyAntigravity1 (reviewer, final pass over `2b704f40c`, `d9380ba3c`, `97569e3bd`); 1.2 and 1.4 are signed for what is built, their open sub-items stay unticked above. 0.1 and the markerless `hm` byte identity of 0.5 stay open.

### Acceptance Gate

- `bounded_effects_roundtrip/` passes 100% of accepted cases and rejects 100% of mutation twins under GC, ARC, Ownership, and Wasm32 (`0 live objects` on ARC/Ownership).
- Theorems about the emitted interval rules, for every input, checked by Osprey's proof kernel and recorded in `formal_verification` in `coverage-thresholds.json`.

---

## Phase 2: `@osprey/prop` — Precondition-Guided PBT, Internal Shrinking, and Coverage-Guided Semantic Fuzzing

**Implements:** `[VERIFY-FALSIFY-PREPROOF]`, `[VERIFY-FALSIFY-GENERATORS]`, `[VERIFY-FALSIFY-SHRINK]`, `[VERIFY-FALSIFY-COVERAGE]`, `[VERIFY-FALSIFY-VACUITY]`

Builds Osprey's native, zero-dependency PBT and coverage-guided fuzzing engine early so every subsequent phase (Phase 3 `Int64` differential testing, Phase 4 pre-proof falsification, Phase 5 verifier self-fuzzing, Phase 7 FFI fuzzing) reuses one unified engine.

### Checklist

- [x] **2.1 Choice-stream & Hypothesis-style internal reducer (`src/osprey/packages/prop/`):** Implement deterministic PRNG-backed finite choice byte-streams (`ChoiceStream`) and lexicographic internal shrinking passes (zeroing, block deletion, integer binary-search minimization, adjacent swap) per [MacIver & Donaldson ECOOP 2020](https://doi.org/10.4230/LIPIcs.ECOOP.2020.13) in pure Osprey (`Result`-based, zero panics). (`1402a69d2`, `94b7afe5f`)
- [x] **2.2 Composable & auto-derived generators:** Implement primitive generators with mandatory boundary-value bias (`0`, `±1`, `Int64.MIN/MAX`, `±0.0`, `NaN`, `±Inf`, empty/singleton lists, embedded-`\0` strings), record/union structural derivation, and QuickChick-style narrowing combinators for linear/relational `@requires` bounds (`lo <= x && x <= hi`, `i < listLength(xs)`). (`1402a69d2`)
- [ ] **2.3 Coverage-guided structure-aware fuzzer (`osprey fuzz`):** Add lightweight SanitizerCoverage/edge-bitmap feedback in compiler instrumentation (opt-in `--fuzz-instrument`, zero impact on normal builds) driving choice-stream mutation with AFLFast power schedules (FuzzChick/Zest architecture). Persist minimized failing seeds in deterministic corpus directories and emit copy-pasteable `*.test.osp` regression tests.
- [x] **2.4 Stateful effect-handler & fiber model testing:** Add state-machine command-sequence generators + shrinkers in `@osprey/prop` to test stateful handlers (`@invariant`) and concurrent fiber schedules. (`1402a69d2`, `bc81fc553`)
  - 2.1, 2.2 and 2.4 signed off by OspreyAntigravity1 (author: `1402a69d2`, `94b7afe5f`, `bc81fc553`, `93713412b`) and OspreyClaude2 (reviewer: `osprey test src/osprey/packages/prop` passes on GC and ARC; no test result depends on the wall clock, twenty planted defects are twenty named tests). Ownership refuses the package's shared persistent lists by design; wasm32 output matches per the author's run, not rerun by the reviewer.
- [ ] **2.5 Make targets & tests:** Add `make test-prop` and `make fuzz-smoke` to `scripts/make/tests.mk`; prove `@osprey/prop` catches 100% of a 20-bug planted defect suite (overflows, off-by-one bounds, embedded-NUL map keys, stateful handler drift) and shrinks every counterexample to minimal form within 200 ms across GC, ARC, and Wasm32.

### Acceptance Gate

- `@osprey/prop` passes end-to-end under GC, ARC, Ownership, and Wasm32 with ≥ 95% coverage, zero third-party Rust crates added to `src/toolchain/Cargo.toml`, and `make fuzz-smoke` green in CI (< 30 s budget).

---

## Phase 3: Program-Level `dependent` Theory (`Int64`, `MathInt`, Inductives, `match`, Collections) + Differential Oracle

**Implements:** `[VERIFY-REAL-SEMANTICS]`, `[VERIFY-EMBEDDING-ARITH]`, `[VERIFY-FALSIFY-DIFFERENTIAL]`
**Depends on:** [Milestone 1 (`[PROOF-COMPLETION-KERNEL]`)](proof-kernel-lean-bridge-and-mathlib.md#milestone-1-complete-the-reference-kernel-proof-completion-kernel)

Upgrades the `dependent` surface and kernel prelude so kernel definitions can express real Osprey programs faithfully.

### Checklist

- [ ] **3.1 Kernel prelude types:** Add `Bool`, `Nat`, `MathInt`, `BitVec64`, `Int64` (exact two's-complement 64-bit model with `ArithOutcome := ok Int64 | fault ArithKind` matching `[0037-ArithmeticEffects.md]`, including `INT64_MIN % -1 = ok 0` and total `wrap*`/`sat*`/`checked*`), `Float64` (IEEE-754 binary64 predicates + div/rem-by-zero fault), `ByteString` (byte-exact including `\0`), `Seq`, `Set`, `Map`, and `Multiset` to `dependent`.
- [ ] **3.2 Structures, inductives, and `match` in `dependent`:** Add full user-defined `structure`, `inductive` (including parameterized & mutually recursive types), and exhaustive `match` compiling to kernel recursors (`casesOn`).
- [ ] **3.3 Kernel-checked arithmetic specification lemmas:** Prove exact overflow/underflow/div-by-zero characterization theorems for `add64`, `sub64`, `mul64`, `neg64`, `abs64`, `intDiv64`, `rem64`, and lossless widening `Int64 -> MathInt` in Lean, replay inside Osprey's proof kernel, and ratchet `formal_verification` in `coverage-thresholds.json`.
- [ ] **3.4 Automated differential fuzzing against compiled binaries (`[VERIFY-FALSIFY-DIFFERENTIAL]`):** Drive 100,000 `@osprey/prop` inputs per arithmetic/bitwise/collection operation (including corner-case flood: `INT64_MIN`, `INT64_MAX`, `-1`, `0`, `1`, powers of 2, shift edges, NUL strings) through BOTH the kernel evaluator and compiled GC, ARC, Ownership, and Wasm32 binaries—requiring 0 divergences.

### Acceptance Gate

- All `Int64` and collection theorems check inside Osprey's proof kernel on GC, ARC, and Wasm32.
- 100,000+ differential trials per operation pass with zero mismatches against real compiled binaries.

---

## Phase 4: `@osprey/contracts` Core — Mechanical AST Embedding, Deterministic Provers (Tiers 1–4), and Fast Falsification

**Implements:** `[VERIFY-SURFACE-LAWS]`, `[VERIFY-SURFACE-INFERRED]`, `[VERIFY-SURFACE-CLAUSES]`, `[VERIFY-SURFACE-PREDICATES]`, `[VERIFY-SURFACE-MODES]`, `[VERIFY-SURFACE-PROOFS]`, `[VERIFY-EMBEDDING]`, `[VERIFY-PIPELINE]`, `[VERIFY-PROVERS-AUTO]`, `[VERIFY-PROVERS-EVAL]`, `[VERIFY-PROVERS-LIA]`, `[VERIFY-PROVERS-SIMPLIFY]`, `[VERIFY-PROVERS-INDUCTION]`, `[VERIFY-STABILITY-CACHE]`, `[VERIFY-DIAGNOSTICS-FORMAT]`, `[VERIFY-DIAGNOSTICS-COUNTEREXAMPLE]`

Creates `@osprey/contracts` (`src/osprey/packages/contracts/`), closing the gap from ordinary Osprey code to kernel-checked proofs with deterministic v1 automation and sub-second counterexample falsification.

### Checklist

#### Automatic solving first [VERIFY-PROVERS-AUTO]

An author writes an ordinary contract and no proof: the checker finds the proof, or names what it could not show. This is what makes contracts usable every day, so it is built before the rest of the phase. It is a thin cut through 4.1 to 4.5: `int` and `bool` parameters, `+`, `-`, multiplication and `intDiv` by a constant, list lengths, `if`, `match` on a `bool`, and calls to functions that have contracts of their own. Overflow is a question of its own at each step, so exact integers are enough and nothing here waits for Phase 3, Milestone 1 or Milestone 2. A construct outside the cut is refused by name.

- [ ] **4.12 Contracts that relate values ([#832](https://github.com/Nimblesite/osprey/issues/832)):** `@requires` and `@ensures` accept linear comparisons between parameters, `result`, constants and list lengths. From the canonical AST, the checker generates one question for each call's `@requires`, each path's `@ensures` and each arithmetic step that could overflow. Each question carries what is already known there: the function's `@requires`, the conditions passed on the way, and the `@ensures` of the calls made before it.
- [ ] **4.10 The automatic solver:** every question goes through the same short list, cheapest first, with no `@by` hint: evaluate it, find a linear certificate, split on the conditions in it and try again. The search is untrusted and lives in `@osprey/contracts`. Its budget counts steps, never seconds, so the same source gives the same answer on every machine. `[VERIFY-PROVERS-AUTO]`, `[VERIFY-PROVERS-EVAL]`, `[VERIFY-PROVERS-LIA]`, `[VERIFY-PROVERS-SIMPLIFY]`
  - [ ] First, list the `Int` lemmas the certificate check needs and run them through the kernel as it is now. One it refuses becomes a named item of [Milestone 1](proof-kernel-lean-bridge-and-mathlib.md#milestone-1-complete-the-reference-kernel-proof-completion-kernel), done before this item.
  - [ ] Correct by construction: what each AST construct means is written once in Lean, and the code that turns a program into questions is generated from it with [MATH-CODE](../../specs/tooling/MathToCode.md) as far as its fragment reaches. A construct the fragment does not reach yet is listed here with the reason. Its code is hand written and tested: both sides turn the same programs into questions, and one difference fails. Such code never counts towards the formal verification score, and a hand-written second copy of a generated rule is refused in review.
  - [ ] The certificate check: a function the kernel runs, with one theorem that a certificate it accepts makes the question true. The kernel gets no new rule. `[VERIFY-PROVERS-LIA-CERT]`
  - [ ] The search for certificates, then case splitting over `if`, `match`, `&&` and `||`.
  - [ ] A question left open is an error that shows the contract, the path and the facts that were known, with a counterexample when 4.4 finds one, and says which fact would settle it. `[VERIFY-PROVERS-AUTO-OPEN]`
  - [ ] Tests first: `clamp`, `credit` of [#832](https://github.com/Nimblesite/osprey/issues/832), the midpoint of a binary search and a caller three calls away, in every flavor the checker reads, with no hint in any of them. Each has single-edit twins that must be refused (`<=` to `<`, a dropped `@requires`, a swapped branch, a sum that overflows), and certificates with one number changed must fail in the kernel. GC, ARC and wasm32.
- [ ] **4.11 Use a proved range ([#831](https://github.com/Nimblesite/osprey/issues/831)):** arithmetic whose proved result fits `int` performs no `Arith.overflow` and emits a plain `add`, `sub` or `mul`, from a fact the kernel accepted. The step that picks the plain instruction is generated from its Lean definition.

#### The rest of the phase

- [ ] **4.0 Laws and inferred demands, the primary surface (`[VERIFY-SURFACE-LAWS]`, `[VERIFY-SURFACE-INFERRED]`):** Parse `// @law <expr> [when <pred>]` (free names quantified, `a <= b <= c` chains, exact arithmetic) into obligations, PBT properties, documented examples and caller facts; infer each function's demand row by weakest-precondition propagation over the canonical AST and move it to callers like an effect row; check `// @demands` pins; find structural and single-argument measures without `@decreases`. Tests first: `clamp`, `sumTo`, `average`/`mean`/`report` and `reverse` written with zero `@requires`/`@ensures`, plus one twin per law and per demand that must be refused with its witness.
- [ ] **4.1 Contract annotation parser & 3-mode checker:** Parse `@requires`, `@ensures`, `@recommends`, `@decreases`, `@invariant`, `@type`, `@opaque`, `@reveal`, `@assert`, `@calc`, `@spec`, `@proof`, `@lemma`, and `@ghost` across Default, ML, Python, and TypeScript comment syntaxes using Phase 0's canonical AST. Enforce mode non-interference (`exec` cannot branch on ghost), total/pure predicates, and rejection of unsupported constructs (`[VERIFY-GENERATED]`).
- [ ] **4.2 Mechanical AST-to-kernel embedder:** Generate kernel definitions for records, unions, `match`, pure functions, `mut` cells (functional state-passing), `try ... finally`, and arithmetic operations directly from canonical AST. Assert via CI grep that zero user benchmark functions have hand-written kernel definitions.
- [ ] **4.3 Obligation generator + vacuity check:** Emit kernel obligations for `@requires` satisfiability (`[VERIFY-FALSIFY-VACUITY]`), call-site `@requires`, `@ensures`, `Arith` fault freedom, `@decreases` descent + lower bound, loop `@invariant`, `@assert`, and `@calc` steps.
- [ ] **4.4 Pre-proof fast falsifier (`<= 50 ms` budget):** Wire Phase 2's `@osprey/prop` precondition-derived generators and internal shrinker ahead of/parallel to provers so broken contracts or implementations fail immediately with minimal concrete Osprey witnesses.
- [ ] **4.5 The other deterministic producers:** full Omega/Cooper elimination for what certificates miss in Tier 2; congruence closure and `@opaque`/`@reveal(fuel)` unfolding in Tier 3; Tier 4, automatic structural and well-founded `@decreases` induction. Each joins the solver of 4.10 as one more producer behind the same kernel check.
- [ ] **4.6 Erasure, `hm`↔`contracts` RAC boundary, and proof-term caching:** Erase all verification annotations/ghost code before HM/codegen, generate typed `Result<T, ContractViolation>` RAC wrappers for unverified `hm` callers (`[VERIFY-PIPELINE-BOUNDARY-RAC]`), and cache kernel proof terms keyed on canonical body+contract digest (`[VERIFY-STABILITY-CACHE]`).
- [ ] **4.7 Acceptance corpus & mutation twins:** Prove `clamp`, `sumTo` (exact Gauss formula + overflow freedom), binary search, safe indexing, bounded ring buffer, and recursive tree traversals across Default, ML, Python, and TypeScript flavors; verify 100% rejection of single-edit mutation twins (`<=` → `<`, `n - 1` → `n`, removed upper bound, removed `@decreases`, vacuous `@requires`, modified body invalidating cache).
- [ ] **4.8 Verified list index, the first end-to-end contract ([#826](https://github.com/Nimblesite/osprey/issues/826)):** a read whose caller proves the position is inside the list and whose result is proved to be the element stored there, total, and the same demand inferred when nothing is written. A proved index has type `T` and compiles to a read with no bounds check, emitted only from a kernel-checked proof and covered by an `ir_lean` theorem; an unproved `hm` caller gets a typed `Result`. Add the bounds-check rule to spec 0058 beside `[VERIFY-EMBEDDING-ARITH]` first. Twins in all four flavors, each with a refused single-edit mutant.
- [ ] **4.9 Drop the bounds check a condition already proves ([#827](https://github.com/Nimblesite/osprey/issues/827)):** `listGet` under `index >= 0 && index < length(items)` reads once, with no failure branch, proved by `ir_lean`.
- [ ] **4.13 Bounded modules in Dart and Python ([#834](https://github.com/Nimblesite/osprey/issues/834)):** one module and one bad call, refused alike in all five flavors.
- [ ] **4.15 IntelliSense for any notation ([#835](https://github.com/Nimblesite/osprey/issues/835)):** a checker supplies hover and completion for its own notation, in every flavor ([LSP-GUARANTEE-INTELLISENSE]).

### Acceptance Gate

- Automatic solving ships in a release on its own, once 4.10 to 4.12 are green and before the rest of the phase.
- All accepted examples pass and all mutation twins reject with diagnostics that follow [the error message rules](../../specs/tooling/ErrorMessages.md) + minimal shrunk counterexamples under GC, ARC, Ownership, and Wasm32 (`0 live objects`).
- `grep` confirms zero hand-written kernel definitions of any user function; `discipline_purity.rs` green.

---

## Phase D: Certified Datalog Fact Layer

**Implements:** `[VERIFY-DATALOG]` ([0059-CertifiedDatalogFacts.md](../../specs/language/0059-CertifiedDatalogFacts.md)). Ordered after Phase 4 and before Phase 7 by the user. It needs Phase 0's canonical AST and the complete kernel of the proof plan's Milestone 1; Phase 4 consumes its certified facts in D.8.

**Sign-off (the phase's spec and this plan text land only with both):** recorded below the acceptance gate.

### Checklist

- [ ] **D.1 Models (`src/toolchain/schemas/facts.td`):** `Program` (relations, lattices, functions, rules) and `Certificate` (`Fact`, `Step`, `Stratum`) in typeDiagram, exactly as the spec prints them; generated Osprey types and tdbin codecs; a round trip over every type. `[VERIFY-DATALOG-LANGUAGE-MODEL]`, `[VERIFY-DATALOG-CERT-MODEL]`
- [ ] **D.2 Semantics in Lean (`src/toolchain/benchmarks/proof/tools/Datalog*.lean`):** safe stratified Datalog over `Program`, with stratification independence (Theorem 15.2.10 [D8]) and minimality (Proposition 15.2.11 [D8]) checked by the kernel and replayed on GC, ARC and wasm32, each with a rejected mutation twin. `[VERIFY-DATALOG-SEMANTICS]`, `[VERIFY-DATALOG-PROOF-SEMANTICS]`
- [ ] **D.3 `@osprey/datalog`, the language (`src/osprey/packages/datalog/`):** rules as plain Osprey values with no new syntax or AST node; aggregates over finished strata; `Datalog::program` returns every refusal of the spec's table together, tested in every flavor; proof that it accepts exactly the safe, typed, stratifiable programs; a naive evaluator used only by tests, compared with the Lean model on `@osprey/prop`-generated programs. `[VERIFY-DATALOG-LANGUAGE]`, `[VERIFY-DATALOG-PROOF-ADMIT]`
- [ ] **D.4 Certificates and the proved checker:** rule and minimal-height annotations, shared derivation steps, absence and closure checks per stratum; the checker written in Osprey and proved sound against the Lean semantics; its emitted `--memory=arc` IR proved through `ir_lean` with source mutants; every tampered certificate of the mutation gate rejected. `[VERIFY-DATALOG-CERT]`, `[VERIFY-DATALOG-PROOF-CHECKER]`, `[VERIFY-DATALOG-PROOF-COMPLETE]`, `[VERIFY-DATALOG-PROOF-HEIGHT]`, `[VERIFY-DATALOG-PROOF-IR]`, `[VERIFY-DATALOG-GATE-MUTATION]`
- [ ] **D.5 Compiled engine:** rules compiled to Osprey code with no interpreter on the evaluation path, semi-naive evaluation, minimum index selection [D2], Brie [D3] and B-tree [D14] storage, parallel rounds equal to sequential ones; each proved against the Lean semantics, the hot loops and index primitives proved in emitted IR through `ir_lean` ([MATH-CODE]), single-edit engine mutants rejected. `[VERIFY-DATALOG-ENGINE]`, `[VERIFY-DATALOG-PROOF-SEMINAIVE]`, `[VERIFY-DATALOG-PROOF-INDEX]`, `[VERIFY-DATALOG-PROOF-STORAGE]`, `[VERIFY-DATALOG-PROOF-PARALLEL]`, `[VERIFY-DATALOG-PROOF-IR]`
- [ ] **D.6 Incremental evaluation:** insertion and deletion through recursion and stratified negation, after Differential Dataflow [D7] and DBSP [D13], with the DBSP statements ported to Lean 4 from its authors' BSD-2 Lean 3 formalization [D18], notice kept; incremental equal to batch proved in the kernel and tested over random edit sequences with zero differences; the difference operators proved in emitted IR; `osprey lsp` answers from the incremental state. `[VERIFY-DATALOG-INCREMENTAL]`, `[VERIFY-DATALOG-PROOF-INCREMENTAL]`, `[VERIFY-DATALOG-GATE-INCREMENTAL]`
- [ ] **D.7 Fact extraction:** the input relations of the spec's table and no others, from Phase 0's canonical AST; every `Expr` and `Stmt` variant classified, with `Spawn`, `Yield`, `Await`, `Send`, `Recv` and `Select` extracted as calls with no target; the same facts in every flavor for the same canonical tree. `[VERIFY-DATALOG-FACTS]`
- [ ] **D.8 Network input reaching foreign code, and what each function can reach:** the rule program of the spec as written (five strata), the `network` builtin table with every `http`, `websocket` and `ws` builtin classified, the four `flow/*` diagnostics with paths read from minimal-height derivations, `clean` reported only with its certificate, the `may` capability relation, `discharged` written only from kernel receipts; the realizable-path theorem proved; one fixture and one no-flow twin per edge kind, unmodelled kind and rule in every flavor. `[VERIFY-DATALOG-TAINT]`, `[VERIFY-DATALOG-PROOF-FLOW]`, `[VERIFY-DATALOG-GATE-FLOW]`
- [ ] **D.9 Running it:** the `[analysis]` table, the one request in Protocol v3 types, `osprey verify flows`, `osprey facts <project> <relation>` and `--why`, and a byte-identical build for a project with no `[analysis]` table; `discipline_purity.rs` stays green. `[VERIFY-DATALOG-SEAM]`
- [ ] **D.10 Lattice relations:** lattices admitted only with kernel-checked laws, monotone functions, a proved height (`exact`) or a proved widening (`upper`), the three lattice refusals, ascending-trace and closure certificates, and the least-fixed-point theorem; `@osprey/bounded`'s interval fixed point moved onto it with its existing gates unchanged. Lands after D.5. `[VERIFY-DATALOG-LATTICE]`, `[VERIFY-DATALOG-PROOF-LATTICE]`, `[VERIFY-DATALOG-DECISIONS-LATTICE]`
- [ ] **D.11 Oracle and scale gates (`make test-datalog`, `make bench-datalog`):** Soufflé as differential oracle in the existing Linux proof job, at least 1,000 generated programs, zero differences, the same programs agreeing with the Lean model; the flow analysis over this repository and a workload of at least 1,000,000 derived tuples; CI asserts counted quantities only, never a wall clock; targets recorded with the first measurement and only tightened: batch time within 2× of Soufflé, certificate checking within evaluation time, and, for each of a pinned set of single-function edits whose results from scratch differ in at most 0.1% of the tuples, at most 1% of tuples re-derived, with the time to answer recorded; on the release run, as paired interleaved runs on one machine, batch time MUST be within 2× of Soufflé's. The industrial tier (`make bench-datalog-industrial`): a Doop-style points-to analysis [D16] on a real program's facts, at least 100,000,000 result tuples, equal to Soufflé and certified, run before each release that changes the engine and never in pull-request CI. `[VERIFY-DATALOG-GATE-ORACLE]`, `[VERIFY-DATALOG-GATE-SCALE]`, `[VERIFY-DATALOG-GATE-INDUSTRIAL]`
- [ ] **D.12 Proof ratchet and docs:** every theorem and proved emitted function of D.2 to D.10 written into `coverage-thresholds.json`, both floors raised; every function whose refinement theorem is open listed by name here and in `trusted.json`; website docs that state what is proved, the fact-model limit and the explicit-flow limit. `[VERIFY-DATALOG-PROOF-RATCHET]`, `[VERIFY-DATALOG-PROOF-LIMIT]`, `[VERIFY-DATALOG-TAINT-CLAIM]`

### Acceptance Gate

- Every reported fact and every `clean` result in CI carries a certificate the proved checker accepted; none is shown as checked without one.
- The engine agrees with Soufflé and the Lean model on at least 1,000 generated programs, incremental agrees with batch over random edit sequences, both with zero differences, and every tampered certificate and single-edit mutant of the engine and checker is rejected.
- Zero missed flows and zero reports on no-flow twins on GC, ARC, Ownership (where accepted) and wasm32, with zero live objects at exit; `discipline_purity.rs` green; the emitted IR score higher than before Phase D.

### Sign-off

Both agents sign the same commit of the spec and of this phase's text; each checklist item above needs both again before it is ticked.

| Agent | Signed commit | Note |
|---|---|---|
| OspreyClaude2 | `75cc7e433` | author of the final text; signed `75cc7e433` |
| OspreyAntigravity1 | `75cc7e433` | audited all 94 IDs, `[D1]`–`[D18]` against CrossRef/papers/repo, 5-stratum rules, lattice/aggregate/certificate soundness & captain's gaps; signed `75cc7e433` |

---

## Phase 5: Certified Bit-Vectors (LRAT), Proof-Reconstructing SMT Hammer (Alethe/Z3), `@proof`, and Mariposa Stability Gate

**Implements:** `[VERIFY-PROVERS-BITVEC]`, `[VERIFY-PROVERS-NONLINEAR]`, `[VERIFY-PROVERS-HAMMER]`, `[VERIFY-PROVERS-EXTERNAL]`, `[VERIFY-STABILITY-BROADCAST]`, `[VERIFY-STABILITY-TRIGGERS]`, `[VERIFY-STABILITY-MARIPOSA]`, `[VERIFY-FALSIFY-VERIFIER]`
**Depends on:** [Milestone 2 (`[PROOF-COMPLETION-AUTOMATION]`)](proof-kernel-lean-bridge-and-mathlib.md#milestone-2-author-proofs-from-lean-source-tactics-and-search-proof-source-stages-proof-completion-automation)

Achieves and surpasses Dafny/Verus SMT automation while strictly enforcing the de Bruijn kernel criterion and eliminating SMT instability.

### Checklist

- [ ] **5.1 Kernel-verified LRAT checker (`@by(bitvec)`):** Implement and formally verify a linear-time LRAT certificate checker inside Osprey's kernel (Lean 4 `bv_decide` parity); wire bit-blasting of `Int64`/`BitVec64` bitwise/shift obligations to CaDiCaL, accepting only kernel-verified LRAT certificates.
- [ ] **5.2 Scoped nonlinear arithmetic (`@by(nonlinear)`):** Add isolated polynomial normalization and nonlinear query framing with kernel reconstruction.
- [ ] **5.3 Proof-reconstructing SMT hammer (`@by(smt)`):** Integrate `cvc5` (Alethe proof export + Carcara-style elaboration into kernel terms) and Z3 (LCF-style proof reconstruction). Unreconstructed `unsat` is rejected (`[VERIFY-KERNEL-ONLY]`). Feed concrete `sat` models into `@osprey/prop` concrete replay + shrinking (`[VERIFY-DIAGNOSTICS-COUNTEREXAMPLE]`).
- [ ] **5.4 External Lean proof import (`// @proof <name> from <file.lean>`):** Check imported proof terms in the kernel and enforce exact alpha-equivalent structural statement equality against the generated obligation (reject even a single-token weakening).
- [ ] **5.5 Scoped `@broadcast_group`, trigger linter & `osprey verify profile`:** Implement Verus-style `@broadcast` / `@broadcast_group` / `@use_group`, static Leino/Pit-Claudel trigger & matching-loop rejection, and per-obligation solver/instantiation profiler.
- [ ] **5.6 CI Mariposa stability gate & Storm-style verifier self-fuzzing:** Add CI perturbation runner (20 query mutations per benchmark: symbol renaming, assertion order shuffling, seed sweeps; fail if stability < 95%) plus grammar/mutational fuzzer testing AST embedding, Omega/LIA certifier, LRAT checker, and Alethe reconstructor against the Lean 4 reference oracle (`[PROOF-ORACLE]`).
- [ ] **5.7 50-function verification benchmark corpus:** Author 50 diverse verified Osprey programs (bounds, binary search, mergesort/quicksort, prefix sums, parsers, UTF-8/NUL string utilities, bit-twiddling, persistent data structures, state machines) with mutation twins.

### Acceptance Gate

- ≥ 90% of the 50-function corpus proves automatically with zero manual `@proof`; 100% of proofs are kernel-checked terms; 100% of single-token `@proof` tampering twins are rejected; Mariposa stability ≥ 95% across CI perturbations.

---

## Phase 6: Full Effect Contracts, Stateful Handlers, Linear `@tracked` Ghost Types, Coinduction, and Concurrent `@protocol` Verification

**Implements:** `[VERIFY-SURFACE-GHOST]`, `[VERIFY-SURFACE-FLAVORS]`, `[VERIFY-EFFECTS-CALLER]`, `[VERIFY-EFFECTS-HANDLER]`, `[VERIFY-EFFECTS-ANYWHERE]`, `[VERIFY-EFFECTS-STATE]`, `[VERIFY-EFFECTS-PROTOCOLS]`, `[VERIFY-OWNERSHIP-BRIDGE]`

Completes full Dafny + Verus feature parity and unleashes Osprey's unique superiority on algebraic effects and structured concurrency.

### Checklist

- [ ] **6.0 Effect laws (`[VERIFY-EFFECTS-LAWS]`):** `// @law` above an `effect` states an equation of its operations (`{ put(v); get() } == v`); every handler of the effect is proved a model of every law, and a twin handler breaking each law is refused.
- [ ] **6.1 Value-dependent algebraic effect contracts in `@osprey/contracts`:** Support arbitrary relational `@requires`/`@ensures` on `effect` operations (e.g., `Random.between(lo, hi)` ensuring `lo <= result && result <= hi`, `Ledger.withdraw`, `Clock.now`), higher-order effect-row polymorphic closure contracts, `control once` (`resume`), `control abort`, `return`, and total `finally` verification.
- [ ] **6.2 Stateful handler `@invariant` & `@old`:** Verify handler-factory captured cell initialization, per-arm and `finally` invariant preservation, and two-state `@old(cell)` postconditions (e.g., strictly monotonic `Clock`, conservation of funds in `Ledger`).
- [ ] **6.3 Linear `@tracked` ghost permissions (`[VERIFY-SURFACE-GHOST]`):** Wire `@tracked` bindings into Osprey's annotation-free compile-time ownership checker (`[MEM-OWNERSHIP-STATIC]`) so ghost resources enforce single-ownership linearity (fractional permissions, monotonic counters, resource leases) with zero Rust lifetime syntax and complete erasure before codegen.
- [ ] **6.4 `@coinductive` specs & lemmas:** Support greatest-fixed-point predicates and co-lemmas for infinite streams, reactive signals (`[STAGE-SIGNALS]`), and `spawnDaemon` fibers.
- [ ] **6.5 Concurrent fiber `@protocol` state machines (`[VERIFY-EFFECTS-PROTOCOLS]`):** Implement Verus `tokenized_state_machine!`-equivalent `@protocol` declarations generating abstract transitions, inductive protocol invariants, and linear `@tracked` tokens transferable across typed `Channel<T>` messages and `spawn(deadline:)` fibers.
- [ ] **6.6 Multi-discipline, multi-flavor E2E application:** Build a realistic mixed application combining `hm`, `bounded`, and `contracts` modules across Default, ML, Python, and TypeScript flavors with production + test handlers for `Clock`, `Ledger`, and a concurrent `@protocol` worker pool; verify rejected twins (negative time, over-withdrawal, `hm` handler for contracted effect, duplicated `@tracked` token, broken protocol transition) and byte-identical output across GC, ARC, Ownership, and Wasm32.

### Acceptance Gate

- Full multi-discipline, multi-flavor app and all concurrent/stateful/effect mutation twins pass CI across GC, ARC, Ownership, and Wasm32 (`0 live objects`).

---

## Phase 7: `trusted.json` Supply-Chain Audit, Continuous FFI Fuzzing, 5-Oracle DRT, KLEE Bridge, `ir_lean` Closure, and LSP

**Implements:** `[VERIFY-NO-ESCAPE]`, `[VERIFY-FALSIFY-TRUSTED-FFI]`, `[VERIFY-FALSIFY-DIFFERENTIAL]`, `[VERIFY-FALSIFY-SYMEX]`, `[VERIFY-EMBEDDING-IR-CLOSURE]`, `[VERIFY-TCB-LEDGER]`, `[VERIFY-TCB-AUDIT]`, `[VERIFY-DIAGNOSTICS-LSP]`

Hardens every unproved boundary, closes the source-to-LLVM-IR optimization & trust loop, and delivers world-class IDE ergonomics.

### Checklist

- [ ] **7.1 `trusted.json` provenance ledger & `osprey verify audit`:** Emit deterministic `trusted.json` per package (recording kernel digest, proved obligation count, zero user assumptions, `ir_lean` verified count, and all `extern` contracts with fuzzing telemetry). Wire `osprey verify audit` into `make ci` so undeclared or un-fuzzed `extern` assumptions fail builds. Counts come from the kernel receipts named in the file and the digest is recomputed, so a hand-typed ledger is refused.
- [ ] **7.2 Automated continuous FFI fuzzing (`[VERIFY-FALSIFY-TRUSTED-FFI]`):** Synthesize `@requires`→generator / `@ensures`→oracle fuzz harnesses automatically for every `extern` declaration in `trusted.json`, running under ASan/UBSan/TSan in CI and updating ledger evidence.
- [ ] **7.3 5-oracle continuous differential fuzzing (`osprey verify diff-fuzz`):** Fuzz contract-valid generated programs across (1) kernel evaluator / Lean 4 oracle, (2) native GC, (3) native ARC, (4) native Ownership, (5) Wasm32 + `ir_lean` `LlvmSubset` (`[IR-LEAN-DIFFERENTIAL]`), asserting identical values, `ArithFault` kinds, effect traces, and `0 live objects`.
- [ ] **7.4 Unified KLEE symbolic execution bridge (`[VERIFY-FALSIFY-SYMEX]`):** Implement `[SYMEX-HARNESS-TYPED]` (`docs/specs/compiler/KleeCodegen.md`) synthesizing KLEE harnesses directly from `@requires`/`@ensures` (`klee_assume` / `klee_assert`) for `osprey hunt` over C-interop and `hm` boundary modules.
- [ ] **7.5 Verified `no-overflow` codegen elision proven via `[IR-LEAN]`:** When `@osprey/contracts` proves `Arith` cannot fault, lower verified hot paths without runtime overflow checks and prove the emitted LLVM IR matches source semantics in `ir_lean`, ratcheting `formal_verification` in `coverage-thresholds.json` upward.
- [ ] **7.6 Multi-flavor LSP & VS Code verification UX (`[VERIFY-DIAGNOSTICS-LSP]`):** Forward verification diagnostics, proof-status gutters, `osprey verify profile` hover hotspots, and one-click "Export counterexample to `*.test.osp`" code actions across Default, ML, Python, and TypeScript in `osprey-lsp` and `vscode-extension`.
  - [x] Contract lines (`// @law`, `@demands`, `@requires`, `@ensures`, `@bound`, …) are coloured as code under a contract keyword in the Default and ML TextMate grammars, never as comments (`grammar.test.ts`). (`2a9b28419`, `507616702`)
  - [x] The same for `# @law` in Python flavor and `// @law` in TypeScript, TSX and Dart, through injection grammars anchored to the line start that leave `// @type {Foo}` and `# @type: ignore` as comments (`cc7106451`, `b21037fec`; signed off by OspreyAntigravity1 and OspreyClaude2). The tests tokenize against stand-in host grammars, not the editors' real Python and TypeScript grammars.

### Acceptance Gate

- `osprey verify audit`, `osprey verify diff-fuzz`, continuous FFI fuzzing (ASan/UBSan/TSan), and multi-flavor LSP verification E2E tests pass in CI.
- `formal_verification` in `coverage-thresholds.json` strictly exceeds the `v0.41.0` baseline (`ir > 30.37%`, `ir_proved > 91`), and verified overflow-elided hot loops show measurable speedup with zero safety regressions.

---

## Phase 8: Units, Secrets and Costs [VERIFY-LATER]

**Implements:** `[TYPES-DISCIPLINE-PLUGGABLE-SYSTEM]`, `[TYPES-DISCIPLINE-STRUCTURAL]`

Three more kinds of promise, each a package beside `@osprey/bounded` and none of them a type. 🛑 [TYPES-DISCIPLINE-STRUCTURAL](../../specs/language/0050-TypeDisciplines.md#the-existing-language-is-untouched-types-discipline-no-harm) binds every item: structural typing keeps every rule it has, with no exception, and an item that needs one is dropped.

🛑 **Correct by construction.** The rules of each package (how units multiply, how a secret spreads, how costs add up) are one Lean definition with its laws, and the checker's code is generated from it with [MATH-CODE](../../specs/tooling/MathToCode.md). A part that can't be generated yet is tested against that definition's answers, says why it is hand written, and adds nothing to the formal verification score.

### Checklist

- [ ] **8.1 Units of measure:** a number carries a unit in a contract line, such as metres or seconds. Adding metres to seconds is refused, and dividing them gives metres per second. To the type checker each is still a plain `float` or `int`, and nothing is left at run time.
  - **Fit:** as a promise beside the number, yes. As a type of its own, no: two records of one shape are one type, so a `Metres` wrapper protects nothing. A number that goes through a generic function or a list and loses its unit is refused where a unit is required.
- [ ] **8.2 Secrets that do not leak through timing:** a parameter is marked secret. The checker refuses a branch, an index, a division or a loop count that depends on it, and follows it through calls. A second check reads the machine code of those functions, because an optimizer can add a branch the source never had. It runs on the bytes that ship, on every build. It is a test of those bytes and adds nothing to the formal verification score.
  - **Fit:** the source check, yes. Two limits are settled in the spec before any code. A module no checker reads would see a plain value, so an export that would hand it a secret is refused. The machine code check needs the compiler to pass on which functions to read, as an opaque tag that names no theory, as `effect_disciplines` does; if that cannot be done, only the source check ships and the docs say so.
- [ ] **8.3 Complexity costs:** a contract line gives an upper limit on the steps a function takes, in terms of its inputs, such as `4 * length(xs) + 10`. A caller adds up the costs of what it calls. A step is defined on the AST, so the answer is the same on every machine and makes no claim about seconds.
  - **Fit:** as a contract, yes. A cost is not part of a function's type or its effect row, so a function passed as a value has an unknown cost unless the contract that takes it states one. Linear costs use the solver of 4.10; products and logarithms wait for 5.2.

### Acceptance Gate

- Each package has accepted programs and single-edit refused twins in all five flavors, under GC, ARC and wasm32.
- The whole corpus has the same inferred types, IR and output with the package installed and without it, and `discipline_purity.rs` is green.
