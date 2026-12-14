# Certified Datalog Fact Layer [VERIFY-DATALOG]

**Status:** Normative specification. Nothing here is built. Delivery, dependencies and gates are Phase D of [the contracts and verified code plan](../../plans/proofs/contracts-and-verified-code.md#phase-d-certified-datalog-fact-layer). It extends [0058-ContractsAndVerifiedCode.md](0058-ContractsAndVerifiedCode.md) and obeys every invariant of its section 2.

## 1. Goal [VERIFY-DATALOG-GOAL]

A whole-program certified fact layer for Osprey: facts are extracted from the canonical AST, rules are plain Osprey Datalog, and **every answer is independently checked in Osprey's proof kernel**. Every derived fact carries a minimal-height proof tree accepted by the kernel-verified checker, and every negative ("no such fact") answer carries a stratum closure certificate. The engine is compiled and incremental at Soufflé / Differential Dataflow scale, yet runtime soundness does not trust the engine — while every line of both the checker and the engine is also formally verified in the kernel and down to emitted LLVM IR via `ir_lean`.

No published system combines these properties. Soufflé compiles rules to specialised native code and computes proof trees for debugging, without verifying either the engine or its proofs [D1, D4]. Benzaken et al. and Bégay et al. certify Datalog engines and optimizations in Coq, without industrial concurrent data structures, incremental maintenance, or emitted-IR proofs [D5, D15]. Tantow et al. verify positive Datalog proof traces in Lean, without stratified negation closure or an industrial compiled engine [D6]. Differential Dataflow and DBSP deliver incremental recursive view maintenance, without kernel-checked provenance certificates or emitted-IR proofs [D7, D13]. This specification mandates all of them together.

## 2. Language and Semantics [VERIFY-DATALOG-LANGUAGE]

- **`[VERIFY-DATALOG-LANGUAGE-RULES]`** A rule MUST be a plain Osprey value built with `@osprey/datalog`: a head atom and a list of positive atoms, negated atoms, and comparisons over constants and variables. There MUST NOT be new syntax, a new AST node, or a new flavor construct for rules (`[VERIFY-DISCIPLINE]`).
- **`[VERIFY-DATALOG-LANGUAGE-SAFE]`** Every variable occurring in a head atom, a negated atom, or a comparison MUST occur in a positive atom of the same rule body (range-restriction). A rule violating safety MUST be rejected by name before evaluation.
- **`[VERIFY-DATALOG-LANGUAGE-STRATIFIED]`** A program MUST be stratifiable: its predicate precedence graph MUST contain no cycle with a negative edge (Abiteboul, Hull, Vianu, Proposition 15.2.7 [D8]). An unstratifiable program MUST be rejected naming at least one relation on the negative cycle. Well-founded and stable-model semantics for unstratified programs are out of scope.
- **`[VERIFY-DATALOG-SEMANTICS-MODEL]`** The normative meaning of a program on an input database MUST be its stratified fixpoint semantics, which is independent of the chosen stratification (Theorem 15.2.10 [D8]) and yields a minimal model extending the input (Proposition 15.2.11 [D8]). This semantics MUST be formalized once in Lean, and every proof and oracle requirement in this specification MUST be stated against it.
- **`[VERIFY-DATALOG-SEMANTICS-DETERMINISTIC]`** Every relation is a mathematical set; its printed and serialized order MUST be ascending lexicographic order of its tuples. The same program and input MUST produce byte-identical output and certificates across GC, ARC, Ownership (where accepted), and Wasm32, whether executed sequentially or in parallel.
- **`[VERIFY-DATALOG-SEMANTICS-FINITE]`** Constants are integers, strings, and interned symbols. Rules MUST NOT invoke value-inventing functions that create fresh constants outside the active domain, guaranteeing finite termination for every valid program.

## 3. Facts [VERIFY-DATALOG-FACTS]

- **`[VERIFY-DATALOG-FACTS-AST]`** Input facts MUST be extracted exclusively from the Protocol v3 canonical AST (`[VERIFY-EMBEDDING-AST]`) and the resolved module graph. Extractors MUST NOT parse raw source text and MUST NOT live in `src/toolchain/crates/` (`[VERIFY-DISCIPLINE]`, `discipline_purity.rs` green).
- **`[VERIFY-DATALOG-FACTS-SCHEMA]`** Every EDB/IDB relation, rule IR, derivation DAG, and certificate wire type MUST be declared in typeDiagram (`src/toolchain/schemas/facts.td`); extractors, engine relation types, and `tdbin` codecs MUST be generated from it.
- **`[VERIFY-DATALOG-FACTS-FLAVORS]`** Equivalent programs lowering to the same canonical AST across Default, ML, Python, and TypeScript flavors MUST produce identical facts (modulo source positions).
- **`[VERIFY-DATALOG-FACTS-TOTAL]`** Every extractor MUST account for every canonical AST node variant. Any unmodelled node MUST emit an `unmodelled(kind, file, line, col)` fact; any analysis whose result depends on an `unmodelled` fact MUST surface that dependency and MUST NOT report a clean/verified verdict.

## 4. Engine [VERIFY-DATALOG-ENGINE]

- **`[VERIFY-DATALOG-ENGINE-COMPILED]`** Rules MUST be compiled at build time into specialised Osprey code per rule (lowered to native LLVM / Wasm32), following Soufflé's synthesis architecture [D1]. There MUST NOT be a generic rule interpreter on the production evaluation path.
- **`[VERIFY-DATALOG-ENGINE-SEMINAIVE]`** Each stratum MUST be evaluated by semi-naive fixpoint iteration, joining each rule only against tuples newly derived in the previous round.
- **`[VERIFY-DATALOG-ENGINE-INDEX]`** Relation indexes MUST be selected automatically as a minimum index cover serving every search pattern in the program via Dilworth's minimum chain-cover reduction (Subotić et al. [D2]). Users MUST NOT be required to declare indexes manually.
- **`[VERIFY-DATALOG-ENGINE-BRIE]`** Dense relations MUST be stored in a Brie specialized concurrent trie [D3] and sparse ordered relations in a specialized concurrent B-tree [D14]; storage selection MUST be automatic.
- **`[VERIFY-DATALOG-ENGINE-PARALLEL]`** Independent rule evaluations and tuple joins within a round MUST support fiber-parallel execution where the target provides fibers, and MUST produce the exact set of the sequential run (`[VERIFY-DATALOG-SEMANTICS-DETERMINISTIC]`).
- **`[VERIFY-DATALOG-ENGINE-SCALE]`** The engine MUST meet the scale and throughput gates of Section 9 and Phase D.9. A toy or interpreted engine MUST NOT satisfy this specification.

## 5. Incremental Evaluation [VERIFY-DATALOG-INCREMENTAL]

- **`[VERIFY-DATALOG-INCREMENTAL-MODEL]`** After an edit, derived relations MUST be updated incrementally from changed input facts using Differential Dataflow over arbitrarily nested iteration [D7], grounded algebraically in DBSP Z-set streams (`I(D(s)) = s`, `Q^Δ = D ∘ Q ∘ I` [D13]) to support both insertions and deletions across stratified negation and recursion.
- **`[VERIFY-DATALOG-INCREMENTAL-EQUAL]`** After any arbitrary sequence of insertions and deletions, the incremental state MUST equal the result of evaluating the final input database from scratch (`[VERIFY-DATALOG-SEMANTICS-MODEL]`).
- **`[VERIFY-DATALOG-INCREMENTAL-LSP]`** `osprey lsp` MUST answer fact and taint queries from the incremental state. A single-function edit on the repository corpus MUST meet the latency and delta-work bounds recorded in Phase D.9.

## 6. Provenance and Certificates [VERIFY-DATALOG-CERT]

Runtime soundness enforces **dual-layer defense-in-depth**: no answer trusts the engine at runtime (every answer passes the kernel-verified checker below), AND every engine pass is independently verified under Section 7.

- **`[VERIFY-DATALOG-CERT-ANNOTATIONS]`** The engine MUST store with each derived tuple its producing rule identifier and the height of its minimal proof tree, updating the annotation whenever a strictly shorter derivation is discovered — the provenance annotation strategy of Zhao, Subotić, and Scholz, which reports `1.31×` average runtime overhead and `1.76×` average memory overhead on large-scale analyses [D4].
- **`[VERIFY-DATALOG-CERT-DERIVATION]`** Every reported derived fact MUST carry a derivation witness: a ground rule instance whose positive body tuples have strictly smaller height, terminating in EDB input facts (minimal-height guarantee of [D4], ruling out circular self-justifications).
- **`[VERIFY-DATALOG-CERT-CLOSURE]`** Every stratum `S_k` MUST be certified by two mechanical checks: (a) *minimality/soundness* — every tuple in `S_k` has a valid finite-height derivation in the certificate DAG; and (b) *fixpoint completeness* — a single-pass check over the sorted materialized stratum relations verifying that no ground rule instance over `S_k` and lower strata `S_{<k}` derives a tuple outside `S_k`. Together these establish that `S_k` is the unique minimal stratified model (`[VERIFY-DATALOG-SEMANTICS-MODEL]`).
- **`[VERIFY-DATALOG-CERT-NEGATION]`** Every negated atom `¬q(t)` used in a derivation at stratum `k` MUST be justified by verifying `t ∉ S_j` against the certified sorted materialized relation `S_j` of lower stratum `j < k` (closing the negation gap left open by [D4]).
- **`[VERIFY-DATALOG-CERT-KERNEL]`** Every certificate MUST be checked by a small checker written in Osprey whose soundness against the Lean semantics is proved inside Osprey's proof kernel (extending the kernel-verified checking of [D6] and mechanized semantics of [D5] to stratified negation and closure). Any result lacking an accepted certificate MUST NOT be reported as checked (`[VERIFY-KERNEL-ONLY]`).
- **`[VERIFY-DATALOG-CERT-FORMAT]`** Certificates MUST be encoded in `tdbin` from `facts.td` as content-shared derivation DAGs plus sorted stratum closures so shared sub-derivations are stored once.

## 7. What Is Proved [VERIFY-DATALOG-PROOF]

Every line of the Datalog semantics, checker, and engine MUST be formally verified in Osprey's proof kernel, replayed across GC, ARC, and Wasm32, with rejected single-edit mutation twins (`[VERIFY-MUTATION]`).

- **`[VERIFY-DATALOG-PROOF-SEMANTICS]`** The Lean semantics MUST be proved well-defined, stratification-independent, and minimal (`Theorem 15.2.10` and `Proposition 15.2.11` [D8]), replayed in Osprey's proof kernel.
- **`[VERIFY-DATALOG-PROOF-CHECKER]`** The certificate checker MUST be proved sound in the kernel: if the checker accepts a derivation or stratum closure, the certified relations equal the Lean stratified semantics.
- **`[VERIFY-DATALOG-PROOF-ENGINE]`** Semi-naive evaluation, Dilworth minimum-index selection and Brie/B-tree lookup/insert invariants, and Differential Dataflow / DBSP Z-set incremental updates MUST each be proved sound, complete, and terminating against the Lean semantics for every valid program and input [D5, D13, D15].
- **`[VERIFY-DATALOG-PROOF-IR]`** The compiled `--memory=arc` LLVM IR of BOTH the certificate checker AND the compiled engine (semi-naive loop, index lookup, Brie/B-tree primitives, incremental delta operators) MUST be translated via `ir_lean` and verified against the Lean models under `[MATH-CODE]` (with live source-mutation rejection). Any function whose universal input refinement theorem is still open MUST record that exact boundary explicitly in the plan.
- **`[VERIFY-DATALOG-PROOF-RATCHET]`** Every kernel-checked theorem and `ir_lean` emitted-IR function MUST be recorded in `src/toolchain/benchmarks/proof/proof-coverage-floor.json`, strictly ratcheting both `EMITTED IR PROVED` and overall floors upward (`[PROOF-COVERAGE-RATCHET]`).

## 8. First Analysis: Network Taint & Capability Flow to Foreign Code [VERIFY-DATALOG-TAINT]

- **`[VERIFY-DATALOG-TAINT-SOURCES]`** Untrusted sources MUST include values received from HTTP requests/responses and WebSocket messages (`[HTTP]`, `[HTTP-SERVER]`), plus capability-origin facts (`instance` / handler bindings), declared as extensible EDB relations in `facts.td` (never hardcoded in compiler crates).
- **`[VERIFY-DATALOG-TAINT-SINKS]`** Privileged sinks MUST include arguments to `extern` foreign functions (`[FFI-PTR]`, `[FFI-CALLBACKS]`) and extensible effect/process/filesystem sink declarations in `facts.td`.
- **`[VERIFY-DATALOG-TAINT-FLOW]`** Flow MUST track assignments, calls and returns, record and collection fields, closures, capability propagation, `perform` into every matching handler arm, and `resume`. Call and return edges MUST obey the realizable-path (balanced-parentheses) condition of Reps, Horwitz, and Sagiv [D12] so flow never propagates along unrealizable cross-caller return paths.
- **`[VERIFY-DATALOG-TAINT-MAY]`** The analysis MUST over-approximate conservatively: unresolved dynamic calls or unmodelled constructs MUST assume flow propagation and report `unresolved` / `unmodelled` rather than a silent false negative.
- **`[VERIFY-DATALOG-TAINT-CLAIM]`** The v1 analysis tracks **explicit** data and capability flow; it MUST NOT claim timing- or implicit-channel noninterference (which requires an IFC type discipline [D10]). Reports and documentation MUST state this boundary explicitly.
- **`[VERIFY-DATALOG-TAINT-DIAGNOSTIC]`** Each reported taint or capability violation MUST emit one diagnostic conforming to `[VERIFY-DIAGNOSTICS-FORMAT]` naming the source, sink, and shortest path extracted directly from the minimal-height proof tree (`[VERIFY-DATALOG-CERT-DERIVATION]`).
- **`[VERIFY-DATALOG-TAINT-CONTRACTS]`** Derived facts MUST be consumable by `@osprey/contracts` obligations ONLY when accompanied by an accepted kernel certificate. A sanitizer MUST be recognized only when its `@osprey/contracts` specification proves the sink's required property; unproved sanitizer allowlists MUST be rejected.

## 9. Gates [VERIFY-DATALOG-GATE]

- **`[VERIFY-DATALOG-GATE-ORACLE]`** Soufflé MUST serve as the differential oracle in CI (existing Linux proof job, test-only dependency, never shipped): at least `1,000` `@osprey/prop`-generated safe stratified programs (covering mutual recursion, multiple strata, and negation) MUST match Soufflé relation-for-relation with `0` divergences.
- **`[VERIFY-DATALOG-GATE-SCALE]`** Benchmarks on the full Osprey repository corpus and a synthetic `>= 1,000,000`-tuple corpus MUST measure facts, tuples, throughput relative to Soufflé, memory, certificate-check cost, and incremental LSP update cost against the concrete thresholds recorded in Phase D.9; thresholds MUST only tighten, and CI gates MUST assert deterministic work/tuple bounds (never flaky wall-clock assertions).
- **`[VERIFY-DATALOG-GATE-MUTATION]`** Tampered certificates (wrong rule ID, non-strict height, dropped closure check, omitted tuple, forged negation witness) AND single-edit engine mutants MUST be 100% rejected.
- **`[VERIFY-DATALOG-GATE-TAINT]`** Every flow construct in `[VERIFY-DATALOG-TAINT-FLOW]` MUST have a positive flow fixture and a clean twin in every flavor that expresses it, with `0` missed flows and `0` false reports on clean twins across GC, ARC, Ownership (where accepted), and Wasm32.

## 10. Decisions [VERIFY-DATALOG-DECISIONS]

- **`[VERIFY-DATALOG-DECISIONS-LATTICE]` Relational core in v1; Flix-style monotone lattices scheduled for v2.** Flix generalizes Datalog to finite-height lattices and monotone functions [D9], which can unify `@osprey/bounded` intervals and taint security lattices inside one fixpoint engine. Lattice relations are deferred from v1 for two concrete reasons: (1) minimal-height proof trees and kernel trace checkers [D4, D5, D6] are established for set relations, and (2) `Int64` interval chains reach height `2^64`, requiring kernel-verified widening operators beyond the finite-domain semantics of Section 2. In v1, `@osprey/bounded` stays a standalone discipline that may consume certified Datalog facts; v2 adds lattice strata gated on kernel-checked join-semilattice axioms and widening termination proofs.
- **`[VERIFY-DATALOG-DECISIONS-IFC]` Whole-program certified Datalog + contract sanitizers, not pervasive JFlow labels.** Security type systems prove noninterference [D10], and JFlow makes them expressive via decentralized labels, polymorphism, and inference [D11], but both require security-label annotations across module signatures and cannot audit unannotated existing code across Default, ML, Python, and TypeScript flavors. Whole-program Datalog covers all flavors with zero per-variable label tax while bridging into `@osprey/contracts` for proved declassification/sanitizers; a dedicated IFC discipline over spec 0050 remains composable on top of these facts.
- **`[VERIFY-DATALOG-DECISIONS-IFDS]` IFDS realizable-path core hosted inside full relational Datalog (not a standalone IFDS solver).** Reps, Horwitz, and Sagiv's IFDS framework solves finite distributive dataflow problems precisely in $O(ED^3)$ via graph reachability [D12], so Osprey adopts IFDS's call-return realizable-path encoding for the distributive taint-propagation core. However, resolving higher-order closures, dynamic algebraic effect handlers (`perform` → `handle`), field/collection aliasing, and future points-to relations is **non-distributive** and exceeds standalone IFDS [D12]. Hosting the IFDS taint rules inside full stratified relational Datalog preserves $O(ED^3)$ realizable-path precision where distributive while unifying non-distributive relational facts in one certified engine.

## 11. References [VERIFY-DATALOG-REFERENCES]

Every author list, title, venue, DOI, theorem number, and numeric claim above was verified directly against CrossRef or the published PDF on 2026-12-14.

- [D1] H. Jordan, B. Scholz, P. Subotić, "Soufflé: On Synthesis of Program Analyzers," *CAV 2016*, LNCS 9780, pp. 422–430, [DOI](https://doi.org/10.1007/978-3-319-41540-6_23).
- [D2] P. Subotić, H. Jordan, L. Chang, A. Fekete, B. Scholz, "Automatic Index Selection for Large-Scale Datalog Computation," *PVLDB* 12(2):141–153, 2018, [DOI](https://doi.org/10.14778/3282495.3282500).
- [D3] H. Jordan, P. Subotić, D. Zhao, B. Scholz, "Brie: A Specialized Trie for Concurrent Datalog," *PMAM@PPoPP 2019*, pp. 31–40, [DOI](https://doi.org/10.1145/3303084.3309490).
- [D4] D. Zhao, P. Subotić, B. Scholz, "Debugging Large-scale Datalog: A Scalable Provenance Evaluation Strategy," *ACM TOPLAS* 42(2), Article 7, 2020, [DOI](https://doi.org/10.1145/3379446).
- [D5] V. Benzaken, É. Contejean, S. Dumbrava, "Certifying Standard and Stratified Datalog Inference Engines in SSReflect," *ITP 2017*, LNCS 10499, pp. 171–188, [DOI](https://doi.org/10.1007/978-3-319-66107-0_12). Its authors note that the stratified extension is preliminary.
- [D6] J. Tantow, L. Gerlach, S. Mennicke, M. Krötzsch, "Verifying Datalog Reasoning with Lean," *ITP 2025*, LIPIcs 352, 36:1–36:19, [DOI](https://doi.org/10.4230/LIPIcs.ITP.2025.36).
- [D7] F. McSherry, D. G. Murray, R. Isaacs, M. Isard, "Differential Dataflow," *CIDR 2013*, [paper](https://www.microsoft.com/en-us/research/publication/differential-dataflow/).
- [D8] S. Abiteboul, R. Hull, V. Vianu, *Foundations of Databases: The Logical Level*, Addison-Wesley, 1995, ISBN `0-201-53771-0`, Chapter 15 ("Negation in Datalog"), [chapter](https://webdam.di.ens.fr/Alice/pdfs/Chapter-15.pdf).
- [D9] M. Madsen, M.-H. Yee, O. Lhoták, "From Datalog to Flix: A Declarative Language for Fixed Points on Lattices," *PLDI 2016*, pp. 194–208, [DOI](https://doi.org/10.1145/2908080.2908096).
- [D10] D. Volpano, C. Irvine, G. Smith, "A Sound Type System for Secure Flow Analysis," *Journal of Computer Security* 4(2–3):167–187, 1996, [DOI](https://doi.org/10.3233/JCS-1996-42-304).
- [D11] A. C. Myers, "JFlow: Practical Mostly-Static Information Flow Control," *POPL 1999*, pp. 228–241, [DOI](https://doi.org/10.1145/292540.292561).
- [D12] T. Reps, S. Horwitz, M. Sagiv, "Precise Interprocedural Dataflow Analysis via Graph Reachability," *POPL 1995*, pp. 49–61, [DOI](https://doi.org/10.1145/199448.199462).
- [D13] M. Budiu, T. Chajed, F. McSherry, L. Ryzhyk, V. Tannen, "DBSP: Automatic Incremental View Maintenance for Rich Query Languages," *PVLDB* 16(7):1601–1614, 2023, [DOI](https://doi.org/10.14778/3587136.3587137).
- [D14] H. Jordan, P. Subotić, D. Zhao, B. Scholz, "A Specialized B-tree for Concurrent Datalog Evaluation," *PPoPP 2019*, pp. 327–339, [DOI](https://doi.org/10.1145/3293883.3295719).
- [D15] P.-L. Bégay, P. Crégut, J.-F. Monin, "Developing and Certifying Datalog Optimizations in Coq/MathComp," *CPP 2021*, pp. 190–204, [DOI](https://doi.org/10.1145/3437992.3439913).
