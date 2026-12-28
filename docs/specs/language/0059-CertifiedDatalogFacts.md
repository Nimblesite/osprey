🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Certified Datalog Fact Layer [VERIFY-DATALOG]

**Status:** Normative specification. Nothing here is built. Delivery, dependencies and gates are Phase D of [the contracts and verified code plan](../../plans/proofs/contracts-and-verified-code.md#phase-d-certified-datalog-fact-layer). It extends [0058-ContractsAndVerifiedCode.md](0058-ContractsAndVerifiedCode.md) and obeys every invariant of its section 2.

## 1. Goal [VERIFY-DATALOG-GOAL]

A whole-program fact layer for Osprey. Facts are extracted from the canonical AST, rules are Datalog written as plain Osprey values, and **every answer is checked**: a reported fact carries a minimal-height derivation, and a "no such fact" answer carries a closure certificate, both accepted by a checker that is itself proved in Osprey's proof kernel. The engine is compiled and incremental, and it is verified too, down to its emitted IR.

None of the systems cited here combines these. Soufflé compiles rules to specialised code and computes proof trees for debugging, and verifies neither [D1, D4]. Benzaken et al. and Bégay et al. certify engines and optimisations in Coq, without concurrent data structures, incremental maintenance or proofs about emitted code [D5, D15]. Tantow et al. check a reasoner's proofs with a verified Lean checker, for positive Datalog [D6]. Differential Dataflow and DBSP maintain recursive views incrementally, without certificates [D7, D13]. Flix adds lattices, without certificates [D9]. This specification requires all of it at once.

Two layers, each sufficient alone ([VERIFY-KERNEL-ONLY]): the engine's result is never trusted, because every result passes the proved checker (section 8); and the engine is proved equal to the semantics anyway (section 9), so a rejected certificate is a defect to fix, never a normal outcome.

## 2. Language [VERIFY-DATALOG-LANGUAGE]

- **`[VERIFY-DATALOG-LANGUAGE-RULES]`** A program is a plain Osprey value built with `@osprey/datalog`. There MUST NOT be new syntax, a new AST node or a flavor construct for rules ([VERIFY-DISCIPLINE]). Every flavor writes rules by calling the same functions:

```ospml
edge = Datalog::relation ("edge", [Datalog::column ("from", Datalog::Symbol), Datalog::column ("to", Datalog::Symbol)])
path = Datalog::relation ("path", [Datalog::column ("from", Datalog::Symbol), Datalog::column ("to", Datalog::Symbol)])
node = Datalog::relation ("node", [Datalog::column ("name", Datalog::Symbol)])
lone = Datalog::relation ("lone", [Datalog::column ("name", Datalog::Symbol)])

reach = Datalog::program ([edge, node], [path, lone], [
    Datalog::rule ("path-base", Datalog::at (path, ["x", "y"]), [Datalog::has (edge, ["x", "y"])]),
    Datalog::rule ("path-step", Datalog::at (path, ["x", "z"]), [Datalog::has (path, ["x", "y"]), Datalog::has (edge, ["y", "z"])]),
    Datalog::rule ("lone", Datalog::at (lone, ["x"]), [Datalog::has (node, ["x"]), Datalog::lacks (path, ["x", "x"])])])
```

- **`[VERIFY-DATALOG-LANGUAGE-MODEL]`** `Datalog::program` builds the value below, the only form the checker, the engine, the oracle export and the Lean model read. It is declared in `src/toolchain/schemas/facts.td` and nowhere else.

```typeDiagram
union ColumnType { Integer Text Symbol Lattice { name: String } }
type Column { name: String ty: ColumnType }
type Relation { name: String columns: List<Column> }
union Term { Variable { name: String } Integer { value: Int } Text { value: String } Symbol { name: String } Element { lattice: String value: String } Apply { name: String arguments: List<Term> } }
type Atom { relation: String terms: List<Term> }
union Comparison { Equal NotEqual Less LessOrEqual }
union AggregateOp { Count Sum Min Max }
union Literal { Has { atom: Atom } Lacks { atom: Atom } Compare { op: Comparison left: Term right: Term } Aggregate { op: AggregateOp result: String value: Option<String> atom: Atom } }
type Rule { id: String head: Atom body: List<Literal> }
union Grade { Exact { height: Int } Upper }
type Lattice { name: String grade: Grade }
type Function { name: String lattice: String arity: Int }
type Program { inputs: List<Relation> outputs: List<Relation> lattices: List<Lattice> functions: List<Function> rules: List<Rule> }
```

- **`[VERIFY-DATALOG-LANGUAGE-TYPED]`** `Datalog::at`, `Datalog::has` and `Datalog::lacks` take variable names; `Datalog::atom`, `Datalog::holds` and `Datalog::misses` take terms built with `Datalog::variable`, `Datalog::int`, `Datalog::text` and `Datalog::sym`, for atoms that hold constants; `Datalog::compare` builds a comparison, and `Datalog::count`, `Datalog::sum`, `Datalog::min` and `Datalog::max` an aggregate. A relation may have no columns. Every atom MUST name a declared relation with its exact arity, every constant MUST have its column's type, a variable MUST have one type in a rule, a rule id MUST be unique, and a head MUST name an output relation. `Less` and `LessOrEqual` compare integers by value and text and symbols by UTF-8 bytes.
- **`[VERIFY-DATALOG-LANGUAGE-SAFE]`** Every variable of a head, a `Lacks` atom or a comparison MUST occur in a `Has` atom of the same body or be the result of an aggregate in it (range restriction).
- **`[VERIFY-DATALOG-LANGUAGE-STRATIFIED]`** A program MUST be stratifiable: its precedence graph has no cycle through a negative edge (Proposition 15.2.7 [D8]), where an aggregate's atom is a negative edge as a `Lacks` atom is. Well-founded and stable-model semantics are out of scope.
- **`[VERIFY-DATALOG-LANGUAGE-AGGREGATES]`** An `Aggregate` literal binds `result` to a count, sum, minimum or maximum over the tuples of its atom that agree with the variables the body's `Has` atoms bind. `Count` takes no `value`; the others take `value`, a variable of the atom: an integer for `Sum`; an integer, text or symbol for `Min` and `Max`, in the order of [VERIFY-DATALOG-SEMANTICS-SET]; never a lattice column. Over no tuples, `Count` and `Sum` give 0 and `Min` and `Max` make the literal false. The atom's relation MUST lie in a lower stratum and MUST NOT be `upper`. A sum outside `Int64` is the typed error `datalog/overflow`, never a wrapped value.
- **`[VERIFY-DATALOG-LANGUAGE-FINITE]`** Rules MUST NOT compute new constants: no arithmetic and no function calls in a rule, apart from an aggregate and a declared function applied to a lattice column (section 4). An aggregate reads a finished lower stratum, so it adds finitely many integers; every other value in a result occurs in the input or in the program. Every program without lattices therefore terminates; section 4 bounds the rest.
- **`[VERIFY-DATALOG-LANGUAGE-REFUSALS]`** `Datalog::program` returns `Result<Program, List<Refusal>>` and never panics ([FAILURE-EXPLICIT]). All refusals are returned together, each with a code and a message in the form of [VERIFY-DIAGNOSTICS-FORMAT]:

| Code | Message |
|---|---|
| `datalog/unknown-relation` | The rule 'R' uses relation 'p', which the program does not declare. Add 'p' to the inputs or outputs. |
| `datalog/arity` | The rule 'R' gives 'p' N terms, but 'p' has M columns. Give it M terms. |
| `datalog/type` | The rule 'R' uses 'x' as integer and as text. Use one type for 'x'. |
| `datalog/unsafe` | The rule 'R' uses variable 'x' only in its head, a 'lacks' or a comparison. Bind 'x' in a 'has' atom of the rule. |
| `datalog/unstratified` | The relation 'p' depends on its own absence through 'q'. Break the cycle so no relation is defined by lacking itself. |
| `datalog/duplicate-rule` | Two rules are named 'R'. Give each rule its own name. |
| `datalog/input-head` | The rule 'R' derives 'p', which is an input. Derive an output relation instead. |
| `datalog/recursive-aggregate` | The rule 'R' counts over 'p', which depends on the rule's own head 'q'. Aggregate over a relation defined before 'q', or make 'q' a lattice relation. |
| `datalog/unproved-lattice` | The lattice 'L' has no proof that its join is associative. Prove the lattice laws for 'L'. |
| `datalog/lattice-position` | The rule 'R' puts a lattice value under 'lacks'. Read lattice values only in 'has' atoms. |
| `datalog/upper-bound` | The rule 'R' reads 'p', which holds upper bounds, to derive the exact relation 'q'. Declare 'q' with a widened lattice too. |

## 3. Semantics [VERIFY-DATALOG-SEMANTICS]

- **`[VERIFY-DATALOG-SEMANTICS-MODEL]`** The meaning of a program on an input is its stratified semantics. It does not depend on the stratification chosen (Theorem 15.2.10 [D8]) and is a minimal model of the program extending the input (Proposition 15.2.11 [D8]). It is defined once, in Lean, over the `Program` type above; every proof and oracle of this specification is stated against that definition.
- **`[VERIFY-DATALOG-SEMANTICS-SET]`** A relation is a set of tuples. Its printed, serialized and certified order is ascending: tuples compare column by column, integers by value, text and symbols by UTF-8 bytes.
- **`[VERIFY-DATALOG-SEMANTICS-DETERMINISTIC]`** The same program and input MUST produce byte-identical results and certificates on GC, ARC, Ownership (where accepted) and wasm32, sequential or parallel, batch or incremental.
- **`[VERIFY-DATALOG-SEMANTICS-LIMIT]`** A caller sets a tuple limit. A run that would exceed it returns the typed error `datalog/limit` naming the relation, and MUST NOT return a partial result.

## 4. Lattice Relations [VERIFY-DATALOG-LATTICE]

A relation may end in one lattice column, so that a key maps to one element and derivations of the same key are joined: Datalog over lattices with monotone functions, as in Flix, whose semantics requires lattices of finite height [D9].

- **`[VERIFY-DATALOG-LATTICE-LAWS]`** A lattice is an Osprey type with `bottom`, `join` and `leq`, given to `Datalog::program` with its proof receipts under the name the `Program` uses; an `Element` term carries a lattice value in the lattice's canonical text. It MUST be accepted only with kernel-checked proofs that `join` is associative, commutative and idempotent, that `bottom` is its unit, and that `leq a b` holds exactly when `join a b = b`.
- **`[VERIFY-DATALOG-LATTICE-MONOTONE]`** A rule may apply a declared function to lattice values. Each such function MUST carry a kernel-checked proof that it is monotone. A lattice value MUST NOT appear in a `Lacks` atom or under `NotEqual`.
- **`[VERIFY-DATALOG-LATTICE-HEIGHT]`** A lattice declares its height as a number with a kernel-checked proof that no strictly ascending chain is longer. Its relations then have the least-fixed-point semantics of [D9] and the grade `exact`.
- **`[VERIFY-DATALOG-LATTICE-WIDENING]`** A lattice with no such bound (`@osprey/bounded`'s `Int64` intervals, whose chains reach 2^64 steps) MUST declare a widening function with kernel-checked proofs that it is an upper bound of both arguments and that every widened chain is finite. Its relations have the grade `upper`: a fixed point above the least one. An `upper` relation MUST NOT be read by a `Lacks` atom, a comparison or any rule whose head is `exact`, and every report from it says `upper bound`.
- **`[VERIFY-DATALOG-LATTICE-CERT]`** An `exact` lattice relation is certified by an ascending trace: each step gives a key, a value and a rule instance whose premises are earlier steps, and the value is at most the rule's function applied to those premises; a key's result is the join of its steps; and one application of every rule to the result yields nothing above it. An `upper` relation is certified by that last check alone.

## 5. Facts [VERIFY-DATALOG-FACTS]

- **`[VERIFY-DATALOG-FACTS-AST]`** Input facts are extracted only from the canonical AST of [VERIFY-EMBEDDING-AST] and the resolved module graph; `discharged` alone is written from kernel receipts. No extractor reads source text, and none lives in `src/toolchain/crates/` ([VERIFY-DISCIPLINE]).
- **`[VERIFY-DATALOG-FACTS-IDENTITY]`** A node is named `<module path>#<n>`, where `n` is its index in a pre-order walk of the module's canonical tree. A function is named by its qualified name. Names are symbols.
- **`[VERIFY-DATALOG-FACTS-RELATIONS]`** The extractors produce exactly these input relations. A change to this table is a change to this specification. An analysis may add input relations from tables of its own package, as section 10 does with `network`; those are data, not extraction.

| Relation | Meaning |
|---|---|
| `function(f, module)` | `f` is a function, a lambda, a handler arm or the top-level code of `module` |
| `called(f, name)` | the function `f` is declared with the unqualified name `name` |
| `param(f, i, v)` | `v` is parameter `i` of `f` |
| `returns(f, v)` | `f` may return the value `v`; for an arm, `v` is each `resume` argument |
| `inside(v, f)` | the node `v` belongs to the body of `f` and of no function nested in `f` |
| `local(u, v)` | within one function, the value `u` may become the value `v` without a call: a `let`, an assignment, a block's value, a `match` scrutinee to the names its patterns bind and an arm to the match's value, an operator or interpolation operand, the arguments of a constructor, a field or element stored into or read from a record, list or map, a masked or handled body to its expression |
| `crosses(u, v)` | the value `u` may become the value `v` of another function without a call: a name of an enclosing function or of a module read in a function, an assignment to such a name, an arm's value to its `handle` expression |
| `call(s)` | `s` is one of: a call (a constructor application is not one), a method call, a pipe, a `perform`, an `unmodelled` node |
| `callee(s, v)` | the call `s` applies the value `v` |
| `method(s, name)` | `s` is a method call of `name`; its receiver is argument 0 |
| `builtin(s, name)` | the call `s` applies the builtin function `name`, by name or as a method |
| `named(v, f)` | the value `v` is a name that resolves to the function `f`, or the lambda `f` itself |
| `performs(s, effect, operation)` | `s` is `perform effect.operation` |
| `arm(f, effect, operation)` | the function `f` is a handler arm for `effect.operation` |
| `arg(s, i, v)` | `v` is the argument of the call `s` for parameter `i`: its position, or for a named argument the position of that parameter in the function the call names |
| `result(s, v)` | `v` is the value of the call `s` |
| `foreign(f)` | `f` is an `extern` declaration |
| `yields(f)` | the `extern` `f` declares a return type that can hold a function |
| `discharged(s, i)` | a kernel receipt of `@osprey/contracts` proves, at the call `s`, what the foreign parameter `i` requires ([VERIFY-DATALOG-TAINT-CONTRACTS]) |
| `position(v, file, line, column)` | where `v` was written |
| `unmodelled(v, kind)` | the extractor does not follow values through the node `v` of this kind |

- **`[VERIFY-DATALOG-FACTS-COVERAGE]`** Every `Expr` and `Stmt` variant of `ast.td` is modelled except `Spawn`, `Yield`, `Await`, `Send`, `Recv` and `Select`. Each of those is `unmodelled` and is given the facts of a call with no target: `call`, one `arg` for each operand and arm value, and `result`, from which the names its arms bind are `local`.
- **`[VERIFY-DATALOG-FACTS-FLAVORS]`** Programs that lower to the same canonical tree MUST produce the same facts in every flavor, `position` aside.
- **`[VERIFY-DATALOG-FACTS-TOTAL]`** The extractor is a total function of the AST schema: adding a variant to `src/toolchain/schemas/ast.td` without classifying it as modelled or `unmodelled` fails the build. An analysis MUST treat an `unmodelled` node as a call it cannot resolve (section 10).

## 6. Engine [VERIFY-DATALOG-ENGINE]

- **`[VERIFY-DATALOG-ENGINE-COMPILED]`** Rules are translated at build time into specialised Osprey code per rule, the architecture of Soufflé, which synthesises Datalog into C++ [D1]. There MUST NOT be a rule interpreter on the production path. The naive evaluator of the tests is the only interpreter.
- **`[VERIFY-DATALOG-ENGINE-SEMINAIVE]`** Each stratum is evaluated semi-naively: in each round a rule joins at least one atom against only the tuples new in the previous round.
- **`[VERIFY-DATALOG-ENGINE-INDEX]`** Indexes are selected automatically: the minimum number of indexes that serves every search of the program [D2], found by a minimum chain cover of the searches (the construction from Dilworth's theorem that the authors give in the companion report [D2]). A user MUST NOT be asked to declare an index.
- **`[VERIFY-DATALOG-ENGINE-STORAGE]`** Dense relations are stored in a Brie [D3] and the others in a B-tree specialised for Datalog [D14]. The engine chooses, and the choice MUST NOT change any result.
- **`[VERIFY-DATALOG-ENGINE-PARALLEL]`** Rules within a round run on fibers where the target has them, and MUST produce the result of the sequential run.
- **`[VERIFY-DATALOG-ENGINE-SCALE]`** The engine MUST meet the scale gate of section 12. An interpreted or toy engine does not satisfy this specification.

## 7. Incremental Evaluation [VERIFY-DATALOG-INCREMENTAL]

- **`[VERIFY-DATALOG-INCREMENTAL-MODEL]`** An edit is a set of inserted and deleted input tuples. Results are maintained as differences through nested iteration, the model of Differential Dataflow [D7], and proved with the algebra of DBSP: integration and differentiation of streams are inverses, `I(D(s)) = D(I(s)) = s`, and the incremental form of a query `Q` is `D ∘ Q ∘ I` [D13]. DBSP's authors mechanised that theory in Lean 3 against mathlib [D18]. Osprey's proofs are Lean 4, so the statements this layer needs (streams, the inverse pair, the incremental form, Z-sets, recursion) are ported to Lean 4 under that project's BSD-2 licence, with its notice kept and a link back, and then replayed in Osprey's kernel; they are not invented again. A stratum with a lattice relation is not maintained by differences: when one of its inputs changes it is evaluated again from the strata below it.
- **`[VERIFY-DATALOG-INCREMENTAL-EQUAL]`** After any sequence of edits, results and certificates MUST equal those of evaluating the edited input from scratch.
- **`[VERIFY-DATALOG-INCREMENTAL-LSP]`** The language server answers fact and flow queries from the incremental state ([LSP-ANALYSIS-SCOPE]). After an edit confined to one function it re-derives only tuples that depend on changed facts; the bound on that work is a gate (section 12).

## 8. Certificates [VERIFY-DATALOG-CERT]

- **`[VERIFY-DATALOG-CERT-ANNOTATIONS]`** The engine stores with each derived tuple the rule that produced it and the height of its smallest proof tree, and replaces both when a shorter derivation appears. This is the provenance strategy of Zhao, Subotić and Scholz, who report average overheads of 1.31× in time and 1.76× in memory [D4].
- **`[VERIFY-DATALOG-CERT-MODEL]`** A certificate is this value, declared in `facts.td` and encoded in tdbin:

```typeDiagram
type Fact { relation: String values: List<Term> }
type Binding { name: String value: Term }
type Step { fact: Fact rule: String bindings: List<Binding> height: Int premises: List<Int> absent: List<Fact> }
type Stratum { relations: List<String> tuples: List<Fact> steps: List<Step> }
type Certificate { program: String input: String strata: List<Stratum> }
```

  `program` and `input` are digests of the `Program` and of the sorted input. `bindings` give a value to every variable of the rule, so the checker substitutes and compares and never searches for a match. `premises` are indexes of steps anywhere earlier in the certificate, in one numbering across strata, so a shared sub-derivation is stored once. `height` is counted across strata too: an input tuple has height 0 and a step one more than the greatest height among its `Has` atoms. `tuples` are sorted and unique.
- **`[VERIFY-DATALOG-CERT-CHECK]`** The checker accepts a certificate exactly when all of the following hold. It returns the first failure as a typed error naming the stratum, step and reason.
  1. The digests match the program and input it was given, and the strata are a stratification of the program.
  2. **Derivation.** Every tuple of a stratum is the fact of one of its steps. Each step names a rule, and under its `bindings` the head is the step's fact, each `Has` atom is an input tuple or the fact of a premise of strictly smaller height, each `Lacks` atom is listed in `absent`, each comparison holds, and each aggregate's result is the value the checker computes itself from the tuples of the lower stratum the aggregate reads.
  3. **Absence.** Every `absent` fact belongs to a relation of a lower stratum or of the input and is not among its tuples.
  4. **Closure.** Applying every rule of the stratum once to the stratum's tuples, the lower strata and the input yields no tuple outside the stratum.
- **`[VERIFY-DATALOG-CERT-MEANING]`** Derivation shows every tuple is in the stratum's least fixed point over the strata below it; closure shows that fixed point lies within the tuples; with absence checked against strata certified the same way, the tuples are the semantics of [VERIFY-DATALOG-SEMANTICS-MODEL]. Negated atoms in proof trees are unspecified in [D4] and outside [D6]; rule 3 is Osprey's.
- **`[VERIFY-DATALOG-CERT-KERNEL]`** The checker is written in Osprey and proved sound in the proof kernel against the Lean semantics. A result with no accepted certificate MUST NOT be shown as checked, cached as checked or cited by a contract.
- **`[VERIFY-DATALOG-CERT-CACHE]`** An accepted certificate is cached under its two digests and the checker's own digest ([VERIFY-STABILITY-CACHE]); a hit compares all three.

## 9. What Is Proved [VERIFY-DATALOG-PROOF]

All Datalog code is formally verified: the semantics, the checker and the engine. Each theorem below is checked by Lean's kernel and replayed in Osprey's kernel on GC, ARC and wasm32, and each has a mutation twin that MUST be rejected ([VERIFY-MUTATION]). `strat P I` is the semantics of section 3.

| ID | Theorem |
|---|---|
| `[VERIFY-DATALOG-PROOF-SEMANTICS]` | For a safe stratifiable `P`: `strat P I` is the same for every stratification; it is a model of `P` whose input relations equal `I`; and every model `J` of `P` with `I ⊆ J ⊆ strat P I` equals it (Proposition 15.2.11 [D8]). [D8] states these for negation; they are proved here for aggregate literals too. |
| `[VERIFY-DATALOG-PROOF-ADMIT]` | `Datalog::program` accepts exactly the safe, typed, stratifiable programs, and the stratification it returns is one. |
| `[VERIFY-DATALOG-PROOF-CHECKER]` | If `check P I C` accepts, the tuples of `C` are `strat P I`. |
| `[VERIFY-DATALOG-PROOF-COMPLETE]` | The certificate the engine emits for its own result is accepted. |
| `[VERIFY-DATALOG-PROOF-SEMINAIVE]` | Semi-naive evaluation terminates and returns `strat P I`. |
| `[VERIFY-DATALOG-PROOF-INDEX]` | A search through a selected index returns the tuples a scan of the relation returns, and the selected set covers every search of the program. |
| `[VERIFY-DATALOG-PROOF-STORAGE]` | Brie and B-tree insertion and lookup implement a finite set: after any sequence of insertions, membership and ordered iteration agree with the set inserted. |
| `[VERIFY-DATALOG-PROOF-PARALLEL]` | The union of the per-rule results of a round does not depend on their order. |
| `[VERIFY-DATALOG-PROOF-INCREMENTAL]` | After any sequence of edits the incremental state equals `strat P I'` for the edited input `I'`. |
| `[VERIFY-DATALOG-PROOF-HEIGHT]` | The height stored with a tuple is the height of its smallest proof tree. |
| `[VERIFY-DATALOG-PROOF-LATTICE]` | For lattice relations: an accepted `exact` certificate is the least fixed point; an accepted `upper` certificate is above it. |
| `[VERIFY-DATALOG-PROOF-FLOW]` | The rules of section 10 derive `hot(v)` for every value `v` that a realizable path of the fact model reaches from a source: a path of `local`, `crosses`, `feeds`, builtin and `returns` edges in which each return goes back to the call that entered the function [D12], with the edges of [VERIFY-DATALOG-TAINT-MAY] for code the program cannot see. |

- **`[VERIFY-DATALOG-PROOF-IR]`** The emitted `--memory=arc` IR of the checker and of the engine (the semi-naive loop, index search, Brie and B-tree primitives, the difference operators) is translated by `ir_lean` and tied to the Lean model under [MATH-CODE], with source mutations rejected. A function whose refinement theorem for every input is still open is listed by name in the plan and in `trusted.json`; it is not counted as proved.
- **`[VERIFY-DATALOG-PROOF-RATCHET]`** Every theorem and every proved emitted function is written into `formal_verification` in `coverage-thresholds.json`, and the emitted IR score rises ([PROOF-COVERAGE-RATCHET]).
- **`[VERIFY-DATALOG-PROOF-LIMIT]`** These theorems are about the fact model. That the extractor's facts describe what the compiled program does is tested (section 12), not proved, until [IR-LEAN] covers the lowering; the layer's reports and `trusted.json` say so ([VERIFY-TCB-LIMITS]).

## 10. First Analysis: Network Input Reaching Foreign Code [VERIFY-DATALOG-TAINT]

- **`[VERIFY-DATALOG-TAINT-SOURCES]`** `source(v)` holds for a value received from the network: the result of a call to a builtin, or a parameter of a callback passed to one, as listed in the package's `network` table. The table starts with `httpGet`, `httpPost`, `httpPut`, `httpDelete`, `httpGetResponse`, `httpPostResponse`, `httpResponseBody`, `httpResponseBodyBytes`, `httpResponseHeader`, `httpListen`, `websocketConnect` and `websocketServerListen` ([HTTP], [HTTP-SERVER]).
- **`[VERIFY-DATALOG-TAINT-TABLE]`** Every builtin whose name begins `http`, `websocket` or `ws` MUST be classified in that table as a source (with the result or callback parameter that carries network data) or as not a source. An unclassified one fails the build. The table is data of the package, never of a compiler crate.
- **`[VERIFY-DATALOG-TAINT-SINKS]`** A sink is an argument of a call whose target is `foreign`, or a value returned by a function that foreign code may call ([FFI-PTR], [FFI-CALLBACKS]).
- **`[VERIFY-DATALOG-TAINT-RULES]`** The analysis is this program over the relations of section 5. `network(name)`, `networkResult(name)` and `networkCallback(name, argument, parameter)` are the `network` table: every builtin it classifies, and the two ways one delivers input. `target` resolves calls; `feeds` and `back` carry arguments in and results out; `opaque` marks a value that may be a function the program cannot see; `through` is a function's summary from a parameter; `own` is network input that starts in a function or below it; `entry` is network input passed down. A callee's summary returns it only to the call that passed it in: the realizable-path condition of Reps, Horwitz and Sagiv [D12].

```text
# Stratum 1: which functions a value may be, and what each call may run.
holds(v, f)     :- named(v, f).
holds(v, f)     :- holds(u, f), local(u, v).
holds(v, f)     :- holds(u, f), crosses(u, v).
holds(p, f)     :- holds(a, f), feeds(s, a, p).
holds(r, f)     :- holds(v, f), returns(g, v), back(s, g), result(s, r).
holds(r, f)     :- holds(a, f), arg(s, i, a), builtin(s, n), result(s, r).
target(s, g)    :- callee(s, v), holds(v, g).
target(s, g)    :- performs(s, e, o), arm(g, e, o).
target(s, g)    :- method(s, m), called(g, m).
target(s, g)    :- method(s, m), arm(g, e, m).
target(s, g)    :- method(s, m), arg(s, i, v), holds(v, g).
feeds(s, a, p)  :- arg(s, i, a), target(s, g), param(g, i, p).
feeds(s, a, p)  :- method(s, m), arg(s, i, a), target(s, g), param(g, j, p).
feeds(s, a, p)  :- builtin(s, n), arg(s, i, a), arg(s, j, c), holds(c, g), param(g, k, p).
back(s, g)      :- target(s, g).
back(s, g)      :- builtin(s, n), arg(s, j, c), holds(c, g).
resolved(s)     :- target(s, g).
resolved(s)     :- builtin(s, n).

# Stratum 2: calls that leave the program, and what code the program cannot see is given.
unresolved(s)   :- call(s), not resolved(s).
unresolved(s)   :- callee(s, v), opaque(v).
unresolved(s)   :- method(s, m), arg(s, i, v), opaque(v).
unresolved(s)   :- builtin(s, n), arg(s, j, c), opaque(c).
outward(s)      :- unresolved(s).
outward(s)      :- target(s, g), foreign(g).
kept(a)         :- outward(s), arg(s, i, a).
kept(v)         :- handed(f), returns(f, v).
handed(f)       :- kept(a), holds(a, f).
opaque(r)       :- unresolved(s), result(s, r).
opaque(r)       :- target(s, g), foreign(g), yields(g), result(s, r).
opaque(p)       :- handed(f), param(f, j, p).
opaque(v)       :- opaque(u), local(u, v).
opaque(v)       :- opaque(u), crosses(u, v).
opaque(p)       :- opaque(a), feeds(s, a, p).
opaque(r)       :- opaque(v), returns(g, v), back(s, g), result(s, r).
opaque(r)       :- opaque(a), arg(s, i, a), builtin(s, n), result(s, r).

# Stratum 3: network input, and what each function can reach.
source(r)       :- builtin(s, n), networkResult(n), result(s, r).
source(p)       :- builtin(s, n), networkCallback(n, j, k), arg(s, j, c), holds(c, g), param(g, k, p).
through(q, q)   :- param(g, i, q).
through(q, v)   :- through(q, u), local(u, v).
through(q, r)   :- through(q, a), feeds(s, a, p), through(p, v), returns(g, v), back(s, g), result(s, r).
through(q, r)   :- through(q, a), arg(s, i, a), builtin(s, n), result(s, r).
own(v)          :- source(v).
own(v)          :- own(u), local(u, v).
own(v)          :- hot(u), crosses(u, v).
own(r)          :- own(v), returns(g, v), back(s, g), result(s, r).
own(r)          :- own(a), feeds(s, a, p), through(p, v), returns(g, v), back(s, g), result(s, r).
own(r)          :- own(a), arg(s, i, a), builtin(s, n), result(s, r).
own(r)          :- leak(), outward(s), result(s, r).
own(p)          :- leak(), handed(f), param(f, j, p).
entry(p)        :- own(a), feeds(s, a, p).
entry(p)        :- entry(q), through(q, a), feeds(s, a, p).
hot(v)          :- own(v).
hot(v)          :- entry(q), through(q, v).
leak()          :- kept(a), hot(a).
reaches(s, i)   :- arg(s, i, a), hot(a), target(s, g), foreign(g).
escapes(s, i)   :- arg(s, i, a), hot(a), unresolved(s).
yielded(f, v)   :- handed(f), returns(f, v), hot(v).
may(f, "network") :- inside(s, f), builtin(s, n), network(n).
may(f, "foreign") :- inside(s, f), target(s, g), foreign(g).
may(f, "unknown") :- inside(s, f), unresolved(s).
may(f, k)       :- inside(s, f), back(s, g), may(g, k).
may(f, k)       :- inside(s, f), outward(s), handed(g), may(g, k).

# Strata 4 and 5: what is reported.
exposed(s, i)   :- reaches(s, i), not discharged(s, i).
dirty(f)        :- exposed(s, i), inside(s, f).
dirty(f)        :- escapes(s, i), inside(s, f).
dirty(f)        :- yielded(f, v).
dirty(f)        :- dirty(g), back(s, g), inside(s, f).
dirty(f)        :- dirty(g), handed(g), outward(s), inside(s, f).
clean(f)        :- function(f, m), not dirty(f).
```

- **`[VERIFY-DATALOG-TAINT-MAY]`** The analysis over-approximates. A `perform` targets every arm for its operation in the program, and a method call every function and arm of that name. A record, list or map is one value: storing network input in it makes the whole network input. A builtin passes every argument to its result and to every parameter of a function it is given. A value captured by a lambda or an arm, or held in a module binding, is network input in every call once it is in one. Code the program cannot see (a foreign function, a call with no known target, an `unmodelled` expression) may keep what it is given: once network input is passed to any of it, the result of every such call and every parameter of every function handed to one is network input.
- **`[VERIFY-DATALOG-TAINT-CLEAN]`** `clean(f)` is the only clean result: no `exposed`, `escapes` or `yielded` fact lies in `f` or in a function `f` may run. It is an absence, so it is reported only with its certificate. A function that is not clean is so because of a diagnostic below, in it or in a function it may run; there is no third answer.
- **`[VERIFY-DATALOG-TAINT-AUTHORITY]`** `may(f, k)` is the capability relation: the function `f` can reach the network, foreign code, or a call with no known target, itself or through what it may run. `osprey facts <project> may` prints it, and the absence of `may(f, "foreign")` is a certified statement that `f` cannot run foreign code in the fact model.
- **`[VERIFY-DATALOG-TAINT-CLAIM]`** The analysis tracks explicit data flow. It MUST NOT be described as noninterference, which also covers flows through control and is what a security type system proves [D10]. Reports and documentation state that limit.
- **`[VERIFY-DATALOG-TAINT-DIAGNOSTIC]`** One diagnostic per `exposed`, `escapes` and `yielded` fact, at the sink's position (`flow/unmodelled` when the call is an `unmodelled` node), with the path read from the minimal-height derivation ([VERIFY-DIAGNOSTICS-FORMAT]):

| Code | Message |
|---|---|
| `flow/network-to-foreign` | Network input from 'httpResponseBody' (api.ospml:12) reaches argument 2 of the foreign function 'sqlite_exec' through 'query', 'run'. Prove the contract of that parameter at this call. |
| `flow/returned-to-foreign` | Network input from 'httpListen' (server.ospml:8) is returned by 'onRow', which foreign code calls. Return a value that does not carry it. |
| `flow/unresolved` | Network input from 'httpListen' (server.ospml:8) is passed to a call whose target is not known. Call a named function, or handle the effect in this project. |
| `flow/unmodelled` | Network input from 'httpListen' (server.ospml:8) reaches the 'Send' expression at worker.ospml:30, which the flow check does not follow. Keep network input out of fibers and channels. |

- **`[VERIFY-DATALOG-TAINT-CONTRACTS]`** An obligation of `@osprey/contracts` may cite a derived fact only with its accepted certificate. A flow stops being reported only when the kernel has proved, at that call, what the foreign parameter requires: `discharged(s, i)` is written from that receipt and from nothing else, and until Phase 4 writes receipts it is empty and every flow is reported. A discharged flow still counts as given to foreign code. A list of trusted function names is not accepted.

## 11. Running It [VERIFY-DATALOG-SEAM]

- **`[VERIFY-DATALOG-SEAM-PROGRAM]`** An analysis is an Osprey program of a package, named by a project's `[analysis]` table (`name`, `program`), as a discipline's checker is named by `[discipline]` ([TYPES-DISCIPLINE-SELECT]). The compiler links no analysis and knows no relation name.
- **`[VERIFY-DATALOG-SEAM-REQUEST]`** The compiler gives the program one request: every module's path, flavor and canonical AST, and the module graph, in the types of Protocol v3 ([TYPES-DISCIPLINE-PROTOCOL]). The program answers with diagnostics and the path of its certificate. The compiler prints the diagnostics; an analysis error is a compile error ([COMPILER-RED-FAILS]).
- **`[VERIFY-DATALOG-SEAM-COMMANDS]`** `osprey verify flows <project>` runs the analysis of section 10 and checks its certificate. `osprey facts <project> <relation>` prints one certified relation in the order of [VERIFY-DATALOG-SEMANTICS-SET]. `osprey facts <project> --why <fact>` prints the minimal-height derivation of a fact, and for a fact that is absent the rules that could derive it and the premise each lacks.
- **`[VERIFY-DATALOG-SEAM-NO-HARM]`** A project with no `[analysis]` table compiles byte for byte as before ([TYPES-DISCIPLINE-NO-HARM]).

## 12. Gates [VERIFY-DATALOG-GATE]

- **`[VERIFY-DATALOG-GATE-ORACLE]`** Soufflé is the differential oracle, a test dependency of the existing Linux proof job that never ships. At least 1,000 programs generated by `@osprey/prop` (mutual recursion, several strata, negation, aggregates, every column type, integers and sums kept within 32 bits so both engines' integers agree) with generated inputs, exported to Soufflé's format, MUST give the same relations, with zero differences. The same programs MUST agree with the Lean model through the naive evaluator.
- **`[VERIFY-DATALOG-GATE-INCREMENTAL]`** For generated programs and random sequences of insertions and deletions, the incremental state MUST equal batch evaluation after every edit, with zero differences.
- **`[VERIFY-DATALOG-GATE-MUTATION]`** Every tampered certificate MUST be rejected: a wrong rule id, a premise of equal height, a premise that is not the atom, a tuple with no step, a tuple removed from a stratum, an `absent` fact that is present, a stratum out of order, a stale digest. So MUST every single-edit mutant of the engine and the checker.
- **`[VERIFY-DATALOG-GATE-FLOW]`** One fixture per kind of `local` and `crosses` edge, per `unmodelled` kind and per rule of section 10, each with a twin that has no flow, in every flavor that can write it: zero missed flows, zero reports on a twin, on GC, ARC, Ownership (where accepted) and wasm32 with zero live objects at exit.
- **`[VERIFY-DATALOG-GATE-SCALE]`** `make bench-datalog` runs the flow analysis over this repository's Osprey code and a generated workload of at least 1,000,000 derived tuples, and records tuples, rounds, index searches, peak memory, time, certificate size and checking time. Pull-request CI asserts the counted quantities (tuples, rounds, searches, re-derived tuples per edit), which are deterministic; it never asserts a wall clock. The targets, recorded with the first measurement and only tightened afterwards: batch time within 2× of Soufflé on the same workload, certificate checking within the time of evaluation, and, for each edit of a pinned set of single-function edits whose results from scratch differ in at most 0.1% of the tuples, at most 1% of the tuples re-derived. The time to answer after each of those edits is recorded. On the release run, as paired and interleaved runs on one machine, batch time MUST be within 2× of Soufflé's.
- **`[VERIFY-DATALOG-GATE-INDUSTRIAL]`** `make bench-datalog-industrial` runs a whole-program points-to analysis with its call graph built during the analysis, written in this specification's language after Doop, which specifies such analyses in Datalog [D16]. Its input is the facts of a real open-source program, produced by Doop's fact generator, pinned by digest, fetched by the job and never committed, and chosen so that the result holds at least 100,000,000 tuples. Soufflé runs the same rules on the same facts: every relation MUST be equal and the certificate MUST be accepted. Tuples, rounds, peak memory, time, certificate size and checking time are recorded beside Soufflé's, under the targets of the scale gate. It runs before every release that changes the engine and on demand, never in pull-request CI.

## 13. Decisions [VERIFY-DATALOG-DECISIONS]

- **`[VERIFY-DATALOG-DECISIONS-LATTICE]` Lattices are adopted, after the relational core, with certificates Flix does not have.** Flix shows that lattices and monotone functions extend Datalog with a model-theoretic semantics, for lattices of finite height [D9]. That lets one engine carry `@osprey/bounded`'s intervals beside relations instead of a second fixed-point loop. Two things Flix leaves open are settled in section 4: a lattice result is certified (an ascending trace plus closure), and a lattice of unbounded height is admitted only through a proved widening, graded `upper` and barred from negation, where an over-approximation would become an unsound under-approximation.
- **`[VERIFY-DATALOG-DECISIONS-IFC]` The first analysis is Datalog, not a security type system.** A security type system proves noninterference [D10], and JFlow makes one practical with a decentralised label model, label polymorphism and label inference [D11]. Both put labels in the program's types. The first job must cover existing code in every flavor with no annotation and no AST change, which whole-program facts do. The price is stated in [VERIFY-DATALOG-TAINT-CLAIM]: explicit flows only. A type discipline for information flow through the seam of spec 0050 can be added on top and would cite these facts.
- **`[VERIFY-DATALOG-DECISIONS-IFDS]` IFDS's realizable paths are adopted; IFDS as a solver or as a restriction is not.** Reps, Horwitz and Sagiv solve problems with a finite set of facts and distributive flow functions precisely by graph reachability, in time O(ED³) [D12]. The rules of section 10 take their call and return matching, written as Datalog. Call resolution through closures and handlers depends on two facts at once (the callee value and what it holds), which is outside the distributive frame, and a captured value is shared by every call of its lambda, so the analysis is hosted in general Datalog and no precision or complexity result of [D12] is claimed for it.
- **`[VERIFY-DATALOG-DECISIONS-TRUST]` Checked and proved, not one or the other.** [D6] shows a verified checker makes a reasoner's result trustworthy without trusting the reasoner; [D5] and [D15] show an engine and its optimisations can be proved. Checking alone leaves completeness of the engine and the speed of failure to chance; proving alone leaves the compiled engine's lowering in the trusted base until [IR-LEAN] covers it. Both are required.
- **`[VERIFY-DATALOG-DECISIONS-AGGREGATES]` Aggregates are adopted over finished strata; inside recursion they are lattices.** Count, sum, minimum and maximum over a lower stratum need no new certificate: that stratum is already certified complete, so the checker recomputes the aggregate from it, the same argument that justifies an absent fact. An aggregate that feeds itself is refused; a minimum or maximum that must grow through recursion is a lattice relation (section 4), whose join is proved, and a recursive count or sum has no least fixed point to certify.
- **`[VERIFY-DATALOG-DECISIONS-DEMAND]` Demand transformation is not adopted.** Magic sets rewrite a program so that bottom-up evaluation derives only the facts a query needs [D17]. Here the language server holds the whole maintained result, so a query is an index search ([VERIFY-DATALOG-INCREMENTAL-LSP]); `verify flows` and `clean` are statements about the whole program; and a certificate closes whole strata. A rewrite would need its own proof of equal answers and would have to keep a program with negation stratifiable, for a consumer this specification does not have. It is reconsidered only if a gate of section 12 shows one.

## 14. References [VERIFY-DATALOG-REFERENCES]

Authors, titles, venues, pages and DOIs were checked against CrossRef, and every numeric or technical claim against the text of the paper, on 2026-12-14.

- [D1] H. Jordan, B. Scholz, P. Subotić, "Soufflé: On Synthesis of Program Analyzers," *CAV 2016*, LNCS, pp. 422–430, [DOI](https://doi.org/10.1007/978-3-319-41540-6_23).
- [D2] P. Subotić, H. Jordan, L. Chang, A. Fekete, B. Scholz, "Automatic Index Selection for Large-Scale Datalog Computation," *PVLDB* 12(2):141–153, 2018, [DOI](https://doi.org/10.14778/3282495.3282500). The chain-cover construction was read in the companion report, "Optimal On The Fly Index Selection in Polynomial Time," [arXiv:1709.03685](https://arxiv.org/abs/1709.03685).
- [D3] H. Jordan, P. Subotić, D. Zhao, B. Scholz, "Brie: A Specialized Trie for Concurrent Datalog," *PMAM 2019*, pp. 31–40, [DOI](https://doi.org/10.1145/3303084.3309490).
- [D4] D. Zhao, P. Subotić, B. Scholz, "Debugging Large-scale Datalog: A Scalable Provenance Evaluation Strategy," *ACM TOPLAS* 42(2), Article 7, 2020, [DOI](https://doi.org/10.1145/3379446). The averages quoted are those of its abstract and introduction; its evaluation section also gives about 1.45× for memory.
- [D5] V. Benzaken, É. Contejean, S. Dumbrava, "Certifying Standard and Stratified Datalog Inference Engines in SSReflect," *ITP 2017*, LNCS 10499, pp. 171–188, [DOI](https://doi.org/10.1007/978-3-319-66107-0_12). Its authors call its framework for stratified programs preliminary.
- [D6] J. Tantow, L. Gerlach, S. Mennicke, M. Krötzsch, "Verifying Datalog Reasoning with Lean," *ITP 2025*, LIPIcs 352, 36:1–36:19, [DOI](https://doi.org/10.4230/LIPIcs.ITP.2025.36).
- [D7] F. McSherry, D. G. Murray, R. Isaacs, M. Isard, "Differential Dataflow," *CIDR 2013*, [paper](https://www.microsoft.com/en-us/research/publication/differential-dataflow/).
- [D8] S. Abiteboul, R. Hull, V. Vianu, *Foundations of Databases*, Addison-Wesley, 1995, ISBN 0-201-53771-0, chapter 15, "Negation in Datalog," [chapter](https://webdam.di.ens.fr/Alice/pdfs/Chapter-15.pdf).
- [D9] M. Madsen, M.-H. Yee, O. Lhoták, "From Datalog to Flix: A Declarative Language for Fixed Points on Lattices," *PLDI 2016*, pp. 194–208, [DOI](https://doi.org/10.1145/2908080.2908096).
- [D10] D. Volpano, C. Irvine, G. Smith, "A Sound Type System for Secure Flow Analysis," *Journal of Computer Security* 4(2–3):167–187, 1996, [DOI](https://doi.org/10.3233/JCS-1996-42-304).
- [D11] A. C. Myers, "JFlow: Practical Mostly-Static Information Flow Control," *POPL 1999*, pp. 228–241, [DOI](https://doi.org/10.1145/292540.292561).
- [D12] T. Reps, S. Horwitz, M. Sagiv, "Precise Interprocedural Dataflow Analysis via Graph Reachability," *POPL 1995*, pp. 49–61, [DOI](https://doi.org/10.1145/199448.199462).
- [D13] M. Budiu, T. Chajed, F. McSherry, L. Ryzhyk, V. Tannen, "DBSP: Automatic Incremental View Maintenance for Rich Query Languages," *PVLDB* 16(7):1601–1614, 2023, [DOI](https://doi.org/10.14778/3587136.3587137).
- [D14] H. Jordan, P. Subotić, D. Zhao, B. Scholz, "A Specialized B-tree for Concurrent Datalog Evaluation," *PPoPP 2019*, pp. 327–339, [DOI](https://doi.org/10.1145/3293883.3295719).
- [D15] P.-L. Bégay, P. Crégut, J.-F. Monin, "Developing and Certifying Datalog Optimizations in Coq/MathComp," *CPP 2021*, pp. 163–177, [DOI](https://doi.org/10.1145/3437992.3439913).
- [D16] M. Bravenboer, Y. Smaragdakis, "Strictly Declarative Specification of Sophisticated Points-to Analyses," *OOPSLA 2009*, pp. 243–262, [DOI](https://doi.org/10.1145/1640089.1640108).
- [D17] F. Bancilhon, D. Maier, Y. Sagiv, J. D. Ullman, "Magic Sets and Other Strange Ways to Implement Logic Programs (Extended Abstract)," *PODS 1986*, pp. 1–15, [DOI](https://doi.org/10.1145/6012.15399).
- [D18] "DBSP formalization," Lean 3.51.1 with mathlib, BSD-2, copyright 2022 VMware, Inc., [repository](https://github.com/tchajed/database-stream-processing-theory). Its licence, Lean version and file list were read from the repository on 2026-12-14.
