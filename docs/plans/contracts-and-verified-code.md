# Contracts and verified code [VERIFY]

**Status:** normative target, not implemented. Delivery: phases below, each closed only by its acceptance evidence.

> **Stabilization override.** The user authorizes this work despite stabilization mode in AGENTS.md. Every other AGENTS.md rule still applies.

## Problem

Osprey has a Lean-compatible proof kernel, but it cannot verify an Osprey function the way Dafny can. Four pieces are missing:

1. **Contracts.** No way to attach `requires` / `ensures` to an Osprey function or effect operation.
2. **The link from code to logic.** Theorems sit beside code; nothing checks that the code is what the theorem is about ([spec 0049](0049-DependentTypesAndProofs.md#what-exists-today)).
3. **A surface that can state facts about programs.** `dependent` has no numbers, booleans, inductives or `match`.
4. **Proof production.** The kernel checks proof terms; nothing writes them automatically.

This spec closes all four, and adds contracts on effect operations so that swapping a handler can never break a caller.

## Goal

A programmer writes ordinary Osprey plus contract comments. The compiler either:

- accepts, with every contract proved by a **kernel-checked** term; or
- rejects, naming the contract, the failing case when one is known, and the fix.

There is no third outcome. An obligation that is not proved is a compile error, never a warning and never an assumption.

## Hard constraints

- `[VERIFY-DISCIPLINE]` Everything is a discipline package written in Osprey ([spec 0050](0050-TypeDisciplines.md)). Zero theory in `src/toolchain/crates/`; `discipline_purity.rs` stays green. No AST changes.
- `[VERIFY-COMMENTS]` Contracts are comment annotations, erased like `// @bound`. A file without a `types=` marker compiles byte-for-byte as before ([TYPES-DISCIPLINE-NO-HARM]).
- `[VERIFY-KERNEL-ONLY]` Only the shared kernel ([spec 0055](0055-ProofKernelAndLeanBridge.md)) accepts an obligation. Solvers, tactics, AI and decision procedures only *propose* terms. An unreconstructed solver answer is not a proof.
- `[VERIFY-NO-ESCAPE]` No `assume`, `sorry`, `admit`, `@trusted` or unchecked axiom in user code. The only trusted facts are contracts on host/FFI functions, and every one is listed in the build output and in a `trusted.json` ledger per package.
- `[VERIFY-REAL-SEMANTICS]` The logic models what Osprey actually does: `int` is 64-bit with the overflow behaviour of [spec 0037](0037-ArithmeticEffects.md), not mathematical ℤ. A proof that assumes unbounded integers about code that can overflow is a soundness bug.
- `[VERIFY-GENERATED]` The kernel definition of a function is generated from its canonical AST every build. Nobody writes it by hand, so it cannot drift from the code. An unsupported construct is a rejection naming the construct, never a skipped line.
- `[VERIFY-MUTATION]` Every accepted example has rejected twins that differ by one edit (wrong contract, wrong body, deleted case). CI fails if a twin is accepted.
- Repo rules hold: no panics, typed `Result`, GC + ARC + wasm32, files < 500 LOC, functions < 20 LOC, deslop headroom, proof coverage only ratchets up, tests written before code.

## Contract surface `[VERIFY-SURFACE]`

Annotations sit directly above a function or an effect operation:

```text
// @requires <predicate>
// @ensures <predicate>        (may mention `result`)
// @decreases <int expression> (required on every recursive function)
```

A **predicate** is a pure Osprey expression of type `bool` using: literals, parameters, `result`, `+ - * / %`, comparisons, `&& || !`, `if`, `match`, record fields, and calls to other functions in the same discipline that have no effects. Quantifiers are `forall x in lo..hi => p` and `exists x in lo..hi => p`. A predicate that performs an effect is rejected ([TYPES-DISCIPLINE-PRINCIPLES-PURE]).

Several `@requires` / `@ensures` lines conjoin. A function with no `@ensures` still gets two obligations: no arithmetic fault, and termination.

### Example: functions

```osprey
// osprey: types=contracts
namespace limits

// @requires lo <= hi
// @ensures lo <= result && result <= hi
fn clamp(x, lo, hi) = if x < lo { lo } else if x > hi { hi } else { x }

// @requires n >= 0 && n <= 1000000
// @ensures result >= n
// @decreases n
fn sumTo(n) = if n == 0 { 0 } else { n + sumTo(n - 1) }
```

`sumTo` is proved modularly: the recursive call may assume its own `@ensures` because its `@requires` holds for `n - 1` and `@decreases` falls. The upper bound on `n` is what lets the checker prove `+` never overflows.

### Example: effect operations `[VERIFY-EFFECTS]`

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
fn payOut(total) = perform Ledger.withdraw(total)

let live = handler Ledger { withdraw amount => amount }   // proved
let mock = handler Ledger { withdraw amount => amount + 1 } // rejected: may exceed amount
```

Rules:

- `[VERIFY-EFFECTS-CALLER]` Each `perform` must establish the operation's `@requires`, and may assume its `@ensures` afterwards. `payOut` is proved without knowing which handler runs.
- `[VERIFY-EFFECTS-HANDLER]` Every value arm may assume `@requires` of its parameters and must prove `@ensures` of its answer. A control arm proves `@ensures` of each `resume(v)` argument. An abort arm has no `@ensures` obligation.
- `[VERIFY-EFFECTS-ANYWHERE]` A handler for a contracted effect is checked wherever it is written, including in an `hm` module. Since the compiler cannot run theory, a contracted effect's export signature marks it contracted, and an `hm` module that installs a handler for it is rejected with: "Handlers for the contracted effect Ledger must be written in a module marked `types=contracts`. Move the handler or add the marker." Silent acceptance is forbidden.
- `[VERIFY-EFFECTS-STATE]` Phase 5: `// @invariant <predicate>` on a handler factory, over its captured cells, proved preserved by every arm (e.g. a clock that never goes backwards).

## Pipeline `[VERIFY-PIPELINE]`

For each module marked `types=contracts`:

1. **Read** contracts and the module's canonical AST (via the compiler's existing outline/signature output, as `bounded` does).
2. **Embed** each pure function as a kernel definition (shallow embedding: Osprey `fn` → kernel `def`, `match` → recursor/`casesOn`, records → structures, `int` → a bounded `Int64` model per [VERIFY-REAL-SEMANTICS]). Effectful functions embed with each `perform` replaced by a fresh value constrained by the operation's `@ensures`.
3. **Generate obligations** as kernel propositions, one per contract, per call site `@requires`, per arithmetic operation that can fault, per recursive call (`@decreases`), and per handler arm.
4. **Prove** each obligation with the proof producers below, in order, stopping at the first kernel-accepted term.
5. **Check** every term in the kernel from the module's environment.
6. **Erase** annotations, rewrite the marker to `hm`, return the HM signature (as `bounded` does). Proof terms never reach codegen.
7. **Report** in AGENTS.md diagnostic format. On failure, include a counterexample when a producer found one: "clamp(5, 3, 1) breaks `lo <= hi`… [AI: obligation, goal, hypotheses]".

## Proof producers `[VERIFY-PROVERS]`

Producers are tried in this order. Each must emit a kernel term; none is trusted.

1. **Evaluation (`rfl`/`decide`)** for closed goals.
2. **Linear integer arithmetic** (an Omega/Cooper-style procedure written in Osprey) emitting kernel terms. Covers most bounds, indexes and overflow obligations.
3. **Simplifier + case split** on `if` / `match`, then retry 1–2.
4. **Induction** using `@decreases` for recursive functions.
5. **Hammer** (Z3/cvc5 via the Milestone 2 adapters of the [proof plan](../../plans/proof-kernel-lean-bridge-and-mathlib.md#milestone-2-author-proofs-from-lean-source-tactics-and-search-proof-source-stages-proof-completion-automation)) with reconstruction into kernel terms. Also used to find counterexamples for diagnostics.
6. **User or AI proof**: `// @proof <name> from <file.lean>` naming a theorem whose *statement* must be identical to the generated obligation. The checker compares statements structurally; a mismatched statement is a rejection, so an AI cannot prove an easier theorem instead.

Producers 1–4 are the v1 target; 5–6 come in Phase 4.

## Phases and acceptance

Each phase is done only when its acceptance runs green in CI under GC, ARC and wasm32.

### Phase 1: interval effect contracts in `@osprey/bounded`

The quick win, with no new prover. `// @requires <param> in lo..hi` and `// @ensures result in lo..hi` on effect operations, checked with `bounded`'s existing interval arithmetic under the caller/handler rules above. Unknown → reject. Reuse `intervals.ospml`; no duplicated logic. Prove the interval hull rules for `+ - *` and subset checks sound in Lean, check them with the kernel and add them to the proof-coverage floor.

**Acceptance:** `src/osprey/examples/disciplines/bounded_effects_roundtrip/` with accepted cases (caller, handler, `handle` block, ensured value feeding a `@bound` parameter) and rejected twins (requires violated, requires unknown, ensures violated in `handler`, in `handle`, bad `resume` value). README, spec 0050 and spec 0017 (`[EFFECTS-CONTRACTS]`) updated.

### Phase 2: a `dependent` surface that can talk about programs

Depends on [Milestone 1](../../plans/proof-kernel-lean-bridge-and-mathlib.md#milestone-1-complete-the-reference-kernel-proof-completion-kernel). Add `Bool`, `Nat`, `Int`, a bounded `Int64` model with Osprey's overflow semantics, structures, inductives and `match` to the `dependent` surface.

**Acceptance:** kernel-checked lemmas for `Int64` add/sub/mul overflow conditions matching the compiled runtime on 10,000 random inputs per operation (differential test against the real binary).

### Phase 3: the `contracts` discipline, with code linked to logic

New package `@osprey/contracts`: steps 1–3 and 5–7 of the pipeline, with producers 1–4. Function contracts only.

**Acceptance:**
- `clamp` and `sumTo` above are accepted; their twins (`result <= hi` changed to `result < hi`; `n - 1` changed to `n`; upper bound removed so overflow is possible; `@decreases` removed) are rejected with the right diagnostic.
- Changing a function body without changing its contract re-runs its proof (cache keyed on body hash).
- `grep` finds no hand-written kernel definition of any user function.

### Phase 4: automation and outside proofs

Producers 5–6. Counterexamples in diagnostics.

**Acceptance:** a corpus of 50 small verified functions (bounds, search, sorting, sums, parsers) where ≥ 90% prove with no `@proof`; every hammer result is a reconstructed kernel term; an `@proof` whose statement differs from the obligation by one token is rejected.

### Phase 5: full effect contracts

`[VERIFY-EFFECTS]` in `contracts`: value-dependent contracts (`Random.between(lo, hi)` ensures `lo <= result && result <= hi`), `[VERIFY-EFFECTS-ANYWHERE]`, and `@invariant` on handler state.

**Acceptance:** a two-handler example (production + test) for a contracted `Clock` and `Ledger`. The test handler that returns a negative time or over-withdraws is rejected. A handler in an `hm` module for a contracted effect is rejected. One application mixes `hm`, `bounded` and `contracts` modules and gives identical output on all three backends.

## What this does not claim

- A proof covers only what its contracts say. Speed, UI and unstated behaviour still need tests.
- Codegen and the C runtime are trusted until the [IR-to-Lean](../../plans/proof-kernel-lean-bridge-and-mathlib.md#proofs-about-the-compilers-output-ir-lean) work covers them. Diagnostics and docs must say so.
- `trusted.json` entries (host/FFI contracts) are assumptions, shown as such.

## References

- Leino. "Dafny: An automatic program verifier for functional correctness." LPAR 2010.
- Swamy et al. "Dependent types and multi-monadic effects in F*." POPL 2016.
- Rondon, Kawaguchi and Jhala. "Liquid types." PLDI 2008.
- Ho and Protzenko. "Aeneas: Rust verification by functional translation." ICFP 2022.
- Pugh. "The Omega test." CACM 1992.
- Böhme and Weber. "Fast LCF-style proof reconstruction for Z3." ITP 2010.