🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Contracts and Verified Code [VERIFY]

**Status:** Normative specification. Delivery phases, dependencies, and acceptance gates live in [the contracts and verified code plan](../../plans/proofs/contracts-and-verified-code.md). This specification defines required behavior; it does not claim implementation.

## 1. Problem and Goal [VERIFY-GOAL]

Osprey is uncompromising: safe, elegant, and fast, all at once. It already ships a Lean-compatible trusted proof kernel ([0055-ProofKernelAndLeanBridge.md](0055-ProofKernelAndLeanBridge.md)), pluggable type disciplines ([0050-TypeDisciplines.md](0050-TypeDisciplines.md)), dependent proof surfaces ([0049-DependentTypesAndProofs.md](0049-DependentTypesAndProofs.md)), algebraic effects ([0017-AlgebraicEffects.md](0017-AlgebraicEffects.md)), typed arithmetic effects ([0037-ArithmeticEffects.md](0037-ArithmeticEffects.md)), single-owner compile-time memory checking ([0018-MemoryManagement.md](../compiler/0018-MemoryManagement.md)), emitted-IR verification ([IrToLean.md](../tooling/IrToLean.md)), and KLEE symbolic execution ([SymbolicExecution.md](../tooling/SymbolicExecution.md)).

Five architectural gaps prevent everyday Osprey programs from matching—and surpassing—auto-active verifiers such as Dafny and Verus:

1. **No executable contract surface:** No way to attach machine-checked preconditions, postconditions, invariants, termination metrics, ghost state, or proof hints to functions, closures, loops, or algebraic effect operations.
2. **No automatic code-to-logic link:** Proof modules sit beside executable code; nothing generates the logical definition directly from the compiler's canonical AST ([0049-DependentTypesAndProofs.md](0049-DependentTypesAndProofs.md)).
3. **No program-level theory in `dependent`:** `dependent` lacks exact `Int64` overflow semantics, mathematical `MathInt`/`Nat`, booleans, records, algebraic inductives, `match`, and `Seq`/`Set`/`Map`/`Multiset`.
4. **No kernel-reconstructing automation:** The kernel validates proof terms, but no layered pipeline of deterministic decision procedures, LRAT bit-blasting, and proof-reconstructing SMT hammers synthesizes them automatically.
5. **No unified falsification engine:** No contract-driven property-based testing (PBT), coverage-guided semantic fuzzing, differential kernel-vs-binary testing, or automated FFI trust-boundary fuzzing exists to falsify broken code in milliseconds and continuously harden unproved trust boundaries.

**Normative goal:** A programmer writes ordinary Osprey (Default, ML, Python, or TypeScript flavor) with contract comments. Every build either **accepts**—with every obligation discharged by an independently **kernel-checked** proof term and every host/FFI assumption logged in `trusted.json` and continuously fuzzed—or **rejects**, naming the exact violated obligation, supplying a minimal shrunk executable counterexample whenever falsification or a solver finds one, and stating the fix in plain English plus structured `[AI: ...]` proof context. There is no third outcome: an unproved obligation is always a hard compile error, never a warning or unchecked assumption.

## 2. Hard Invariants [VERIFY-CONSTRAINTS]

- **`[VERIFY-DISCIPLINE]` Zero theory in compiler crates:** All verification logic (contract parsing, AST embedding, obligation generation, falsification, decision procedures, SMT proof reconstruction, kernel invocation) lives in Osprey discipline packages per [0050-TypeDisciplines.md](0050-TypeDisciplines.md). Rust compiler crates expose only theory-agnostic seams (canonical AST export, opaque effect-discipline signature tags, checker execution). `discipline_purity.rs` remains green; the canonical AST is never modified for verification or any flavor.
- **`[VERIFY-PLUGGABLE]` One system among many:** The `@requires`/`@ensures`/`@law` notation in this specification belongs to the `contracts` package, not to Osprey. It is never promoted to language syntax, holds no privilege over a user's own guarantee system, and can be replaced or forked by one with a different notation or logic ([TYPES-DISCIPLINE-PLUGGABLE](0050-TypeDisciplines.md#guarantees-are-pluggable-never-baked-in-types-discipline-pluggable)). It gets its IntelliSense through the same seam as any other package.
- **`[VERIFY-COMMENTS]` Non-invasive erasure and zero harm:** Contracts, ghost declarations, and proof hints are comment annotations erased before Hindley-Milner checking and codegen. Any file without a `types=` marker compiles byte-for-byte identically ([TYPES-DISCIPLINE-NO-HARM]).
- **`[VERIFY-AUTOMATIC]` Ordinary contracts need no proof:** The author states what holds and never how to show it. Every obligation goes to the automatic producers first (`[VERIFY-PROVERS-AUTO]`); `@by`, `@assert` and `@proof` exist for what they leave open. The accepted examples made of linear arithmetic, conditions and calls to contracted functions MUST use none of them.
- **`[VERIFY-KERNEL-ONLY]` de Bruijn criterion:** Only the shared <5,000-LOC proof kernel ([PROOF-KERNEL]) accepts an obligation. Decision procedures, simplifiers, SAT/SMT solvers (Z3, cvc5, CaDiCaL), and AI tactics are strictly untrusted *proof producers*; every result must reconstruct into a kernel-checked term or formally verified certificate (Omega/Cooper, LRAT, Alethe). Unreconstructed `unsat` is never accepted.
- **`[VERIFY-NO-ESCAPE]` Zero unchecked escape hatches:** User code has no `assume`, `sorry`, `admit`, `@trusted`, or `{:verify false}`. Only contracts on external host/FFI functions (`extern`) may be assumed; every one appears in build output, is recorded in `trusted.json`, and is continuously fuzzed (`[VERIFY-FALSIFY-TRUSTED-FFI]`).
- **`[VERIFY-REAL-SEMANTICS]` Exact machine semantics:** Executable integers model Osprey's exact 64-bit two's-complement `Int64` with typed `Arith` fault semantics ([0037-ArithmeticEffects.md](0037-ArithmeticEffects.md)), IEEE-754 binary64 floats (`[FLOAT-IEEE-RESULTS]`), and byte-exact UTF-8/NUL-safe strings—never idealized unbounded integers where overflow can occur. Unbounded `MathInt`/`Nat` exist strictly in ghost/spec mode (`[VERIFY-SURFACE-MODES]`) with explicit lossless widening from `Int64`.
- **`[VERIFY-GENERATED]` Single source of truth from canonical AST:** The kernel definition of every verified function, type, and handler is generated mechanically from the canonical AST every build—zero hand-written mirrors that can drift. Unsupported constructs reject explicitly, naming the construct.
- **`[VERIFY-MUTATION]` Mandatory adversarial twins:** Every accepted verified example, library proof, and benchmark ships with single-edit rejected mutation twins (weakened precondition, strengthened postcondition, off-by-one body, deleted `@decreases`, faulty handler arm, tampered proof term). CI fails if any mutant is accepted.
- **`[VERIFY-OWNERSHIP-BRIDGE]` Synergy with Osprey's memory and proof stack:** Linear `@tracked` ghost resources reuse annotation-free compile-time ownership ([MEM-OWNERSHIP-STATIC]) without Rust lifetime annotations; every verified package runs identically across GC, Perceus ARC, Compile-Time Ownership, and WebAssembly (`wasm32`); and proof-engine theorems strictly ratchet `formal_verification` in `coverage-thresholds.json` upward ([PROOF-GUARD-RATCHET]).

## 3. Scholarly Foundations [VERIFY-FOUNDATIONS]

### 3.1 Axiomatic Semantics and Design by Contract
Deductive verification rests on Floyd's inductive assertions ([Floyd 1967](https://doi.org/10.1090/psapm/019/0235771)), Hoare's axiomatic logic ([Hoare 1969](https://doi.org/10.1145/363235.363259)), and Dijkstra's weakest-precondition calculus ([Dijkstra 1975](https://doi.org/10.1145/360933.360975)):
> "Computer programming is an exact science in that all the properties of a program and all the consequences of executing it in any given environment can, in principle, be found out from the text of the program itself by means of purely deductive reasoning. Deductive reasoning involves the application of valid rules of inference to sets of valid axioms." — C. A. R. Hoare, *CACM* (1969)

Bertrand Meyer formalized modular preconditions and postconditions as **Design by Contract** ([Meyer 1992](https://doi.org/10.1109/2.161279)):
> "Each party expects some benefits from the contract, and accepts some obligations in return. Usually, what one of the parties sees as an obligation is a benefit for the other." — Bertrand Meyer, *IEEE Computer* (1992)

Osprey lifts Meyer's client/supplier symmetry from functions to **algebraic effect operations and handlers** (`[VERIFY-EFFECTS]`): `perform` callers bear `@requires` and receive `@ensures`, while every `handler` assumes `@requires` and proves `@ensures`.

### 3.2 Auto-Active Verification, Linear Ghost Types, and SMT Instability
Leino & Moskal coined **auto-active verification** ([Leino & Moskal 2010](http://fm.csl.sri.com/UV10/); [Leino 2010](https://doi.org/10.1007/978-3-642-17511-4_20); [Leino 2023](https://program-proofs.com/)) to make functional proofs practical via in-source annotations:
> "Program verification is unusable. But perhaps not useless. The quality of feedback produced by most verification tools makes it virtually impossible to use them without an extensive background in formal methods." — K. R. M. Leino & M. Moskal, *UV10* (2010)

Dafny ([Leino 2010](https://doi.org/10.1007/978-3-642-17511-4_20)) pioneered dynamic frames ([Kassios 2006](https://doi.org/10.1007/11813099_18)), ghost code, `calc`, and termination metrics over Boogie/Z3. Verus ([Lattuada et al. OOPSLA 2023](https://doi.org/10.1145/3586037); [SOSP 2024](https://doi.org/10.1145/3694715.3695952)) accelerated systems proofs **3–61×** by dropping Boogie, encoding directly to Z3, enforcing `spec`/`proof`/`exec` modes, and pairing Rust ownership with **linear ghost types** (`Tracked<T>`) and `tokenized_state_machine!` concurrency protocols. Yet SMT-only verifiers face two systemic defects: (1) **proof instability** quantified by Mariposa ([Zhou et al. FMCAD 2023](https://doi.org/10.34727/2023/isbn.978-3-85448-060-0_26)) and trigger fragility ([Leino & Pit-Claudel CAV 2016](https://doi.org/10.1007/978-3-319-41528-4_20)):
> "However, multiple teams anecdotally report that this style of automated verification is plagued by proof instability, where semantically irrelevant changes to the query can have large effects on the SMT solver's response." — Y. Zhou et al., *FMCAD 2023*

and (2) **untrusted SMT soundness bugs** routinely exposed by mutational solver fuzzing (Storm, [Mansur et al. ESEC/FSE 2020](https://doi.org/10.1145/3368089.3409763)).

### 3.3 The de Bruijn Criterion, Proof Reconstruction, and End-to-End Compiler Verification
Osprey eliminates SMT trust via the **de Bruijn criterion** ([Barendregt & Wiedijk 2005](https://doi.org/10.1098/rsta.2005.1650)):
> "A Mathematical Assistant satisfying the possibility of independent checking by a small program is said to satisfy the de Bruijn criterion." — H. Barendregt & F. Wiedijk, *Phil. Trans. R. Soc. A* (2005)

Independent checking is fast: LCF reconstruction can beat solver search ([Böhme & Weber ITP 2010](https://doi.org/10.1007/978-3-642-14052-5_14)):
> "Detailed performance data shows that LCF-style proof reconstruction can be faster than proof search in Z3." — S. Böhme & T. Weber, *ITP 2010*

Modern certificate standards—**Alethe** ([Schurr et al. PxTP 2021](https://doi.org/10.4204/EPTCS.336.6); [CADE 2021](https://doi.org/10.1007/978-3-030-79876-5_26)), **Carcara** ([Andreotti et al. TACAS 2023](https://doi.org/10.1007/978-3-031-30823-9_19)), **`lean-smt`** for `cvc5` ([Mohamed et al. CAV 2025](https://doi.org/10.48550/arXiv.2505.15796)), and linear-time **LRAT** SAT proofs ([Cruz-Filipe et al. CADE 2017](https://doi.org/10.1007/978-3-319-63046-5_14)) powering Lean 4's `bv_decide`—deliver full kernel-checked SMT and bitvector automation. At the systems layer, seL4 ([Klein et al. SOSP 2009](https://doi.org/10.1145/1629575.1629596)) and CompCert ([Leroy CACM 2009](https://doi.org/10.1145/1538788.1538814)) prove that source verification must connect to compiled code:
> "Complete formal verification is the only known way to guarantee that a system is free of programming errors." — G. Klein et al., *SOSP 2009*

Osprey further builds on refinement types and reflection ([Rondon et al. PLDI 2008](https://doi.org/10.1145/1375581.1375602); [Vazou et al. ICFP 2014](https://doi.org/10.1145/2628136.2628161); [POPL 2018](https://doi.org/10.1145/3158141); [Lehmann et al. PLDI 2023](https://doi.org/10.1145/3591283)), algebraic effect logics and Dijkstra monads ([Plotkin & Pretnar LICS 2008](https://doi.org/10.1109/LICS.2008.45); [ESOP 2009](https://doi.org/10.1007/978-3-642-00590-9_7); [Swamy et al. POPL 2016](https://doi.org/10.1145/2914770.2837655); [Maillard et al. ICFP 2019](https://doi.org/10.1145/3341708); [Xia et al. POPL 2020](https://doi.org/10.1145/3371119); [Kidney et al. POPL 2024](https://doi.org/10.1145/3632898); [Foo et al. ICFP 2024](https://doi.org/10.1145/3674656)), separation logic ([Reynolds LICS 2002](https://doi.org/10.1109/LICS.2002.1029817); [Jung et al. JFP 2018](https://doi.org/10.1017/S0956796818000151)), and functional ownership translation ([Astrauskas et al. OOPSLA 2019](https://doi.org/10.1145/3360573); [Hamza et al. OOPSLA 2019](https://doi.org/10.1145/3360592); [Ho & Protzenko ICFP 2022](https://doi.org/10.1145/3547647); [Denis et al. ICFEM 2022](https://doi.org/10.1007/978-3-031-17244-1_6)).

### 3.4 Why Fuzzing, Property-Based Testing, Differential Testing, and Mutation Testing Are Fundamental
Dijkstra separated testing from proof ([Dijkstra EWD249, 1970](https://www.cs.utexas.edu/~EWD/ewd02xx/EWD249.PDF)):
> "Program testing can be used to show the presence of bugs, but never to show their absence!" — E. W. Dijkstra, *EWD249* (1970)

Conversely, deductive provers cannot economically catch broken specifications in milliseconds, verify unproved FFI/hardware trust boundaries, or detect compiler/runtime miscompilations—making automated falsification structurally essential:
- **QuickCheck & automatic generator/shrinker synthesis:** [Claessen & Hughes (ICFP 2000)](https://doi.org/10.1145/351240.351266) showed fine-grained functional properties excel under random testing (*"Random testing is especially suitable for functional programs because properties can be stated at a fine grain"*). Industrial fieldwork at Jane Street ([Goldstein et al. ICSE 2024](https://doi.org/10.1145/3597503.3639581)) proved hand-writing constrained generators and shrinkers is the primary adoption bottleneck—solved directly by QuickChick narrowing generators ([Paraskevopoulou et al. ITP 2015](https://doi.org/10.1007/978-3-319-22102-1_22); [Lampropoulos et al. POPL 2018](https://doi.org/10.1145/3158133)) over Hypothesis's internal byte-stream reducer ([MacIver et al. JOSS 2019](https://doi.org/10.21105/joss.01891); [MacIver & Donaldson ECOOP 2020](https://doi.org/10.4230/LIPIcs.ECOOP.2020.13)).
- **Coverage-guided structure-aware fuzzing & concrete counterexamples:** **FuzzChick** ([Lampropoulos et al. OOPSLA 2019](https://doi.org/10.1145/3360607)), **Zest** ([Padhye et al. ISSTA 2019](https://doi.org/10.1145/3293882.3330576)), **AFLFast** ([Böhme et al. CCS 2016](https://doi.org/10.1145/2976749.2978428)), and **AFL++** ([Fioraldi et al. WOOT 2020](https://www.usenix.org/conference/woot20/presentation/fioraldi)) drive typed generators into deep branches, while **Nitpick** ([Blanchette & Nipkow ITP 2010](https://doi.org/10.1007/978-3-642-14052-5_11)), **Dynamic Witnesses** ([Seidel et al. ICFP 2016](https://doi.org/10.1145/2951913.2951915)), and Dafny counterexample/test tooling ([Chakarov et al. TACAS 2022](https://doi.org/10.1007/978-3-030-99524-9_23); [Fedchin et al. NFM 2023](https://doi.org/10.1007/978-3-031-33170-1_24)) prove concrete witnesses beat raw SMT models.
- **Differential random testing (DRT), mutation testing, and symbolic execution:** [McKeeman (1998)](https://api.semanticscholar.org/CorpusID:14018070) (*"Writing a good test generator requires embedding that same knowledge in the generator"*), **Csmith** ([Yang et al. PLDI 2011](https://doi.org/10.1145/1993316.1993532): *"to date, we have found and reported more than 325 bugs in mainstream C compilers"*), and AWS **Cedar**'s Verification-Guided Development ([Cutler et al. OOPSLA 2024](https://doi.org/10.1145/3649835)) prove DRT keeps formal Lean models locked to production binaries. Mutation testing ([Jia & Harman IEEE TSE 2011](https://doi.org/10.1109/TSE.2010.62)) detects weak specs, while **DART** ([Godefroid et al. PLDI 2005](https://doi.org/10.1145/1065010.1065036)) and **KLEE** ([Cadar et al. OSDI 2008](https://dl.acm.org/doi/10.5555/1855741.1855756)) bridge verified contracts into unverified C-interop boundaries.

## 4. Dafny & Verus Feature Canvas: Parity and Superiority [VERIFY-PARITY]

### 4.1 Feature Parity & Superiority Matrix
| Capability Axis | Dafny 4 | Verus (Rust) | Osprey `[VERIFY]` Target | Osprey Verdict |
| :--- | :--- | :--- | :--- | :--- |
| **Function contracts** | `requires`, `ensures`, `decreases`, `reads`, `modifies`, `old` | `requires`, `ensures`, `recommends`, `decreases`, `opens_invariants`, `no_unwind`, `old` | `@requires`, `@ensures`, `@recommends`, `@decreases`, `@old`, `@invariant`; automatic `Arith` fault-freedom + termination obligations | **Parity+** (total + zero-fault default) |
| **Higher-order & closure specs** | Function-value `requires`/`reads`; limited stateful closures | `exec` closure `requires`/`ensures` (`Fn`/`FnMut`/`FnOnce`) | Contracts on first-class functions & closures with polymorphic effect rows `! E` | **Superior** (effect-row polymorphic) |
| **Effect & handler contracts** | None (imperative `modifies` frames only) | None (traits / raw FFI) | `@requires`/`@ensures`/`@invariant` on `effect` ops, value/control/`resume`/`abort` arms, enforced cross-module (`[VERIFY-EFFECTS-ANYWHERE]`) | **Unmatched Superiority** |
| **Execution modes & ghost code** | `ghost var`/`method`, `lemma`, `twostate`, `function` vs `function method`, `predicate` | 3 modes (`spec`/`proof`/`exec`), `Ghost<T>` & linear `Tracked<T>`, `closed`/`open` | 3 modes (`@spec`/`@proof`/`exec`), `@ghost` & linear `@tracked` on `[MEM-OWNERSHIP-STATIC]`, `@opaque`/`@reveal` | **Superior** (linear ghost, zero lifetime syntax) |
| **Structured proofs & tactics** | `assert ... by`, `calc`, `forall` stmt, `reveal`/`opaque`, `{:fuel}`, `{:induction}` | `assert(...) by(...)`, `calc!`, `by(bit_vector\|nonlinear_arith\|compute)`, `reveal_with_fuel`, `broadcast use`/`group` | `@assert ... @by(...)`, `@calc`, `@opaque`/`@reveal(fuel)`, `@broadcast`/`@broadcast_group`, `@by(lia\|bitvec\|nonlinear\|compute\|smt\|lean)` | **Parity+** (every hint kernel-checked) |
| **Coinduction & infinite traces** | `least`/`greatest` predicates & lemmas | Encoded via state machines | `@coinductive` specs & co-lemmas for streams, reactive signals (`[STAGE-SIGNALS]`), and `spawnDaemon` fibers | **Parity+** (integrated with fibers) |
| **Spec & machine types** | Unbounded `int`, `nat`, `bvN`, subset types, `seq`/`set`/`multiset`/`map`, ADTs | `int`/`nat` (spec), `uN`/`iN` (exec), `Seq`/`Set`/`Map`/`Multiset`, `spec_fn`, Rust ADTs | Exact `Int64`/`Float64` (exec) & `MathInt`/`Nat`/`BitVec64`/`Seq`/`Set`/`Map`/`Multiset` (spec), `@type` subset refinements, Osprey unions/records | **Parity+** (static `Arith` fault discharge) |
| **Aliasing, heap & concurrency** | Dynamic frames (`reads`/`modifies` `set<object>`); sequential | Borrow checker + `PCell`/`PPtr`/`PointsTo` + `tokenized_state_machine!` + `AtomicInvariant` | Immutable acyclic heap (`[MEM-ACYCLIC]`), single-owner `[MEM-OWNERSHIP-STATIC]`, lexical `mut` cells, stateful handler `@invariant`, `@protocol` fiber state machines | **Superior** (no aliasing burden; native fibers) |
| **Refinement & modularity** | `refines` modules, traits, abstract types | Trait specs, multi-crate verification | Contracted effects (behavioral handler refinement), cross-module `hm`/`bounded`/`contracts` interop with RAC boundary stubs | **Parity+** (sound `hm` boundary) |
| **Trusted Computing Base (TCB)** | Dafny + Boogie + Z3 (~400k LOC) + target compilers (**no kernel**) | Verus + VIR/AIR + Z3 (~400k LOC) + `rustc` (**no kernel**) | **<5,000-LOC Lean-compatible proof kernel (`[VERIFY-KERNEL-ONLY]`)**; Z3/cvc5/CaDiCaL/AI untrusted; LLVM IR verified via `[IR-LEAN]` | **Unmatched Superiority** (de Bruijn + IR proofs) |
| **Verification stability** | Vulnerable to Z3 seed/trigger drift (`rlimit`, `--isolate-assertions`) | Vulnerable to Z3 drift (`--profile`, `rlimit`, `broadcast`) | Kernel-native deterministic provers first (Omega/Cooper, `rfl`, LRAT) + cached kernel proof terms + trigger linting + CI Mariposa gate | **Unmatched Superiority** (deterministic replay) |
| **Fuzzing, PBT, SymEx & witnesses** | Post-hoc `dafny generate-tests` (DTest) & Z3 models; no shrinking/greybox fuzz | Minimal counterexamples; no PBT, shrinking, or fuzzing | **6-pillar falsification engine (`[VERIFY-FALSIFY]`):** sub-50 ms `@requires`-derived PBT + internal shrinking + FuzzChick/Zest fuzzing + `trusted.json` FFI fuzzing + 5-oracle DRT + KLEE bridge | **Unmatched Superiority** |
| **Trust auditing & supply chain** | `dafny audit` (`{:axiom}`, `{:verify false}`) | Manual/CI grep for `admit`/`assume`/`external_body` | Zero user `assume`/`sorry`; `typeDiagram`-schema `trusted.json` ledger with FFI fuzz telemetry & kernel receipts (`osprey verify audit`) | **Unmatched Superiority** |
| **Multi-flavor & multi-target** | Single syntax; transpiles to C#/Java/JS/Go/Py | Rust syntax only; native targets | Uniform contracts across **Default, ML, Python, TypeScript**; verified identical output across **GC, ARC, Ownership, Wasm32** | **Unmatched Superiority** |

### 4.2 Seven Pillars of Architectural Superiority `[VERIFY-SUPERIORITY]`
1. **Kernel-checked auto-active ergonomics:** Dafny/Verus-level contract convenience backed by an independent <5,000-LOC kernel (`[VERIFY-KERNEL-ONLY]`) so solvers and AI agents can never bypass soundness.
2. **First-class contracted algebraic effects:** Swapping mock, test, or production handlers is statically proved safe across module boundaries (`[VERIFY-EFFECTS]`).
3. **Zero-overhead static fault discharge:** Proving arithmetic preconditions discharges `Arith` statically, enabling SPARK-grade AoRTE and verified overflow-check elision (`[VERIFY-EMBEDDING-ARITH]`).
4. **Immutable + annotation-free ownership simplicity:** Acyclic immutability + `[MEM-OWNERSHIP-STATIC]` eliminate both Dafny dynamic-frame boilerplate and Rust lifetime annotations while keeping linear `@tracked` ghost protocols.
5. **Deterministic proof stability:** Kernel-native decision procedures (Omega/Cooper, `rfl`, LRAT) and content-addressed kernel proof caching eliminate SMT butterfly effects (`[VERIFY-STABILITY]`).
6. **Falsification-first verification + continuous FFI/DRT fuzzing:** Broken contracts fail in milliseconds with minimal shrunk Osprey witnesses, while every `trusted.json` FFI contract and compiled backend is fuzzed continuously (`[VERIFY-FALSIFY]`).
7. **End-to-end trust closure via `[IR-LEAN]`:** Source contracts prove user behavior in the kernel while `[IR-LEAN]` proves compiled LLVM IR in the exact same kernel.

## 5. Contract Surface, Modes, and Ghost Language [VERIFY-SURFACE]

### 5.0 Laws and Inferred Demands: the Primary Surface `[VERIFY-SURFACE-LAWS]`

Dafny and Verus make the programmer restate the program as clauses: name the result, split every fact into `requires` and `ensures`, quantify by hand, pick a mode, and write a separate lemma for anything that relates two functions. Osprey's primary surface has two ideas instead, and the clause forms of 5.1 are their long spelling.

**1. A law is an ordinary boolean expression that calls the function** (`[VERIFY-SURFACE-LAWS]`). Its free names are universally quantified and typed by inference; `when` states the cases it speaks about.

```osprey
// osprey: types=contracts
namespace limits

// @law lo <= clamp(x, lo, hi) <= hi      when lo <= hi
// @law clamp(x, lo, hi) == x             when lo <= x <= hi
fn clamp(x, lo, hi) = if x < lo { lo } else if x > hi { hi } else { x }

// @law sumTo(n) == n * (n + 1) / 2       when 0 <= n <= 1000000
fn sumTo(n) = if n == 0 { 0 } else { n + sumTo(n - 1) }

// @law reverse(reverse(xs)) == xs
// @law length(reverse(xs)) == length(xs)
// @law decode(encode(value)) == Success(value)
```

The same program in Verus needs `-> (r: i64)`, `requires`, `ensures`, `decreases`, `spec fn` twins, `as int` casts and one `proof fn` per relation between functions. Here there is no `result`, no `forall`, no mode keyword, no cast and no type annotation, and `a <= b <= c` chains.

- **`[VERIFY-SURFACE-LAWS-ONE]` One line, four artifacts.** Each law is (a) a theorem the kernel checks (`[VERIFY-KERNEL-ONLY]`); (b) a property the falsifier runs first, its free names the generators and its `when` the narrowing (`[VERIFY-FALSIFY-PREPROOF]`); (c) a documented example, rendered with the function's docs; (d) a fact every caller of the functions it mentions may use, in scope exactly where those functions are called, so there is no global broadcast to tame (`[VERIFY-STABILITY-BROADCAST]`).
- **`[VERIFY-SURFACE-LAWS-ARITH]` Mathematical reading.** Arithmetic in a law is exact (`MathInt`); the checker proves the machine result equals it or reports the overflowing input. `sumTo` above therefore also proves overflow freedom.
- **`[VERIFY-SURFACE-LAWS-TERMINATION]` Measures are found, not written.** Structural recursion and a single decreasing lower-bounded integer argument are proved terminating with no `@decreases`; only a measure the search cannot find is written.
- **`[VERIFY-SURFACE-LAWS-CLAUSES]` Clause equivalence.** `@ensures Q(result)` on `f` is the law `Q(f(params))`; `@requires P` is the demand `P` below. Both spellings may be mixed and mean the same obligations.

**2. Demands are inferred, like effect rows** (`[VERIFY-SURFACE-INFERRED]`). Every partial step of a body — an index, a division, an arithmetic operation that can overflow, a call whose callee has a demand — raises a demand. A demand the body's own path conditions prove is discharged there. One that only mentions parameters becomes part of the function's inferred **demand row** and moves to each caller, exactly as an unhandled effect moves up an effect row, until it is proved or the fault is handled.

```osprey
fn average(total, count) = total / count          // inferred: demands count != 0
fn mean(xs) = average(sum(xs), length(xs))         // inferred: demands length(xs) != 0
fn report(xs) = if isEmpty(xs) { 0 } else { mean(xs) }   // discharged: nothing left to demand
```

Nobody wrote a precondition. A call that cannot meet a demand is refused with the demand, the path it came down and a shrunk witness.

- **`[VERIFY-SURFACE-INFERRED-DECIDABLE]` Deterministic inference.** Inferred demands are quantifier-free formulas over parameters produced by weakest-precondition propagation along the canonical AST and decided by Tiers 1–2 (`[VERIFY-PROVERS-EVAL]`, `[VERIFY-PROVERS-LIA]`); nothing is guessed and the same source always infers the same row (bi-abduction [Calcagno et al., POPL 2009](https://doi.org/10.1145/1480881.1480917); liquid type inference [Rondon et al., PLDI 2008](https://doi.org/10.1145/1375581.1375602)). A demand outside that fragment is reported for the author to state.
- **`[VERIFY-SURFACE-INFERRED-EXPORT]` Rows are shown, and pinned at boundaries.** Hover, `--signature` and the docs print the inferred row. An exported function may pin it with `// @demands <pred>`; the pin must imply the inferred row, so a later change that needs more from callers is an error at the definition, never a surprise downstream.
- **`[VERIFY-SURFACE-INFERRED-ARITH]` The `Arith` effect is the fallback.** A function whose arithmetic demands are neither discharged nor pinned keeps `Arith` in its effect row and is still correct by handling; proving the demands removes the effect and the runtime check (`[VERIFY-EMBEDDING-ARITH]`).

**3. Effects get their equations back** (`[VERIFY-EFFECTS-LAWS]`). Algebraic effects are operations *and equations* [Plotkin & Power, 2003](https://doi.org/10.1023/A:1023064908962); effect-handler languages kept the operations and dropped the equations. A law above an effect states one, and a handler is accepted only when it satisfies every law of the effect it handles (`[VERIFY-EFFECTS-HANDLER]`), so a mock, a test double and production are each proved a model of the same theory.

```osprey
effect Store {
    // @law { perform Store.put(v); perform Store.get() } == v
    // @law { perform Store.put(a); perform Store.put(b); perform Store.get() } == b
    put: fn(int) -> Unit
    get: fn() -> int
}

effect Ledger {
    // @law 0 <= perform Ledger.withdraw(amount) <= amount     when amount >= 0
    withdraw: fn(int) -> int
}
```

### 5.1 Contract Clauses `[VERIFY-SURFACE-CLAUSES]`
The explicit long forms. Most code needs only the laws and inferred demands of 5.0; these exist for what 5.0 cannot say in one line. Annotations sit directly above a function, closure, loop/iterator, type alias, effect operation, or handler factory; repeated clauses conjoin.

| Annotation | Applies To | Semantics |
| :--- | :--- | :--- |
| `// @law <expr> [when <pred>]` | `fn`, `effect` op, module | A universally quantified fact about the functions it calls (`[VERIFY-SURFACE-LAWS]`): theorem, property test, documented example and caller fact at once. |
| `// @demands <pred>` | exported `fn`, `extern` | Pins the inferred demand row (`[VERIFY-SURFACE-INFERRED-EXPORT]`); must imply what the body needs. |
| `// @requires <pred>` | `fn`, closure, `effect` op, `extern` | Caller obligation; callee assumption. Checked for satisfiability (`[VERIFY-FALSIFY-VACUITY]`). |
| `// @ensures <pred>` | `fn`, closure, `effect` op, `extern`, loop | Callee obligation; caller assumption. May reference `result` and `@old(expr)`. |
| `// @recommends <pred>` | `@spec` fn | Soft well-formedness hint (Verus parity); automatically re-checked on downstream proof failure. |
| `// @decreases <meas>` | Recursive `fn`, loops | Well-founded lexicographic measure (`Nat`, lower-bounded `Int64`, or smaller inductive). Required unless `@coinductive` or `div`. |
| `// @invariant <pred>` | Loops, handler factories, types | Proved at initialization and preserved by every iteration, handler arm, or constructor. |
| `// @type <Name> = <x>: <T> \| <pred>` | Type alias | Subset refinement type erased to `T`; constructors prove `<pred>`, uses assume `<pred>`. |
| `// @opaque` / `// @reveal <fn>[(fuel)]` | `@spec` or pure `fn` / proof block | Unfolding visibility control (fuel defaults to 1). |
| `// @broadcast` / `// @broadcast_group <G>` / `// @use_group <G>` | `@lemma` / module or fn | Scoped quantifier-lemma activation (Verus parity); unguarded global broadcasts forbidden. |
| `// @trigger <expr>, ...` | Quantifiers | Explicit E-matching pattern validated against matching-loop rules (`[VERIFY-STABILITY-TRIGGERS]`). |
| `// @coinductive` | Streams, signals, daemons | Greatest-fixed-point semantics for infinite behaviors (Dafny `greatest` parity). |

**Default implicit obligations:** Every verified `exec` function automatically receives (1) `Arith` fault freedom (unless `Arith` remains in its effect row) and (2) termination (unless `div` is explicitly permitted).

### 5.2 Predicates, Modes, Ghost Resources, Proofs, and Flavors
- **`[VERIFY-SURFACE-PREDICATES]` Total pure predicates:** Literals (`int`, `float`, `bool`, `string`, `MathInt`, `Nat`, `BitVec64`), parameters, `result`, `@old(cell)`, records/tuples/unions, exact `Int64` and unbounded `MathInt`/`Nat` operators, boolean connectives (`&& || ! ==> <==>`), `if`, exhaustive `match`, local `let`, pure verified/`@spec` calls, erased `Seq`/`Set`/`Multiset`/`Map`, bounded executable quantifiers (`forall`/`exists x in lo..hi => p`, `x in xs => p`), and triggered unbounded spec quantifiers (`forall`/`exists x: T => p`). Effectful or `hm` calls in predicates are rejected (`[TYPES-DISCIPLINE-PRINCIPLES-PURE]`).
- **`[VERIFY-SURFACE-MODES]` Three execution modes:** `exec` (ordinary compiled code; non-interfering with ghost values), `@spec` (pure total math, erased at codegen, executable as test oracle in its decidable fragment), and `@proof`/`@lemma` (ghost proof procedures constructing evidence and manipulating `@tracked` tokens with zero runtime cost).
- **`[VERIFY-SURFACE-GHOST]` Ghost & linear ghost state:** `// @ghost let v: T = e` (copyable, erased, Verus `Ghost<T>` parity) and `// @tracked let tok: Tok = e` (single-owner linear ghost checked by `[MEM-OWNERSHIP-STATIC]`, Verus `Tracked<T>` parity, zero lifetime syntax).
- **`[VERIFY-SURFACE-PROOFS]` Structured proof hints:** For obligations the automatic producers leave open (`[VERIFY-AUTOMATIC]`): `// @assert <pred>`, `// @assert <pred> @by(lia|bitvec|nonlinear|compute|induction <v>|smt|lean <thm> from <file>)` (scoped premises), `// @calc { e0 == e1 @by(...) ; <= e2 @by(...) }` (step-isolated transitive chains), and `// @proof <name> from <file.lean>` (exact statement-matched external kernel term).
- **`[VERIFY-SURFACE-FLAVORS]` Multi-flavor uniformity:** Identical semantics across Default, ML, Python (`# @requires`), and TypeScript using each flavor's line-comment prefix and active flavor parser into the shared canonical AST.

```osprey
// osprey: types=contracts
namespace limits

// @requires lo <= hi
// @ensures lo <= result && result <= hi
fn clamp(x: int, lo: int, hi: int) -> int = if x < lo { lo } else if x > hi { hi } else { x }

// @requires 0 <= n && n <= 1000000
// @ensures (result as MathInt) == (n as MathInt) * ((n as MathInt) + 1) / 2
// @decreases n
fn sumTo(n: int) -> int = if n == 0 { 0 } else { n + sumTo(n - 1) }
```

## 6. Contracts on Algebraic Effects, Handlers, and Concurrent Protocols [VERIFY-EFFECTS]

```osprey
// osprey: types=contracts
namespace bank

effect Ledger {
    // @requires amount > 0 && amount <= 1000000
    // @ensures result >= 0 && result <= amount
    withdraw: fn(int) -> int
}

// @requires total > 0 && total <= 1000000
// @ensures result >= 0 && result <= total
fn payOut(total: int) -> int ! Ledger = perform Ledger.withdraw(total)

let live = handler Ledger { withdraw amount => amount }      // proved
let mock = handler Ledger { withdraw amount => amount + 1 }  // rejected: violates result <= amount
```

- **`[VERIFY-EFFECTS-CALLER]` Modular `perform`:** Each `perform E.op(args)` proves `op.@requires(args)` under the path condition and assumes `op.@ensures(args, res)` afterwards, independent of which handler runs.
- **`[VERIFY-EFFECTS-HANDLER]` Handler arms:** Value arms assume `@requires` (+ `@invariant`) and prove `@ensures` (+ `@invariant`). `control once` arms prove `@ensures` (+ `@invariant`) at every reachable `resume(v)`. `control abort` arms have no `op.@ensures` obligation; they establish the enclosing `handle` postcondition and preserve `@invariant`. `return` transforms the normal result; `finally` remains total (`[EFFECTS-FINALLY-TOTAL]`) and preserves `@invariant` on normal and abort paths.
- **`[VERIFY-EFFECTS-ANYWHERE]` Cross-module enforcement (theory-agnostic):** Exported module signatures carry an opaque `effect_disciplines` tag per [0050-TypeDisciplines.md](0050-TypeDisciplines.md) (zero theory words in Rust crates). Any module outside that discipline (including `hm`) installing a `handler` or `handle` for a guarded effect is rejected: `"Cannot install a handler for effect 'Ledger' in an 'hm' module because 'Ledger' requires discipline 'contracts'. Add '// osprey: types=contracts' to this module or move the handler into a 'contracts' module."` Minting a capability with `handle E as cap` is refused the same way, and a tag that names no exported effect or another discipline is a checker error.
- **`[VERIFY-EFFECTS-STATE]` Stateful handler invariants:** Handler factories declare `// @invariant <pred>` over captured cells and `@ghost` state; initialization establishes it, every arm and `finally` preserves it, and `@ensures` may relate `@old(cell)` to `cell` (e.g., monotonic `Clock`).
- **`[VERIFY-EFFECTS-PROTOCOLS]` Tokenized concurrent fiber protocols:** A `@protocol` declaration (Verus `tokenized_state_machine!` parity) defines an abstract state machine, inductive invariant, and linear `@tracked` ghost tokens exchanged over typed `Channel<T>` messages across structured `spawn(deadline:)` fibers ([0036-StructuredConcurrency.md](0036-StructuredConcurrency.md)), proving global concurrency invariants locally without exposing thread interleavings to SMT.

## 7. Canonical AST Embedding and End-to-End Semantics [VERIFY-EMBEDDING]

- **`[VERIFY-EMBEDDING-AST]` Theory-agnostic canonical AST export:** The compiler exposes deterministic JSON serialization of the post-desugaring canonical AST plus spans/comment trivia (Protocol v3 `ast` field or `--ast-json`) across all four flavors, eliminating regex scanning while keeping `discipline_purity.rs` green.
- **`[VERIFY-EMBEDDING-ARITH]` Exact machine embedding & static `Arith` discharge:** `Int64` embeds to a 64-bit signed model with `ArithOutcome := ok Int64 | fault ArithKind` matching [0037-ArithmeticEffects.md](0037-ArithmeticEffects.md) (`INT64_MIN % -1 = ok 0`, `/` returns `Float64`, total `wrap*`/`sat*`/`checked*`); records → `structure`, unions → `inductive`, `match` → `casesOn`, `List<T>` → `Seq T`, `Map<K,V>` → byte-exact finite map (preserving embedded `\0` keys). Proving every arithmetic op `ok` discharges `Arith` from the HM effect row and permits verified overflow-check elision.
- **`[VERIFY-EMBEDDING-EFFECTS]` Effectful embedding:** Value and `once` `perform` sites embed via Dijkstra-monad / Interaction-Tree transformers ([Maillard et al. ICFP 2019](https://doi.org/10.1145/3341708); [Xia et al. POPL 2020](https://doi.org/10.1145/3371119)); `control abort` and `try ... finally` embed to short-circuiting sum continuations.
- **`[VERIFY-EMBEDDING-OWNERSHIP]` Pure functional cell translation:** Lexical unaliased `mut` cells translate via Aeneas-style functional state-passing ([Ho & Protzenko ICFP 2022](https://doi.org/10.1145/3547647)), producing pure first-order kernel terms with zero heap-aliasing axioms.
- **`[VERIFY-EMBEDDING-IR-CLOSURE]` Compiler closure via `[IR-LEAN]`:** Source contracts prove functional correctness in the kernel; `[IR-LEAN]` ([IrToLean.md](../tooling/IrToLean.md)) verifies selected compiled LLVM IR in the same kernel, and the [scores](../tooling/ProofGuard.md#scores-proof-guard-scores) say how much of it. Unproved lowering paths are continuously tested by `[VERIFY-FALSIFY-DIFFERENTIAL]`.

## 8. Verification Pipeline and Boundary Semantics [VERIFY-PIPELINE]

```mermaid
flowchart LR
    Src["Osprey Source + Contract Comments"] --> AST["Canonical AST Export (Theory-Free)"]
    AST --> Check["Discipline Checker (@osprey/contracts)"]
    Check --> Embed["Mechanical Kernel Embedding"]
    Embed --> VCG["Obligation & VC Generator"]
    VCG --> Falsify["Fast Pre-Proof Falsifier (<=50ms PBT + Shrink)"]
    Falsify -->|"Witness Found"| Reject["Hard Compile Error + Minimal Witness"]
    Falsify -->|"No Quick Refutation"| Provers["Layered Untrusted Producers (1..8)"]
    Provers -->|"Proof Term / Cert"| Kernel["Osprey Proof Kernel (<5k LOC)"]
    Provers -->|"Timeout / Unknown"| DeepFuzz["Deep Fuzz + SMT Countermodel"]
    DeepFuzz --> Reject
    Kernel -->|"REJECTED"| Reject
    Kernel -->|"ACCEPTED"| Cache["Proof-Term Cache + trusted.json"]
    Cache --> Erase["Erase -> HM Signature + RAC Boundary"]
    Erase --> Codegen["LLVM / Wasm32 (GC / ARC / Ownership)"]
```

- **`[VERIFY-PIPELINE-STAGES]` Ten deterministic stages:** (1) Read canonical AST, spans, and imported discipline signatures; (2) check `exec`/`@spec`/`@proof` modes, linearity of `@tracked`, and predicate purity; (3) embed AST mechanically into kernel defs; (4) generate obligations (vacuity, call-site `@requires`, `@ensures`, `Arith`, `@decreases`, `@invariant`, `@assert`/`@calc`, handler arms/`resume`); (5) run fast pre-proof PBT falsifier (`<= 50 ms`) alongside Tiers 1–2; (6) invoke untrusted producers 1–8 in cheapest-first order; (7) verify produced terms in Osprey's proof kernel and cache content-addressed receipts; (8) emit `trusted.json` ledger; (9) erase annotations/ghost code and return HM signature + `effect_disciplines`; (10) report AGENTS.md diagnostics.
- **`[VERIFY-PIPELINE-ERASURE]` Complete erasure:** No contract, `@spec`, `@proof`, `@ghost`, `@tracked`, or proof term ever reaches LLVM or Wasm codegen.
- **`[VERIFY-PIPELINE-BOUNDARY-RAC]` Verified-to-`hm` boundary protection:** `contracts` → `contracts` calls have zero runtime check overhead. `hm` → `contracts` calls either accept validated refinement constructors or execute an erased Runtime Assertion Check (RAC) stub returning typed `Result<T, ContractViolation>` (never panicking, `[FAILURE-EXPLICIT]`). Non-executable unbounded `@requires` cannot be called directly from `hm`.

## 9. Layered Untrusted Proof Producers [VERIFY-PROVERS]

Every producer is **untrusted**; only the proof kernel accepts (`[VERIFY-KERNEL-ONLY]`).

**`[VERIFY-PROVERS-AUTO]` Every obligation is tried automatically.** With no `@by`, an obligation goes through Tiers 1 to 4 in order, and a tier that splits it sends the parts back to Tier 1. An `@by` names one producer and skips the order. For the example below, the author writes the two contract lines and nothing else:

```osprey
// @requires 0 <= lo && lo <= hi
// @ensures lo <= result && result <= hi
fn middle(lo, hi) = lo + intDiv(hi - lo, 2)
```

The checker asks four things: that `hi - lo` fits `int`, that the sum fits, that `lo <= result`, and that `result <= hi`. `hi - lo` is not negative, so its half `q` satisfies `2 * q <= hi - lo` and `hi - lo <= 2 * q + 1`. All four answers follow from these by adding and rounding inequalities. `intDiv(lo + hi, 2)` is refused, because `lo + hi` can overflow.

- **`[VERIFY-PROVERS-AUTO-BUDGET]` Same source, same answer.** Budgets count steps, splits and evaluated cases, never time, and the order of the search is fixed.
- **`[VERIFY-PROVERS-AUTO-OPEN]` An open obligation is an error.** It names the contract, the path that reaches it and the facts known there. It gives a counterexample when one is found, and otherwise says that the contract may still be true and which fact would settle it.

The producers, cheapest first:

1. **`[VERIFY-PROVERS-EVAL]` Evaluation (`rfl` / `decide`, `@by(compute)`):** Direct kernel reduction and decidable reflection.
2. **`[VERIFY-PROVERS-LIA]` Certified LIA (`@by(lia)`):** Pure-Osprey Omega/Cooper procedure (Cooper 1972; [Pugh 1992](https://doi.org/10.1145/135226.135233)) emitting explicit kernel-replayed certificates covering bounds, indexing, and `Int64` overflow without SMT.
   - **`[VERIFY-PROVERS-LIA-CERT]` Certificates come first.** To show a goal, assume its opposite, multiply the known inequalities by non-negative numbers and add them up until they say `0 <= -1`. Where every coefficient of an inequality has a common divisor, the constant is divided and rounded too, which uses that the values are whole numbers ([Chvátal 1973](https://doi.org/10.1016/0012-365X(73)90167-2)). The certificate is only the list of those steps. Finding it may be slow and is untrusted; checking it is a few additions, done by one function that runs in the kernel and is itself shown, once, to accept only true goals ([Besson 2007](https://doi.org/10.1007/978-3-540-74464-1_4)). Omega/Cooper elimination runs only when no certificate is found.
3. **`[VERIFY-PROVERS-SIMPLIFY]` Congruence, Rewriting & Case Split:** Simplifies `if`/`match`/projections, unfolds non-opaque defs to fuel, applies scoped `@broadcast` rules, splits cases, and retries Tiers 1–2.
4. **`[VERIFY-PROVERS-INDUCTION]` Induction (`@decreases`):** Automatic well-founded and structural induction over recursive definitions and inductives.
5. **`[VERIFY-PROVERS-BITVEC]` Certified Bit-Vector SAT (`@by(bitvec)`):** Bit-blasts `Int64`/`BitVec64` goals to CaDiCaL and verifies linear-time **LRAT** UNSAT certificates ([Cruz-Filipe et al. CADE 2017](https://doi.org/10.1007/978-3-319-63046-5_14)) inside a formally verified kernel LRAT checker (Lean 4 `bv_decide` parity).
6. **`[VERIFY-PROVERS-NONLINEAR]` Scoped Nonlinear (`@by(nonlinear)`):** Isolated polynomial normalization and nonlinear solving with kernel reconstruction.
7. **`[VERIFY-PROVERS-HAMMER]` Proof-Reconstructing SMT Hammer (`@by(smt)`):** `cvc5` Alethe proofs ([Barbosa et al. TACAS 2022](https://doi.org/10.1007/978-3-030-99524-9_24); [Andreotti et al. TACAS 2023](https://doi.org/10.1007/978-3-031-30823-9_19); [Mohamed et al. CAV 2025](https://doi.org/10.48550/arXiv.2505.15796)) and Z3 LCF reconstruction ([Böhme & Weber ITP 2010](https://doi.org/10.1007/978-3-642-14052-5_14)); `sat` models seed concrete counterexample replay.
8. **`[VERIFY-PROVERS-EXTERNAL]` User / AI Proof Terms (`// @proof <name> from <file.lean>`):** Checked in the kernel with **exact alpha-equivalent structural statement equality** against the generated obligation—blocking single-token AI cheating.

## 10. Verification Stability and Predictability [VERIFY-STABILITY]

- **`[VERIFY-STABILITY-BROADCAST]` Scoped context:** Library lemmas are activated explicitly via `@use_group <G>`; complex defs default to `@opaque`/`@reveal(fuel)`.
- **`[VERIFY-STABILITY-TRIGGERS]` Trigger & matching-loop validation:** Unbounded SMT quantifiers obey Leino & Pit-Claudel's trigger rules ([CAV 2016](https://doi.org/10.1007/978-3-319-41528-4_20)); triggerless quantifiers and provable matching loops reject statically.
- **`[VERIFY-STABILITY-CACHE]` Content-addressed kernel proof cache:** Keyed on `(body_digest, contract_digest, imported_spec_digests, kernel_revision)`—replaying deterministic kernel terms without re-invoking SMT on unchanged proofs.
- **`[VERIFY-STABILITY-MARIPOSA]` Profiler & CI perturbation gate:** `osprey verify profile` reports per-obligation latency, producer tier, `rlimit`, and top quantifier instantiations; CI runs Mariposa-style query perturbations ([Zhou et al. FMCAD 2023](https://doi.org/10.34727/2023/isbn.978-3-85448-060-0_26)) requiring ≥ 95% automation stability.

## 11. Fuzz Testing, Property-Based Testing, Differential Testing, and Symbolic Execution [VERIFY-FALSIFY]

```mermaid
flowchart TD
    Contract["Contract (@requires / @ensures / @invariant)"] --> Gen["Precondition-Guided Generators (Narrowing + SMT Seeds)"]
    Gen --> Stream["Choice-Stream Internal Shrinker (Hypothesis Model)"]
    Stream --> P1["1. Pre-Proof Fast Falsifier (<=50ms)"]
    Stream --> P2["2. Coverage-Guided Semantic Fuzzer (FuzzChick / Zest)"]
    Stream --> P3["3. Continuous trusted.json FFI/Host Fuzzer"]
    Stream --> P4["4. 5-Oracle Kernel vs Binary DRT (Cedar Model)"]
    Contract --> P5["5. Vacuity & Mutation Twin Gate"]
    Contract --> P6["6. KLEE Symbolic Execution Bridge (osprey hunt)"]
    P1 --> Min["Minimal Executable Counterexample + *.test.osp Export"]
    P2 --> Min
    P3 --> Ledger["trusted.json Fuzz Evidence & CI Gate"]
    P4 --> Drift["Zero Drift (GC / ARC / Ownership / Wasm32 / ir_lean)"]
```

- **`[VERIFY-FALSIFY-PREPROOF]` Pre-proof fast falsification:** Runs precondition-derived PBT + shrinking (default `<= 50 ms` / 256 trials) before/parallel to SMT so false contracts fail instantly with concrete witnesses.
- **`[VERIFY-FALSIFY-GENERATORS]` Automatic `@requires`-derived generators:** Combines mandatory corner-case bias (`0`, `±1`, `Int64.MIN/MAX`, `±0.0`, `NaN`, `±Inf`, empty/singleton collections, embedded-`\0` strings), QuickChick narrowing ([Lampropoulos et al. POPL 2018](https://doi.org/10.1145/3158133)), and DART/SMT model seeding ([Godefroid et al. PLDI 2005](https://doi.org/10.1145/1065010.1065036))—eliminating manual generator boilerplate ([Goldstein et al. ICSE 2024](https://doi.org/10.1145/3597503.3639581)).
- **`[VERIFY-FALSIFY-SHRINK]` Zero-boilerplate internal shrinking:** Generators consume an abstract finite choice byte-stream reduced lexicographically ([MacIver & Donaldson ECOOP 2020](https://doi.org/10.4230/LIPIcs.ECOOP.2020.13)), preserving `@requires` automatically with zero hand-written shrinkers.
- **`[VERIFY-FALSIFY-COVERAGE]` Coverage-guided semantic fuzzing (`osprey fuzz`):** Edge-coverage feedback + AFLFast schedules mutate choice streams directly (FuzzChick [OOPSLA 2019](https://doi.org/10.1145/3360607) / Zest [ISSTA 2019](https://doi.org/10.1145/3293882.3330576)), keeping 100% precondition validity while reaching deep paths; also exposed standalone as `@osprey/prop` for plain `hm` modules.
- **`[VERIFY-FALSIFY-TRUSTED-FFI]` Continuous `trusted.json` FFI fuzzing:** Every `extern` assumption automatically generates a `@requires`→generator / `@ensures`→oracle fuzz harness executed under ASan/UBSan/TSan across CI; un-fuzzed entries fail `osprey verify audit`.
- **`[VERIFY-FALSIFY-DIFFERENTIAL]` 5-oracle semantic differential fuzzing (`osprey verify diff-fuzz`):** Evaluates random contract-valid programs across (1) kernel evaluator / Lean 4 oracle, (2) native GC, (3) native ARC, (4) native Ownership, and (5) Wasm32 + `ir_lean` `LlvmSubset` ([Cutler et al. OOPSLA 2024](https://doi.org/10.1145/3649835)); any output, `ArithFault`, effect-trace, or `0 live objects` divergence is a P0 bug.
- **`[VERIFY-FALSIFY-VACUITY]` Vacuity & mutation gating:** Every `@requires` must exhibit at least one concrete witness; every verified benchmark enforces single-edit mutation twins (`[VERIFY-MUTATION]`, [Jia & Harman IEEE TSE 2011](https://doi.org/10.1109/TSE.2010.62)).
- **`[VERIFY-FALSIFY-SYMEX]` Unified KLEE symbolic execution bridge:** Synthesizes `[SYMEX-HARNESS-TYPED]` KLEE harnesses (`klee_assume(@requires)` → call → `klee_assert(@ensures)`) for `osprey hunt` ([SymbolicExecution.md](../tooling/SymbolicExecution.md)) over C-interop and `hm` boundaries.
- **`[VERIFY-FALSIFY-VERIFIER]` Verifier self-fuzzing:** Grammar and mutational fuzzing (Storm [ESEC/FSE 2020](https://doi.org/10.1145/3368089.3409763) / Csmith [PLDI 2011](https://doi.org/10.1145/1993316.1993532)) tests the embedder, Omega certifier, LRAT checker, Alethe reconstructor, and kernel against Lean 4 (`[PROOF-ORACLE]`) and `tests/proof/adversarial/`.

## 12. Trusted Computing Base, Provenance Ledger, and Auditing [VERIFY-TCB]

Whole-program facts that obligations may cite (call graph, flow from network input to foreign code) come from the certified Datalog fact layer, [0059-CertifiedDatalogFacts.md](0059-CertifiedDatalogFacts.md) (`[VERIFY-DATALOG]`): a fact enters a proof only with its kernel-checked certificate.

- **`[VERIFY-TCB-LEDGER]` Machine-verifiable `trusted.json`:** Every verified package emits `trusted.json` (wire/storage models declared in [typeDiagram](https://typediagram.dev/docs/language-reference.html) alongside Protocol v3) recording `kernel_digest`, `obligations_proved`, `obligations_assumed_in_user_code` (always `0`), `ir_lean_verified_functions`, and each `extern` symbol's contract, `fuzz_runs`, `fuzz_branch_coverage_pct`, `fuzz_failures`, and sanitizers (`asan`/`ubsan`/`tsan`).
- **`[VERIFY-TCB-AUDIT]` Audit gate (`osprey verify audit`):** Fails CI on any obligation lacking a kernel receipt, any undeclared/stale/un-fuzzed `extern` contract, any non-verified handler for a contracted effect, or any drop in `formal_verification` in `coverage-thresholds.json` ([PROOF-GUARD-RATCHET]).
- **`[VERIFY-TCB-LIMITS]` Explicit honesty contract:** Proofs cover only stated contracts (speed, UI, and unstated requirements still need tests); unproved lowering/C-runtime paths remain in the TCB until `[IR-LEAN]` covers them and are reported transparently; `trusted.json` `extern` entries are assumptions, never labeled "mathematically proved."

## 13. Diagnostics, Counterexamples, and Editor Integration [VERIFY-DIAGNOSTICS]

- **`[VERIFY-DIAGNOSTICS-FORMAT]` Uniform plain-English diagnostics:** Short, concrete symbol names, remediation first, non-disruptive `[AI: ...]` footer across all flavors:
  > `Function 'clamp' violates '@ensures lo <= result && result <= hi' when x = 5, lo = 3, hi = 1 (precondition 'lo <= hi' was not established at caller 'normalize' line 18). Add 'if lo <= hi' before calling 'clamp' or require 'lo <= hi' on 'normalize'. [AI: obligation=callsite.requires target=limits.clamp goal=(lo <= hi) counterexample={x:5,lo:3,hi:1} witness_source=pbt_shrunk]`
- **`[VERIFY-DIAGNOSTICS-COUNTEREXAMPLE]` Confirmed shrunk witnesses:** Every PBT or SMT `sat` witness is replayed concretely to filter spurious solver models (unconfirmed models are labeled `unverified solver model — may indicate missing lemma or opaque unfolding`), minimized via internal shrinking, formatted in native Osprey syntax, and exportable to `*.test.osp`.
- **`[VERIFY-DIAGNOSTICS-LSP]` Multi-flavor LSP:** `osprey-lsp` ([0020-LanguageServerAndEditors.md](../tooling/0020-LanguageServerAndEditors.md)) surfaces diagnostics, proof-status gutters, `osprey verify profile` hover cards, and quick fixes ("Export counterexample test", "Add `@decreases`", "Insert `@reveal`") identically for Default, ML, Python, and TypeScript.

## 14. Scholarly References [VERIFY-REFERENCES]

**Program Logics & Contracts:**
[1] R. W. Floyd, "Assigning Meanings to Programs," *PSAPM* 19:19–32, AMS, 1967, [DOI](https://doi.org/10.1090/psapm/019/0235771).
[2] C. A. R. Hoare, "An Axiomatic Basis for Computer Programming," *CACM* 12(10):576–580, 1969, [DOI](https://doi.org/10.1145/363235.363259).
[3] E. W. Dijkstra, "Notes on Structured Programming," EWD249, 1970, [PDF](https://www.cs.utexas.edu/~EWD/ewd02xx/EWD249.PDF).
[4] E. W. Dijkstra, "Guarded Commands, Nondeterminacy and Formal Derivation of Programs," *CACM* 18(8):453–457, 1975, [DOI](https://doi.org/10.1145/360933.360975).
[5] B. Meyer, "Applying 'Design by Contract'," *IEEE Computer* 25(10):40–51, 1992, [DOI](https://doi.org/10.1109/2.161279).

**Auto-Active Verifiers, Dafny, Verus & Stability:**
[6] M. Barnett, K. R. M. Leino, W. Schulte, "The Spec# Programming System," *CASSIS 2004*, LNCS 3362:49–69, [DOI](https://doi.org/10.1007/978-3-540-30569-9_3).
[7] I. T. Kassios, "Dynamic Frames," *FM 2006*, LNCS 4085:268–283, [DOI](https://doi.org/10.1007/11813099_18).
[8] K. R. M. Leino, "Dafny: An Automatic Program Verifier for Functional Correctness," *LPAR-16*, LNCS 6355:348–370, 2010, [DOI](https://doi.org/10.1007/978-3-642-17511-4_20).
[9] K. R. M. Leino, M. Moskal, "Usable Auto-Active Verification," *UV10*, 2010, [Archive](http://fm.csl.sri.com/UV10/).
[10] K. R. M. Leino, *Program Proofs*, MIT Press, 2023, ISBN 978-0-262-54623-2, [Site](https://program-proofs.com/).
[11] K. R. M. Leino, C. Pit-Claudel, "Trigger Selection Strategies to Stabilize Program Verifiers," *CAV 2016*, LNCS 9779:361–381, [DOI](https://doi.org/10.1007/978-3-319-41528-4_20).
[12] J.-C. Filliâtre, A. Paskevich, "Why3 — Where Programs Meet Provers," *ESOP 2013*, LNCS 7792:125–128, [DOI](https://doi.org/10.1007/978-3-642-37036-6_8).
[13] V. Astrauskas, P. Müller, F. Poli, A. J. Summers, "Leveraging Rust Types for Modular Specification and Verification" (Prusti), *OOPSLA 2019*, [DOI](https://doi.org/10.1145/3360573).
[14] J. Hamza, N. Voirol, V. Kunčak, "System FR: Formalized Foundations for the Stainless Verifier," *OOPSLA 2019*, [DOI](https://doi.org/10.1145/3360592).
[15] S. Ho, J. Protzenko, "Aeneas: Rust Verification by Functional Translation," *ICFP 2022*, [DOI](https://doi.org/10.1145/3547647).
[16] X. Denis, J.-H. Jourdan, C. Marché, "Creusot: A Foundry for the Deductive Verification of Rust Programs," *ICFEM 2022*, LNCS 13478:90–105, [DOI](https://doi.org/10.1007/978-3-031-17244-1_6).
[17] N. Lehmann, A. Geller, N. Vazou, R. Jhala, "Flux: Liquid Types for Rust," *PLDI 2023*, [DOI](https://doi.org/10.1145/3591283).
[18] A. Lattuada et al., "Verus: Verifying Rust Programs using Linear Ghost Types," *PACMPL* 7(OOPSLA1):286–315, 2023, [DOI](https://doi.org/10.1145/3586037).
[19] A. Lattuada et al., "Verus: A Practical Foundation for Systems Verification," *SOSP 2024*, [DOI](https://doi.org/10.1145/3694715.3695952).
[20] Y. Zhou et al., "Mariposa: Measuring SMT Instability in Automated Program Verification," *FMCAD 2023*, pp. 178–188, [DOI](https://doi.org/10.34727/2023/isbn.978-3-85448-060-0_26).

**Refinements, Effect Logics, Separation Logic & Verified Systems:**
[21] J. C. Reynolds, "Separation Logic," *LICS 2002*, pp. 55–74, [DOI](https://doi.org/10.1109/LICS.2002.1029817).
[22] P. M. Rondon, M. Kawaguchi, R. Jhala, "Liquid Types," *PLDI 2008*, pp. 159–169, [DOI](https://doi.org/10.1145/1375581.1375602).
[23] G. D. Plotkin, M. Pretnar, "A Logic for Algebraic Effects," *LICS 2008*, pp. 118–129, [DOI](https://doi.org/10.1109/LICS.2008.45).
[24] G. D. Plotkin, M. Pretnar, "Handlers of Algebraic Effects," *ESOP 2009*, LNCS 5502:80–94, [DOI](https://doi.org/10.1007/978-3-642-00590-9_7).
[25] X. Leroy, "Formal Verification of a Realistic Compiler" (CompCert), *CACM* 52(7):107–115, 2009, [DOI](https://doi.org/10.1145/1538788.1538814).
[26] G. Klein et al., "seL4: Formal Verification of an OS Kernel," *SOSP 2009*, pp. 207–220, [DOI](https://doi.org/10.1145/1629575.1629596).
[27] N. Vazou et al., "Refinement Types for Haskell," *ICFP 2014*, pp. 269–282, [DOI](https://doi.org/10.1145/2628136.2628161).
[28] C. Hawblitzel et al., "IronFleet: Proving Practical Distributed Systems Correct," *SOSP 2015*, pp. 1–17, [DOI](https://doi.org/10.1145/2815400.2815428).
[29] N. Swamy et al., "Dependent Types and Multi-Monadic Effects in F\*," *POPL 2016*, pp. 256–270, [DOI](https://doi.org/10.1145/2914770.2837655).
[30] N. Vazou et al., "Refinement Reflection: Complete Verification with SMT," *POPL 2018*, [DOI](https://doi.org/10.1145/3158141).
[31] R. Jung et al., "Iris from the Ground Up," *JFP* 28:e20, 2018, [DOI](https://doi.org/10.1017/S0956796818000151).
[32] K. Maillard et al., "Dijkstra Monads for All," *ICFP 2019*, [DOI](https://doi.org/10.1145/3341708).
[33] L.-y. Xia et al., "Interaction Trees," *POPL 2020*, [DOI](https://doi.org/10.1145/3371119).
[34] D. O. Kidney, Z. Yang, N. Wu, "Algebraic Effects Meet Hoare Logic in Cubical Agda," *POPL 2024*, [DOI](https://doi.org/10.1145/3632898).
[35] D. Foo, Y. Song, W.-N. Chin, "Specification and Verification for Unrestricted Algebraic Effects and Handling," *ICFP 2024*, [DOI](https://doi.org/10.1145/3674656).

**Kernels, Decision Procedures, SMT & Proof Reconstruction:**
[36] D. C. Cooper, "Theorem Proving in Arithmetic without Multiplication," *Machine Intelligence 7*, pp. 91–99, Edinburgh Univ. Press, 1972.
[37] W. Pugh, "A Practical Algorithm for Exact Array Dependence Analysis" (Omega test), *CACM* 35(8):102–114, 1992, [DOI](https://doi.org/10.1145/135226.135233).
[38] H. Barendregt, F. Wiedijk, "The Challenge of Computer Mathematics," *Phil. Trans. R. Soc. A* 363(1835):2351–2375, 2005, [DOI](https://doi.org/10.1098/rsta.2005.1650).
[39] L. de Moura, N. Bjørner, "Z3: An Efficient SMT Solver," *TACAS 2008*, LNCS 4963:337–340, [DOI](https://doi.org/10.1007/978-3-540-78800-3_24).
[40] S. Böhme, T. Weber, "Fast LCF-Style Proof Reconstruction for Z3," *ITP 2010*, LNCS 6172:179–194, [DOI](https://doi.org/10.1007/978-3-642-14052-5_14).
[41] L. Cruz-Filipe et al., "Efficient Certified RAT Verification" (LRAT), *CADE 26*, LNCS 10395:220–236, 2017, [DOI](https://doi.org/10.1007/978-3-319-63046-5_14).
[42] L. de Moura, S. Ullrich, "The Lean 4 Theorem Prover and Programming Language," *CADE 28*, LNCS 12699:625–635, 2021, [DOI](https://doi.org/10.1007/978-3-030-79876-5_37).
[43] H.-J. Schurr et al., "Alethe: Towards a Generic SMT Proof Format," *PxTP 2021*, EPTCS 336:49–54, [DOI](https://doi.org/10.4204/EPTCS.336.6).
[44] H.-J. Schurr, M. Fleury, M. Desharnais, "Reliable Reconstruction of Fine-Grained Proofs in a Proof Assistant," *CADE 28*, LNCS 12699:450–467, 2021, [DOI](https://doi.org/10.1007/978-3-030-79876-5_26).
[45] H. Barbosa et al., "cvc5: A Versatile and Industrial-Strength SMT Solver," *TACAS 2022*, LNCS 13243:415–442, [DOI](https://doi.org/10.1007/978-3-030-99524-9_24).
[46] B. Andreotti, H. Lachnitt, H. Barbosa, "Carcara: An Efficient Proof Checker and Elaborator for SMT Proofs in the Alethe Format," *TACAS 2023*, LNCS 13993:367–386, [DOI](https://doi.org/10.1007/978-3-031-30823-9_19).
[47] A. Mohamed et al., "Lean-SMT: An SMT Tactic for Discharging Proof Goals in Lean," *CAV 2025*, LNCS 15933, [DOI](https://doi.org/10.48550/arXiv.2505.15796).

**Fuzzing, PBT, Counterexamples, Differential & Mutation Testing:**
[48] W. M. McKeeman, "Differential Testing for Software," *Digital Technical Journal* 10(1):100–107, 1998, [Record](https://api.semanticscholar.org/CorpusID:14018070).
[49] K. Claessen, J. Hughes, "QuickCheck: A Lightweight Tool for Random Testing of Haskell Programs," *ICFP 2000*, pp. 268–279, [DOI](https://doi.org/10.1145/351240.351266).
[50] P. Godefroid, N. Klarlund, K. Sen, "DART: Directed Automated Random Testing," *PLDI 2005*, pp. 213–223, [DOI](https://doi.org/10.1145/1065010.1065036).
[51] C. Cadar, D. Dunbar, D. Engler, "KLEE," *OSDI 2008*, pp. 209–224, [ACM DL](https://dl.acm.org/doi/10.5555/1855741.1855756).
[52] J. C. Blanchette, T. Nipkow, "Nitpick," *ITP 2010*, LNCS 6172:131–146, [DOI](https://doi.org/10.1007/978-3-642-14052-5_11).
[53] Y. Jia, M. Harman, "An Analysis and Survey of the Development of Mutation Testing," *IEEE TSE* 37(5):649–678, 2011, [DOI](https://doi.org/10.1109/TSE.2010.62).
[54] X. Yang, Y. Chen, E. Eide, J. Regehr, "Finding and Understanding Bugs in C Compilers" (Csmith), *PLDI 2011*, pp. 283–294, [DOI](https://doi.org/10.1145/1993316.1993532).
[55] Z. Paraskevopoulou et al., "Foundational Property-Based Testing" (QuickChick), *ITP 2015*, LNCS 9236:325–343, [DOI](https://doi.org/10.1007/978-3-319-22102-1_22).
[56] M. Böhme, V.-T. Pham, A. Roychoudhury, "Coverage-based Greybox Fuzzing as Markov Chain" (AFLFast), *CCS 2016*, pp. 1032–1043, [DOI](https://doi.org/10.1145/2976749.2978428).
[57] E. L. Seidel, R. Jhala, W. Weimer, "Dynamic Witnesses for Static Type Errors," *ICFP 2016*, pp. 228–242, [DOI](https://doi.org/10.1145/2951913.2951915).
[58] L. Lampropoulos, Z. Paraskevopoulou, B. C. Pierce, "Generating Good Generators for Inductive Relations," *POPL 2018*, [DOI](https://doi.org/10.1145/3158133).
[59] L. Lampropoulos, M. Hicks, B. C. Pierce, "Coverage-Guided, Property-Based Testing" (FuzzChick), *OOPSLA 2019*, [DOI](https://doi.org/10.1145/3360607).
[60] D. R. MacIver, Z. Hatfield-Dodds et al., "Hypothesis," *JOSS* 4(43):1891, 2019, [DOI](https://doi.org/10.21105/joss.01891).
[61] R. Padhye et al., "Semantic Fuzzing with Zest," *ISSTA 2019*, pp. 329–340, [DOI](https://doi.org/10.1145/3293882.3330576).
[62] A. Fioraldi et al., "AFL++," *USENIX WOOT 20*, 2020, [Paper](https://www.usenix.org/conference/woot20/presentation/fioraldi).
[63] D. R. MacIver, A. F. Donaldson, "Test-Case Reduction via Test-Case Generation," *ECOOP 2020*, LIPIcs 166:13, [DOI](https://doi.org/10.4230/LIPIcs.ECOOP.2020.13).
[64] M. N. Mansur et al., "Detecting Critical Bugs in SMT Solvers Using Blackbox Mutational Fuzzing" (Storm), *ESEC/FSE 2020*, pp. 1276–1287, [DOI](https://doi.org/10.1145/3368089.3409763).
[65] A. Chakarov, A. Fedchin, Z. Rakamarić, N. Rungta, "Better Counterexamples for Dafny," *TACAS 2022*, LNCS 13243:404–411, [DOI](https://doi.org/10.1007/978-3-030-99524-9_23).
[66] A. Fedchin et al., "A Toolkit for Automated Testing of Dafny" (DTest), *NFM 2023*, LNCS 13903:397–413, [DOI](https://doi.org/10.1007/978-3-031-33170-1_24).
[67] J. W. Cutler et al., "Cedar: A New Language for Expressive, Fast, Safe, and Analyzable Authorization" (VGD & DRT), *OOPSLA 2024*, [DOI](https://doi.org/10.1145/3649835).
[68] H. Goldstein, J. W. Cutler, D. Dickstein, B. C. Pierce, A. Head, "Property-Based Testing in Practice," *ICSE 2024*, [DOI](https://doi.org/10.1145/3597503.3639581).
