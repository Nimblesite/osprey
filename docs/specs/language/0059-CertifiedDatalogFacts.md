# Certified Datalog Fact Layer [VERIFY-DATALOG]

**Status:** Normative specification. Nothing here is built. Delivery, dependencies and gates are the Datalog phase of [the contracts and verified code plan](../../plans/proofs/contracts-and-verified-code.md#phase-d-certified-datalog-fact-layer). It extends [0058-ContractsAndVerifiedCode.md](0058-ContractsAndVerifiedCode.md) and obeys every invariant of its section 2.

## 1. Goal [VERIFY-DATALOG-GOAL]

A whole-program fact layer for Osprey: facts are read from the canonical AST, rules are Datalog, and **every answer is checked**. A fact the layer reports carries a derivation the proof kernel accepts, and "no such fact" carries a closure certificate. The engine is fast in the way Soufflé is fast, and its answers do not rest on trusting the engine.

No published system combines these. Soufflé compiles rules to specialised code and explains tuples with proof trees, without checking either [D1, D4]. Benzaken et al. prove an engine correct in Coq, without industrial performance [D5]. Tantow et al. check a reasoner's proofs with a verified Lean checker, for positive derivations [D6]. This specification requires all three at once, plus incremental answers for the editor.

## 2. Language and Semantics [VERIFY-DATALOG-LANGUAGE]

- **`[VERIFY-DATALOG-LANGUAGE-RULES]`** A rule is a plain Osprey value built with the `@osprey/datalog` package: a head atom and a list of positive atoms, negated atoms and comparisons over constants and variables. There MUST NOT be new syntax, a new AST node or a new flavor construct for rules.
- **`[VERIFY-DATALOG-LANGUAGE-SAFE]`** Every variable of a head, a negated atom or a comparison MUST occur in a positive atom of the same body. A rule that breaks this is refused by name before evaluation.
- **`[VERIFY-DATALOG-LANGUAGE-STRATIFIED]`** A program MUST be stratifiable: its precedence graph has no cycle through a negative edge (Abiteboul, Hull, Vianu, Proposition 15.2.7 [D8]). A program that is not is refused, naming one relation on the cycle. Well-founded and other semantics for unstratified programs are out of scope.
- **`[VERIFY-DATALOG-SEMANTICS-MODEL]`** The meaning of a program on an input is its stratified semantics, which does not depend on the stratification chosen (Theorem 15.2.10 [D8]) and is a minimal model of the program extending the input (Proposition 15.2.11 [D8]). This definition is written once, in Lean, and every other requirement of this document is stated against it.
- **`[VERIFY-DATALOG-SEMANTICS-DETERMINISTIC]`** A result is a set. Its printed and serialized order is the ascending order of its tuples. The same program and input MUST give byte-identical output on GC, ARC, Ownership (where accepted) and wasm32, sequential or parallel.
- **`[VERIFY-DATALOG-SEMANTICS-FINITE]`** Constants are integers, strings and symbols. Rules MUST NOT call functions that create new constants, so every program terminates.

## 3. Facts [VERIFY-DATALOG-FACTS]

- **`[VERIFY-DATALOG-FACTS-AST]`** Input facts are extracted only from the canonical AST of [VERIFY-EMBEDDING-AST] and the module graph. No extractor reads source text, and none lives in `src/toolchain/crates/` ([VERIFY-DISCIPLINE]).
- **`[VERIFY-DATALOG-FACTS-SCHEMA]`** Every relation is declared in typeDiagram (`src/toolchain/schemas/facts.td`); extractors, the engine's relation types and the certificate format are generated from it.
- **`[VERIFY-DATALOG-FACTS-FLAVORS]`** Programs that lower to the same canonical tree MUST produce the same facts, positions aside, in every flavor.
- **`[VERIFY-DATALOG-FACTS-TOTAL]`** An extractor MUST account for every node of the tree. A node it does not model produces an `unmodelled` fact naming the node kind and position. An analysis whose answer depends on an `unmodelled` fact reports that, and MUST NOT report a clean result.

## 4. Engine [VERIFY-DATALOG-ENGINE]

- **`[VERIFY-DATALOG-ENGINE-COMPILED]`** Rules are translated at build time into specialised Osprey code per rule, the approach of Soufflé, which synthesises Datalog into C++ and reports performance on a par with hand-written analysers [D1]. There MUST NOT be a rule interpreter on the evaluation path.
- **`[VERIFY-DATALOG-ENGINE-SEMINAIVE]`** Each stratum is evaluated semi-naively: a rule is re-evaluated only against tuples new in the previous round.
- **`[VERIFY-DATALOG-ENGINE-INDEX]`** Indexes are chosen automatically: the minimum number of indexes that serves every search of the program [D2]. A user MUST NOT need to name an index.
- **`[VERIFY-DATALOG-ENGINE-BRIE]`** Dense relations are stored in a Brie, the trie Soufflé specialised for concurrent Datalog over high-density relations [D3]; other relations in an ordered tree. The choice is the engine's.
- **`[VERIFY-DATALOG-ENGINE-PARALLEL]`** Rule evaluation within a round runs on fibers where the target has them. A parallel run MUST produce the result of the sequential run ([VERIFY-DATALOG-SEMANTICS-DETERMINISTIC]).
- **`[VERIFY-DATALOG-ENGINE-SCALE]`** The engine MUST meet the scale gate of section 9. A toy engine does not satisfy this specification.

## 5. Incremental Evaluation [VERIFY-DATALOG-INCREMENTAL]

- **`[VERIFY-DATALOG-INCREMENTAL-MODEL]`** After an edit, the result is updated from the changed facts by differential dataflow, which extends incremental computation to arbitrarily nested iteration [D7]. Insertion and deletion of input facts are both supported, negation included.
- **`[VERIFY-DATALOG-INCREMENTAL-EQUAL]`** After any sequence of edits the incremental result MUST equal the result of evaluating the edited input from scratch.
- **`[VERIFY-DATALOG-INCREMENTAL-LSP]`** The language server answers fact queries from the incremental result. A single-function edit in the scale corpus MUST update within the latency bound recorded in the plan.

## 6. Provenance and Certificates [VERIFY-DATALOG-CERT]

- **`[VERIFY-DATALOG-CERT-ANNOTATIONS]`** The engine stores with each derived tuple the rule that produced it and the height of its smallest proof tree, and lowers the height when a shorter derivation appears: the proof annotations of Zhao, Subotić and Scholz, whose reported average overhead is 1.27× time and 1.45× memory [D4].
- **`[VERIFY-DATALOG-CERT-DERIVATION]`** A reported fact carries a derivation: a rule instance whose positive body tuples have strictly smaller height, down to input facts. Minimal height is what [D4] guarantees.
- **`[VERIFY-DATALOG-CERT-CLOSURE]`** A stratum is certified by two checks: every tuple of it has a derivation, and no rule instance over the result derives a tuple outside it. Together these establish that the stratum is the minimal model that [VERIFY-DATALOG-SEMANTICS-MODEL] names.
- **`[VERIFY-DATALOG-CERT-NEGATION]`** A negated atom in a derivation is justified only by the closure certificate of the stratum that defines its relation. [D4] leaves negated literals in proof trees unspecified; this rule is Osprey's.
- **`[VERIFY-DATALOG-CERT-KERNEL]`** Certificates are checked by a checker written in Osprey and proved sound in the proof kernel against the Lean semantics, as [D6] does in Lean for positive Datalog and [D5] does in Coq for an engine. A result with no accepted certificate MUST NOT be reported as checked ([VERIFY-KERNEL-ONLY]).
- **`[VERIFY-DATALOG-CERT-FORMAT]`** Certificates are tdbin, declared in `facts.td`. A derivation is a directed acyclic graph, so a shared sub-derivation is stored once.

## 7. What Is Proved [VERIFY-DATALOG-PROOF]

All Datalog code is formally verified. Each item is a kernel-checked theorem, replayed on GC, ARC and wasm32, with a rejected mutation twin ([VERIFY-MUTATION]).

- **`[VERIFY-DATALOG-PROOF-SEMANTICS]`** The Lean semantics is well defined: stratification-independent and minimal (the two results of [D8] cited above).
- **`[VERIFY-DATALOG-PROOF-CHECKER]`** The certificate checker is sound: if it accepts, the result is the semantics.
- **`[VERIFY-DATALOG-PROOF-ENGINE]`** Semi-naive evaluation, index selection and lookup, and incremental update are each proved equal to the semantics for every program and input: soundness, completeness and termination, the properties [D5] establishes for its engine.
- **`[VERIFY-DATALOG-PROOF-IR]`** The emitted IR of the checker and the engine is translated by `ir_lean` and tied to the model, under the rules of [MATH-CODE]. Where a universal refinement theorem is not yet proved, the plan says so in the item's own line.
- **`[VERIFY-DATALOG-PROOF-RATCHET]`** Every theorem is written into `proof-coverage-floor.json` and the floor rises ([PROOF-COVERAGE-RATCHET]).

## 8. First Analysis: Untrusted Input to Foreign Code [VERIFY-DATALOG-TAINT]

- **`[VERIFY-DATALOG-TAINT-SOURCES]`** A source is a value received from the network: an HTTP request or response part, or a WebSocket message ([HTTP], [HTTP-SERVER]).
- **`[VERIFY-DATALOG-TAINT-SINKS]`** A sink is an argument of a call to an `extern` function ([FFI-PTR], [FFI-CALLBACKS]).
- **`[VERIFY-DATALOG-TAINT-FLOW]`** Flow follows assignment, calls and returns, record and collection fields, closures, `perform` into every handler arm that can answer it, and `resume`. Call and return are matched, so no flow is reported along a path that returns to a caller that did not make the call: the realizable-path condition of Reps, Horwitz and Sagiv [D12].
- **`[VERIFY-DATALOG-TAINT-MAY]`** The analysis over-approximates. When a call target cannot be resolved, flow is assumed through it and the report says `unresolved`. A missed flow is the defect this layer exists to prevent.
- **`[VERIFY-DATALOG-TAINT-CLAIM]`** The analysis tracks explicit data flow. It MUST NOT be described as noninterference, which also covers flows through control and is what a security type system proves [D10]. Its reports and documentation state that limit.
- **`[VERIFY-DATALOG-TAINT-DIAGNOSTIC]`** A flow is one diagnostic in the format of [VERIFY-DIAGNOSTICS-FORMAT] naming source, sink and the shortest path, taken from the minimal-height derivation.
- **`[VERIFY-DATALOG-TAINT-CONTRACTS]`** Derived facts are available to `@osprey/contracts` as checked premises: an obligation may cite a fact only with its certificate. A sanitiser is a function whose contract proves the property the sink requires; naming a function a sanitiser without a proved contract is not accepted.

## 9. Gates [VERIFY-DATALOG-GATE]

- **`[VERIFY-DATALOG-GATE-ORACLE]`** Soufflé is the differential oracle: the same rules and facts, exported to Soufflé's format, MUST give the same relations on the oracle corpus, which includes generated programs with negation and recursion. Soufflé is a test dependency only and never ships.
- **`[VERIFY-DATALOG-GATE-SCALE]`** Benchmarks on the whole repository's own Osprey code and on a generated corpus record facts, tuples, time and memory; thresholds live in the plan and only tighten.
- **`[VERIFY-DATALOG-GATE-MUTATION]`** Tampered certificates (a wrong rule, a body tuple of equal height, a dropped closure obligation, a missing tuple) and single-edit engine mutants MUST all be rejected.
- **`[VERIFY-DATALOG-GATE-TAINT]`** A fixture per flow construct of [VERIFY-DATALOG-TAINT-FLOW], each with a twin that has no flow, in every flavor that can express it. Zero missed flows; every report on a clean twin is a defect.

## 10. Decisions [VERIFY-DATALOG-DECISIONS]

- **`[VERIFY-DATALOG-DECISIONS-LATTICE]` Relations only; no lattices in this version.** Flix extends Datalog with lattices and monotone functions and gives it a model-theoretic semantics [D9], which would let `@osprey/bounded`'s intervals be Datalog values. It is deferred for two reasons. The provenance and certificate results this specification relies on [D4, D5, D6] are stated for relations. And an ascending chain of `Int64` intervals can be 2^64 steps long, so a termination argument needs widening, which the semantics of section 2 does not have. `bounded` stays a discipline; it may consume facts.
- **`[VERIFY-DATALOG-DECISIONS-IFC]` Taint is a Datalog analysis, not a type discipline.** A security type system proves noninterference [D10], and JFlow makes one practical with labels the programmer writes, label polymorphism and inference [D11]. Both need labels in every module's source; the first job must cover existing code in every flavor with no annotation. An information-flow discipline through the seam of spec 0050 remains possible and would consume these facts.
- **`[VERIFY-DATALOG-DECISIONS-IFDS]` IFDS is adopted as the formulation of the taint rules.** Its two restrictions, a finite set of facts and flow functions that distribute over union, hold for taint, and under them the problem is solved precisely in polynomial time by graph reachability [D12], which Datalog expresses directly.

## 11. References [VERIFY-DATALOG-REFERENCES]

Each claim above was checked against the cited source's own text or abstract on 2026-12-14.

- [D1] H. Jordan, B. Scholz, P. Subotić, "Soufflé: On Synthesis of Program Analyzers," *CAV 2016*, Part II, pp. 422–430, [DOI](https://doi.org/10.1007/978-3-319-41540-6_23).
- [D2] P. Subotić, H. Jordan, L. Chang, A. Fekete, B. Scholz, "Automatic Index Selection for Large-Scale Datalog Computation," *PVLDB* 12(2):141–153, 2018, [DOI](https://doi.org/10.14778/3282495.3282500).
- [D3] H. Jordan, P. Subotić, D. Zhao, B. Scholz, "Brie: A Specialized Trie for Concurrent Datalog," *PMAM@PPoPP 2019*, pp. 31–40, [paper](https://souffle-lang.github.io/pmam19-paper).
- [D4] D. Zhao, P. Subotić, B. Scholz, "Debugging Large-scale Datalog: A Scalable Provenance Evaluation Strategy," *ACM TOPLAS* 42(2), Article 7, 2020, [DOI](https://doi.org/10.1145/3379446).
- [D5] V. Benzaken, É. Contejean, S. Dumbrava, "Certifying Standard and Stratified Datalog Inference Engines in SSReflect," *ITP 2017*, LNCS 10499:171–188, [DOI](https://doi.org/10.1007/978-3-319-66107-0_12). Its treatment of stratified programs is described by its authors as preliminary.
- [D6] J. Tantow, L. Gerlach, S. Mennicke, M. Krötzsch, "Verifying Datalog Reasoning with Lean," *ITP 2025*, LIPIcs 352, 36:1–36:19, [DOI](https://doi.org/10.4230/LIPIcs.ITP.2025.36).
- [D7] F. McSherry, D. G. Murray, R. Isaacs, M. Isard, "Differential Dataflow," *CIDR 2013*, [paper](https://www.microsoft.com/en-us/research/publication/differential-dataflow/).
- [D8] S. Abiteboul, R. Hull, V. Vianu, *Foundations of Databases*, Addison-Wesley, 1995, chapter 15, "Negation in Datalog," [chapter](https://webdam.di.ens.fr/Alice/pdfs/Chapter-15.pdf).
- [D9] M. Madsen, M.-H. Yee, O. Lhoták, "From Datalog to Flix: A Declarative Language for Fixed Points on Lattices," *PLDI 2016*, pp. 194–208, [DOI](https://doi.org/10.1145/2908080.2908096).
- [D10] D. Volpano, G. Smith, C. Irvine, "A Sound Type System for Secure Flow Analysis," *Journal of Computer Security* 4(2–3):167–187, 1996, [article](https://content.iospress.com/articles/journal-of-computer-security/jcs4-2-3-04).
- [D11] A. C. Myers, "JFlow: Practical Mostly-Static Information Flow Control," *POPL 1999*, [DOI](https://doi.org/10.1145/292540.292561).
- [D12] T. Reps, S. Horwitz, M. Sagiv, "Precise Interprocedural Dataflow Analysis via Graph Reachability," *POPL 1995*, pp. 49–61, [DOI](https://doi.org/10.1145/199448.199462).
