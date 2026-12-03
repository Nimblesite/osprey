# Formal verification audit: holes found

Adversarial audit of the branch `formal-verification-maxxing` against the claims in [formal-verification-maxxing.md](formal-verification-maxxing.md). Findings are tagged HIGH/MED/LOW; SUSPECTED marks an unreproduced one. Lean proofs audited by one reviewer, gates and CI by another; clean controls are listed with the holes.

# Part 1: Lean proofs


# Step 1 — Vacuity (hunt item 1)

## V1 — `Safe (view next.mem)` conjunct of `run_follows_ledger` is vacuous
- **Where:** src/toolchain/benchmarks/proof/tools/LlvmSubset/Ledger.lean:213-221 (`run_follows_ledger`), :204-212 (doc comment); Memory.lean:37-40 (`view`); OwnershipLedger.lean:20-24 (`Valid`), :15-16 (`dead`, `owned`), :98 (`Safe`).
- **Claimed:** docs/reports/formal-verification-maxxing.md §2: "proved ... so **`LlvmSubset.run_follows_ledger`** holds for all `--memory=arc` programs too". Theorem comment: "So every allocation it reached is in a valid ledger state, live with exactly one owner or dead; nothing was freed twice and nothing was read or written after its free."
- **Why it is a hole:** `view m b = if blk.live then owned b else dead` and both `owned o` and `dead` are `Valid` *by definition*. Hence `Safe (view m)` holds for **every** memory `m` with no hypothesis at all — including memories whose log frees a block twice and reads after the free. The conjunct carries zero information about the run. "live with exactly one owner or dead" is a tautology of the `view` function, not a property the proof establishes. The "nothing was freed twice / no UAF" sentence is only true of `.ok` runs because the interpreter *refuses* such steps (faults), see V3.
- **Evidence:** SCRATCH/Vacuity1.lean compiles (`lake env lean`, exit 0): `theorem view_always_safe (m : Mem) : OwnershipLedger.Safe (view m)` with no hypotheses, `#print axioms` = [propext, Quot.sound] (no sorry); `example : Safe (view ugly.mem)` for `uggy` whose log is `[read 0, free 0, free 0, alloc 0]`.
- **Severity:** MED (overclaim, not unsoundness). **Confidence:** HIGH (machine-checked).

## V2 — The IR-level "ownership ledger" degenerates to a per-block live flag; borrow/move/loans are never used
- **Where:** Memory.lean:37-40 (`view`: every live block is `owned b`, owner slot = block index), :114 (`St.allocated` logs `.alloc b`), :128 (`touch` logs `.read b`), :137 (`setRc` logs `.read b`), :146 (`killBlk` logs `.free b`).
- **Evidence:** `grep -n "\.borrow\|\.move\|\.endBorrow\|loans" LlvmSubset/*.lean` → only Force.lean:69-75 (generic `forceAction` over all constructors). Never logged by the interpreter. PoC (Vacuity1.lean): `Valid (view m b) ↔ blk.live = true ∨ blk.live = false`.
- **Why it is a hole:** the remaining conjunct `Good next` ("the log is an accepted ledger path") says: every `.read`/`.free` was logged while the block was live and every `.alloc` while dead — which is exactly the `if blk.live then … else .error` guard the interpreter runs before logging. Ledger `step` guard and interpreter guard are the same predicate, so the invariant is maintained by construction (near-circular, feeds hunt item 4). All of OwnershipLedger.lean's loan/lender/borrower machinery (lines 28-56, 140-399) is dead weight for the IR proofs: the IR-level proofs say nothing about ARC borrow discipline.
- **Severity:** MED. **Confidence:** HIGH.

## V3 — `run_follows_ledger` rejects no program; the per-program "*Ledger" theorems are one-line instances that cannot fail
- **Where:** Ledger.lean:213-221 hypothesis `ran : runFn m fuel index args s = .ok (v, next)`. Instances: EmittedArcCodegen.lean:57-61, 96-100, 139-143; EmittedBoundsAndPhi.lean:64-65, 101-102; EmittedSafetyChecks.lean:56-57, 73-74 (+1).
- **Why it is a hole:** a program that double-frees or uses-after-free returns `.error .doubleFree`/`.useAfterFree` in the model, so `ran` is false and the theorem holds vacuously — "holds for all `--memory=arc` programs" is trivially true of *every* module, including the `double-release`/`uaf-else-branch` mutants. The theorem cannot distinguish correct from broken IR; all content is in the concrete theorems that pin `.ok` + rc. The 8 "*Ledger" theorems the report counts are `run_follows_ledger module fuel index _ …` applied to a concrete module: universally true for any module, so they are unfalsifiable by construction (SUSPECTED: gate scripts' mutants are killed only by the concrete theorems — verifying next).
- **Severity:** MED. **Confidence:** HIGH for the logic; SUSPECTED for the gate claim.


### V3 confirmed
- scripts/proof/arc-codegen-ir-lean.sh:48 only *replays* the three `*Ledger` theorems; :79-82 every mutant is rejected at `compiledArcFoeName` (the concrete theorem). No gate ever tries to break a `*Ledger` theorem — by V3 it cannot. Confidence now HIGH.


# Step 2 — Model fidelity: ArcAnalysis.lean vs arc/borrows.rs (hunt item 2a)

(Audited the committed HEAD 6a5932408 version the report describes. NOTE: the working tree carries an *uncommitted* rewrite of ArcAnalysis.lean — 197 lines, +193/−139, modified during this audit — whose borrow half is unchanged in substance; its phi half renamed/replaced the report's theorems.)

## F1 — The four "borrow exclusion" theorems restate two definitions; the safety invariant is only ever a hypothesis
- **Where:** src/toolchain/benchmarks/proof/tools/ArcAnalysis.lean:26-28 (`canLend`), :36-38 (`BorrowSafe`), :41-52 (`rebound_never_lends`, `dead_never_lends`), :57-67 (`rebound_has_no_borrower`, `borrow_read_is_live`).
- **Claimed:** report §3F "ARC borrow & phi-join analysis (models arc/{borrows,phi}.rs) … Proves 8 theorems, ALL axioms: none: rebound_never_lends, dead_never_lends, rebound_has_no_borrower, borrow_read_is_live…"; header: "mut/rebound bindings never lend, and a lender cannot be dropped while a borrower is active."
- **Why it is a hole:** (a) `canLend` is *defined* as the one-case match returning true only for `.owned false true`; `rebound_never_lends`/`dead_never_lends` are `unfold canLend; rw [h]` — definitional. The gate's own mutant proves it: scripts/proof/compiler-passes.sh:39,50-54 `mut-lend` is a `sed` on the *Lean definition* (`.owned false true` → `.owned _ true`), so the "mutation test" only shows the theorem is its own definition. (b) `rebound_has_no_borrower`/`borrow_read_is_live` take `safe : BorrowSafe env` — and `BorrowSafe` *is* the sentence "every live borrower points to a live, immutable owner", i.e. the claimed property. `git grep BorrowSafe HEAD`: occurrences are only the def (:36) and the two hypotheses (:57, :66). It is never proven of any environment: there is no syntax, no pass, no transition relation, no statement "for every program the analysis output satisfies BorrowSafe". "A lender cannot be dropped while a borrower is active" is assumed, not established.
- **Severity:** HIGH. **Confidence:** HIGH.

## F2 — `canLend` omits most of borrows.rs's exclusion logic, so even the definitional theorems say nothing about the real predicate
- **Where (Rust):** src/toolchain/crates/osprey-codegen/src/arc/borrows.rs.
  - :160-165 `replaceable(name)` = `rebound.contains(name) || cell_vars.contains(name) || cell_slots.contains_key(name) || module_globals.contains_key(name)`. Lean has only `rebound` + `live`: cell vars, cell slots and module globals are absent.
  - :118-120 `lend = ownership.on && !holds_temporaries(cg) && borrow_from(...)`; :154-158 `holds_temporaries` (statement-kind frame with empty frame → nothing may be lent). Absent from Lean (no frames/scopes).
  - :124-149 `borrow_from`: lenders = ALL free identifiers of `source` + `closure::reach` captures, filtered to existing bindings; if ANY is replaceable the whole borrow is abandoned (nothing recorded) and the caller falls back to owning a retain. Lean `Binding.borrowed` carries ONE `lender : Nat`; no sets, no reach, no fallback theorem.
  - :167-184 `lenders_of`/`keep_lenders`: worklist transitive closure through chains of borrowers, which is what actually keeps lenders alive. No Lean theorem mentions it (OwnershipLedger.lean's header invokes "the transitive closure in arc/borrows.rs" but nothing models it).
  - :2 the pass is `--memory=ownership` only; the report calls it "ARC borrow analysis".
- **Severity:** HIGH. **Confidence:** HIGH.

## F3 — Report is stale vs the tree: uncommitted rewrite renames/replaces the phi theorems
- Working-tree ArcAnalysis.lean (uncommitted) drops `needsPromotion`/`anyFresh`/`all_fresh_zero_overhead`/`unpromoted_mixed_unbalanced`/`all_borrowed_stays_borrowed` for `gives`/`counts`/`promote`/`flag`/`contribution` + `owned_never_retained`, `promoted_join_balanced`, `unpromoted_join_retains_nothing`… and `compiler-passes.sh` already references a `drop-mark-gate` / `mark_gate_protects_outer` mutant not in HEAD. The report's "8 theorems" list and counts match neither state cleanly. **Severity:** MED (process/report accuracy). **Confidence:** HIGH that it is stale; SUSPECTED which version ships.


# Step 3 — Model fidelity: ArcAnalysis.lean phi half vs arc/phi.rs (hunt item 2b)

(HEAD moved during the audit: 6a5932408 → 2cabdc1ef "model exact phi.rs rules in ArcAnalysis", 21:04. report §3F now claims "models **exact** arc/{borrows,phi}.rs including borrowed_phi_arms, promote_phi_arm, move_phi_owners, take_phi_slots, and the mark gate", 11 theorems, 10 axioms: none. Audited 2cabdc1ef, 185 lines, 11 theorems. Borrow half unchanged → F1/F2 stand, and "exact" is now an explicit overclaim.)

## F4 — All 7 phi theorems are definitional unfoldings / Boolean algebra over unconstrained Bool fields
- **Where:** ArcAnalysis.lean:70-78 (`ArmValue`: `isReg isRodata managed armOwned canTakeField canGiveUp` — six opaque Bools), :80-106 (`isCounted`, `gives`, `shouldPromote`, `borrowedPhiArm`, `ownsAfterPromote`), theorems :119-185.
- **Evidence:** every proof is `unfold …; rw [h]; cases … <;> rfl` (:121-123, :129-131, :141-144, :152-160, :167-170, :176-179, :182-184). `ownsAfterPromote` := `armOwned || borrowedPhiArm` (:104), so `promoted_join_counted_arms_own` ("EVERY counted arm leaves promote_phi_arm owning a reference") is literally `true = true` after `rw [hprom, hcnt]`. Nothing is a reference count, a path, or a control-flow fact; the fields admit impossible combinations (e.g. `isRodata = true` with `armOwned = true`) and every theorem still holds.
- **Why it is a hole:** the Perceus join property (phi.rs:35-39 "every arm hands the join one reference … Outer owners … never consumed") is *encoded as a definition* (`ownsAfterPromote`), not derived from what `promote_phi_arm` emits.
- **Severity:** HIGH. **Confidence:** HIGH.

## F5 — `promote_phi_arm` and `move_phi_owners` are not modelled at all, though the report says they are
- **Where:** report line 76 vs ArcAnalysis.lean: grep `move_phi_owners\|promote_phi_arm\|movePhi\|promotePhiArm\|takePhiSlots` → only doc comments (:6, :103, :136-137); `grep "^def \|^structure\|^inductive"` lists no such definition.
- **Unmodelled Rust (phi.rs):** :40-61 `promote_phi_arm` — three effectful paths (`give_up` → `store i8* null` + `own`; `take_field` → `own`; else `second_owner_of` + `count_call` [= the osp_retain] + `own`); :82-113 `move_phi_owners` — `counted.is_empty()` → `mark_rodata`; precondition `managed(out) && owned` else `note_mixed; return`; `store i8* null` per taken slot; `own(out)`; `all_pure`/`mark_pure_scalar`. Only the `borrowed_phi_arms` Boolean (:88-102, a faithful transcription of phi.rs:10-33) and the per-entry `take_phi_slots` filter (:116, faithful to :146-148) exist in Lean.
- **Severity:** HIGH. **Confidence:** HIGH.

## F6 — The `mark`-gate and `arm_owned`/`take_phi_slots` link (the actual soundness argument) is absent; mutants are seds on the Lean file
- phi.rs:67-81: soundness of the gate is temporal/control-flow ("an entry below it existed before the arms … lives on EVERY path"; "Exactly one arm runs on any path, untaken arms never allocate"). Lean `mark_gate_protects_outer` (:167-170) is `ble mark e.index = false → takenByPhi = false` by `unfold; rw; rfl`; `FrameEntry.index` is an abstract Nat with no "index = frame position / captured before arms" model. In Rust `arm_owned = incoming_owners_match` (:153-166) scans the *same* frame entries that `take_phi_slots` (:141-151) moves — that identity is what makes the move consume exactly the owners it counted; in Lean `ArmValue.armOwned` and `FrameEntry` are unrelated structures (no lemma links them).
- scripts/proof/compiler-passes.sh:39 every mutant is `sed … "$tools/$mod.lean"` — i.e. the Lean model mutated against itself (:50-53 mut-lend, :55-58 drop-mark-gate, :60-63 ignore-gives, :67-75 EffectRows). "Mutation-tested" here means "the theorem depends on its own definition"; no Rust is ever run.
- **Severity:** MED. **Confidence:** HIGH.


# Step 4 — Model fidelity: EffectRows.lean vs effect_rows/{validate,handlers,solver}.rs (hunt item 2c)

(HEAD 2cabdc1ef; EffectRows.lean 182 lines, 8 theorems; report §3F: "models osprey-types/src/effect_rows/{validate,handlers,solver}.rs", 8 theorems, 4 axioms: none / 4 propext.)

## E1 — The model is a 5-constructor grammar over List.filter; none of the real analyzer is in it
- **Where:** EffectRows.lean:10-48. `Eff := Nat`, `Row := List Eff`, `discharge handled body := body.filter (fun e => !(mem e handled))`, `Expr` = pure | perform | seq | branch | handle, `required`, `entryValid e := (required e).isEmpty`.
- **Rust:** effect_rows/ is 44 files / ~10k lines; `Requirement` (effect_rows.rs:127-134) is `{effect: String, operation: String, arguments: Vec<String>, masked: u32}`. Handlers answer by (effect, operation): handlers.rs:124 `performed_effect == effect && performed_operation == operation`, summary.rs:156 `operations.contains(&r.operation)`. The Lean `Eff := Nat` cannot express "this handler answers operation A of effect E but not B", arguments, rows as sorted sets/unification (solver.rs, 509 lines), row variables/polymorphism (validate.rs:34 `POLYMORPHIC`), dynamic calls (validate.rs:35 `DYNAMIC`), calls/lambdas/resume/GPU/recursion.
- **Severity:** HIGH. **Confidence:** HIGH.

## E2 — `handle_discharges_body` is FALSE for the real analyzer: masks let a requirement pass its handler
- **Where:** EffectRows.lean:22-23 (`discharge` = unconditional filter), :126-131 `handle_discharges_body` ("Wrapping body in handle … eliminates every effect in handled").
- **Rust:** effect_rows.rs:131-134: "How many more activations answering this operation a `mask` still skips: **a handler discharges the requirement only at zero, and otherwise lets it pass with one fewer** ([EFFECTS-MASK])"; summary.rs:178-187 `discharged(answers)`: `0 => Some(r), handlers => r.passed(handlers)`; :189-200 `masked`. `grep -c mask EffectRows.lean` = 0.
- **Why it is a hole:** the one "soundness of handlers" theorem is the opposite of what the Rust does under `mask`, and nothing in the 8 theorems mentions masks, so the Lean result cannot be transferred to `handlers.rs`/solver. SUSPECTED consequence: a masked perform under its own handler is reported unhandled by the real analyzer while the Lean theorem says it is eliminated.
- **Severity:** HIGH. **Confidence:** HIGH (textual mismatch); MED that it produces a user-visible miscompile (not run).

## E3 — "Entry-point soundness" is `List.isEmpty` restated; `validate.rs` has three faults, Lean models one
- **Where:** EffectRows.lean:47-48 `entryValid`, :141-149 `entry_valid_no_unhandled` ("if entryValid e = true, then NO effect operation can escape unhandled").
- **Evidence:** PoC SCRATCH/EffectRowsAxioms.lean: `theorem list_version (r : Row) (h : r.isEmpty = true) : ∀ eff, mem eff r = false` with the identical proof — no `Expr`, no semantics. There is no operational semantics (no "perform reaches top level") so nothing connects `required` to runs. validate.rs:33-35 defines three entry faults: `UNHANDLED` (`required.is_empty()`), `POLYMORPHIC` (`parameter_uses`), `DYNAMIC` (`unresolved_dynamic_call`); an entry with an unresolved dynamic call is `entryValid` in Lean.
- `handle_arm_effects_escape` cites handlers.rs:85-86, which is about resolving arm *return values* in the outer env (`handler_arm_env`), not about a required-row union.
- **Severity:** MED. **Confidence:** HIGH.

## E4 — The file header's "ZERO axioms" claim is false; mutants are seds on the Lean file
- EffectRows.lean:6-7: "Every theorem is proved with ZERO axioms". `#print axioms` (PoC, compiled): `discharge_removes`, `discharge_subsumes`, `handle_discharges_body`, `entry_valid_handle_complete` depend on `[propext]`; the other 4 on none — matches the report, contradicts the header. compiler-passes.sh:39,67-75: `swallow-arms`/`leaky-discharge` are `sed` edits of EffectRows.lean (`union (discharge …) (required arms)` → `discharge handled (union …)`; `body.filter …` → `body`), so the mutant evidence is the Lean model checked against itself, never against handlers.rs/solver.rs.
- **Severity:** LOW (accuracy). **Confidence:** HIGH (machine-checked axioms).


# Step 5 — LlvmSubset semantics vs real LLVM (hunt item 3)

(HEAD 2cabdc1ef; Exec.lean 534 lines. PoC SCRATCH/LlvmSem1.lean compiles, exit 0 — every example holds by `rfl`, i.e. it is the model's definition unfolded.)

## L1 — `and`/`or`/`xor` FAULT on negative values; LLVM defines them
- **Where:** Exec.lean:160-163 `bitwise`: `| .ofNat x, .ofNat y => .ok (op x y : Nat) | _, _ => .error .unsupported`; used by `binary` :169-170 with fuel hard-coded to 64 (`natAnd 64`).
- **Evidence:** `binary .and 64 (.int (-1)) (.int 3) = .error .unsupported`, `binary .xor 64 (.int (-8)) (.int (-1)) = .error .unsupported`, `binary .or 32 (.int 0) (.int (-2)) = .error .unsupported` — all by `rfl`. LLVM: 3, 7, -2. Any IR that masks/xors a negative number (bit tricks, `xor -1` as NOT, alignment masks) does not run in the model; a "∀ a b : Int" theorem over such a function is vacuous for negative inputs (`ran` is `.error`). Also fuel is 64 regardless of `bits`: silently wrong for widths > 64 (`binary .and 128 …` truncates to the low 64 bits).
- **Severity:** MED (does not affect the audited programs if they never `and`/`xor` negatives — see grep below). **Confidence:** HIGH (machine-checked).

## L2 — `zext i1 %x to iN` is the identity
- **Where:** Exec.lean:37 `unsigned bits v := if bits = 1 then v else v % 2 ^ bits`; :132 `cast .zext`. Evidence: `cast .zext (.int 1) (.int 64) (.int 5) = .int 5`, `… (.int (-1)) = .int (-1)` by `rfl`. LLVM: 0/1. Reachable only if an i1 holds a non-{0,1} value: `storeAt`/`loadAt` (:87-107) never normalise, function parameters (`runFn … args`) are arbitrary Vals, `condBr` (:502) takes any non-zero/non-int as true (L4 below). Emitted IR stores icmp results (0/1), so SUSPECTED unreachable in the audited programs.
- **Severity:** LOW. **Confidence:** HIGH for the semantics, SUSPECTED for exploitability.

## L3 — Poison, undef and wrap flags (`nsw`/`nuw`) are not modelled at all
- `grep -n "nsw\|nuw\|poison\|undef" LlvmSubset/*.lean` → nothing relevant. `binary .shl 64 (.int 1) (.int 64) = .ok (.int 0)` by `rfl` (LLVM: poison). An `add nsw` that overflows silently wraps; a theorem about such a value says nothing about LLVM. (`ashr`/`lshr`/`sdiv`/`udiv`/`srem` are absent from `BinOp` → explicit `.unsupported`.)
- **Severity:** LOW–MED. **Confidence:** HIGH.

## L4 — `condBr` is lenient: anything not exactly `Val.int 0` is true
- Exec.lean:502. LLVM verifier requires i1; with L2 an i1 can carry 5/-1 in the model and both "is true" and "zext" disagree with LLVM. **Severity:** LOW. **Confidence:** HIGH.

## Clean controls (checked, not holes)
- Out-of-fuel is explicit: `runFn m 0 … = fault .fuel` (:522), `runBlocks … 0 … = fault .fuel` (:511); callee fuel strictly decreases (:531), so `.ok` runs are complete runs — no silent out-of-fuel value.
- `evalOvf` (:179-188) matches `llvm.s{add,sub,mul}.with.overflow` (wrapped value + flag); `intLt`/`intLe` (:14-26) are true signed comparisons; `smax` correct; `wrap` is exact two's complement for bits ≥ 1.
- UAF / double free / OOB / uninitialised loads are explicit faults (Memory.lean:122-163, Exec.lean:87-107).
- `switch` (:491-496) = exact `Val` match, first case wins, else default — fine for valid IR.


### L1 reachability check (SUSPECTED)
- The audited IR modules (`EmittedArcCodegenMod`, `EmittedSafetyMod`, …) are generated at gate time (scripts/proof/arc-codegen-ir-lean.sh:28, `$out/emitted/*Mod.lean`) and are not in the repo, so the IR cannot be inspected statically here. The `Emitted*.lean` files `import` them (EmittedArcCodegen.lean:12). Whether the clang -O2 runtime IR (memory_arc.c / memory_ownership.c) contains `and`/`or`/`xor` on negative values (which would make `run` fault `.unsupported` in the model and the per-theorem `.ok` hypotheses unprovable — i.e. the gate would catch it) is unverified. The fixtures themselves (results above) use no bitwise/shift operators at the Osprey level.

- memory_arc.c and memory_ownership.c each contain a bitwise/shift operator (grep count 1), so the clang -O2 runtime IR may exercise L1; unverified without generating the IR.

# Step 6 — Circular / self-referential specs (hunt item 4)

(HEAD moved again: 2042a765b 21:13. EmittedArcCodegen.lean read at that HEAD.)

## C1 — Codegen proofs run the ARC runtime through a hand-written Lean model; nothing links it to the compiled runtime the report verifies elsewhere
- **Where:** LlvmSubset/Exec.lean:340-364 `callExt`: `.osp_retain → retainVal`, `.osp_release`/`.osp_release_unique → releaseVal`, `.osp_ownership_free → freeVal`, `.osp_alloc*`, list externs — all Lean functions (:251-292). EmittedArcCodegen/Safety/BoundsAndPhi execute the compiler IR against these.
- **Evidence:** `grep -c "callExt\|retainVal\|releaseVal\|freeVal" EmittedArcRuntime.lean EmittedOwnershipRuntime.lean` → 0 and 0. No theorem of the form `runFn runtimeMod «osp_retain» [v] s ≡ callExt .osp_retain [v] s` exists anywhere, so the "Perceus ARC Runtime (memory_arc.c) compiled LLVM IR proof" (§3A/§3B) and the "Compiler --memory=arc Codegen" proof (§3C) never compose: §3C proves properties of calls to the prover's own `retainVal`/`releaseVal`, not to the C. The model has no saturation, immortal or parked states (`rc : Nat`, `setRc b (blk.rc + 1)`, :274) — exactly the behaviours §3A verifies are absent from the runtime the codegen proofs actually call. "Leaves ZERO leaked heap blocks once the caller releases the returned value" uses `releaseVal 12 result after` (EmittedArcCodegen.lean:43, :81, :121) — the same hand-written routine, not compiled IR.
- **Severity:** HIGH (structural: the end-to-end claim is not a theorem). **Confidence:** HIGH.

## C2 — "Freed / leaked" verdicts in the codegen proofs rest on the model's own layout-decoding rule
- Exec.lean:232-242 `children`: only `blk.layout % 256 = 1 ∨ = 5` owns children, taken from `maskWords 56 (blk.layout / 256)` (bit `i` → byte `8*i`). Seeds use layout ids 513 (= 2·256 + 1 → byte 8) and 1537 (= 6·256 + 1 → bytes 8, 16) (EmittedArcCodegen.lean:31-35). This mirrors the prover's reading of memory_arc.c:14 ("low 8 bits a…") / memory_arc_drop.h:33 ("kind/mask layout"), but the compiled drop walk is verified (§3A) only on its own hand-made seeds; no lemma says it agrees with `children`. If the kind byte or mask convention differs anywhere, every "freed/leaked" list in §3C–§3E describes the model's convention, not the runtime's. **Severity:** MED. **Confidence:** HIGH that the link is missing; SUSPECTED that they actually differ.

## C3 — Clean controls (not circular)
- The concrete per-program theorems are `kernel_rfl` equalities to a hard-coded expected state, e.g. `compiledArcFoeName : observeFoeName cells health = some (.ptr 0 0, [(true,1),(false,1),(false,1),(false,1)], some cells, [false,false,false,false])` (EmittedArcCodegen.lean:52-54): the expected value is written in the statement, not derived from the run; the drain list has exactly 4 entries so "zero leaks" is not vacuous. Caveat: "for ALL inputs" = arbitrary `cells` payload + `health` scalar over ONE fixed heap shape (`foeSeed`: 4 heap blocks, sizes 8/8/16/32, rc = 1).
- EmittedArcRuntime's refinement target `ArcLifetime.step` (ArcLifetime.lean:37-45) is a declarative transition table (`live/parked/immortal`, `reclaims`), not the C's own control flow. Acceptable.
- `osp_release_unique` modelled = `osp_release` matches memory_arc.c:57 (`tracked_drop(body)`).


# Step 7 — Axioms and escape hatches (hunt item 5)

## A1 — Clean: no escape hatches in the Lean sources
- `grep -cF` over tools/*.lean + LlvmSubset/*.lean: `sorry` 0, `native_decide` 0, `decide := true` 0, `unsafe` 0, `implemented_by` 0, `opaque` 0, `@[extern` 0, `partial def` 0, `admit`/`skipKernelTC`/`byAsSorry`/`ofReduceBool`/`trustCompiler` 0; the 2 "axiom" hits are doc comments (EffectRows.lean:6, EmittedArcCodegen.lean:148); lakefile.toml has no `leanOptions`/debug options; the only `set_option` is `maxRecDepth 32000 in` (EmittedArcCodegen.lean:127). Confidence HIGH.

## A2 — `kernel_rfl` is a clean custom elaborator (not a core tactic)
- LlvmSubset/Tactic.lean:9-14: `elab "kernel_rfl"` assigns `Eq.refl lhs` to an `a = b` goal and leaves the defeq check to the elaborator/kernel; no `ofReduceBool`, no heartbeat bypass. 70 uses in 8 files. PoC SCRATCH/KernelRflAxioms.lean: two `kernel_rfl` theorems (one runs `releaseVal`), `#print axioms` → none for both (see "A2 result"). Clean.

## A3 — Axiom footprints (PoC SCRATCH/Axioms.lean, compiled, exit 0)
- `LlvmSubset.run_follows_ledger`, `runFn_preserves`, `releaseVal_preserves`, `OwnershipLedger.step_preserves` → **[propext, Quot.sound]** (so every `*Ledger` theorem carries them — the gate says so honestly: arc-codegen-ir-lean.sh:48-52 replays the three `*Ledger` theorems with expected "propext, Quot.sound" and `compiledArcFoeNameOrder` with "none"; replay.sh:12-15 compares against what the Osprey kernel replay reports).
- ArcAnalysis: `ownership_refuses_unmovable_arm` → [propext, Quot.sound]; `rebound_has_no_borrower`, `mark_gate_protects_outer`, `promoted_join_counted_arms_own` → none — matches the report's "10 none, 1 propext, Quot.sound".
- ArcLifetime: `parked_is_absorbing` none; `alloc_balanced_release_reclaims_once` [propext] — matches.
- EffectRows: 4 × [propext] — contradicts the file header's "ZERO axioms" (E4), matches the report.

## A4 — Trust note (outside Lean, not a Lean hole)
- "axioms: <set>" in the gate output is printed by Osprey's own checkers (`check-batch.{gc,arc}`, `proof-batch-wasm.mjs`), i.e. the axiom accounting that the report headlines is done by the system under test; Lean's `#print axioms` is the independent oracle and agrees for every theorem compilable here. The `Emitted*` theorems could not be `#print axioms`-checked locally because their IR modules (`*Mod.lean`) are generated at gate time and absent from the repo — "axioms: none" for those is gate-attested only. SUSPECTED-free; LOW.


### A2 result (machine-checked)
- KernelRflAxioms.lean (exit 0): t1 `binary .add 64 (.int 7) (.int 5) = .ok (.int 12) := by kernel_rfl` → "does not depend on any axioms"; t2 (a `releaseVal` run ending in a killed block) → "does not depend on any axioms". Side observation: `MVarId.assign` performs no defeq check, so a WRONG expected state (first attempt had rc = 0; `killBlk` keeps rc) was accepted by the elaborator and rejected only by the kernel ("(kernel) declaration type mismatch") — i.e. `kernel_rfl` is sound exactly because Lean's kernel re-checks every declaration; it cannot smuggle a false theorem. Clean.

# Summary of holes (all evidence in SCRATCH report.md + PoCs Vacuity1.lean, EffectRowsAxioms.lean, LlvmSem1.lean, Axioms.lean, KernelRflAxioms.lean)
- HIGH: V1 Safe(view) vacuous; F1 borrow thms = defs, BorrowSafe only hypothesised; F2 canLend omits replaceable/holds_temporaries/multi-lender; F4 phi thms = unfold/rfl; F5 promote_phi_arm/move_phi_owners unmodelled despite "exact"; E1 EffectRows toy; E2 handle_discharges_body contradicts EFFECTS-MASK; C1 no bridge from callExt model to compiled runtime.
- MED: V2 ledger = live flag; V3 run_follows_ledger rejects no program, *Ledger thms unfalsifiable; F6 mark gate temporal argument absent, mutants sed Lean; E3 entry soundness = isEmpty; L1 bitwise faults on negatives; C2 children layout rule unlinked.
- LOW: F3 report stale vs tree; E4 header "ZERO axioms" false; L2 zext i1 identity; L3 poison/nsw unmodelled; L4 condBr lenient; A4 axiom accounting by Osprey checkers.
- Clean: no sorry/native_decide/unsafe/opaque; kernel_rfl sound-by-kernel; out-of-fuel explicit; evalOvf/intLt/smax correct; concrete kernel_rfl value specs are honest.

# Part 2: gates, CI wiring and the IR translator


## GATES-1: Emitted Lean staleness — no hole found
- **Files/lines:** `scripts/proof/ir-lean.sh:15,26-27,35-37`; `arc-ir-lean.sh:21-22,32-33,43-45`; `ownership-runtime-ir-lean.sh:18-20,29-30,40-42`; `arc-codegen-ir-lean.sh:18,27-28,38-40`; `safety-ir-lean.sh:18,27-28,38-40`; `bounds-phi-ir-lean.sh:18,27-28,38-40`.
- **Claim checked:** gates prove current compiler/clang output rather than a stale checked-in `Emitted*.lean` snapshot.
- **Evidence:** all six gates regenerate LLVM IR on every invocation (current Osprey `--llvm` output or current `cc -S -emit-llvm`), run `mlir-translate | mlir-opt`, then overwrite the generated Lean module under `target/proof/*/emitted`. `set -euo pipefail` is enabled. The generated `.olean` is rebuilt and put first on `LEAN_PATH` before compiling the checked-in theorem module and exporting its theorems. No checked-in `Emitted.lean`, `EmittedArc.lean`, `EmittedOwnRt.lean`, `EmittedArcCodegenMod.lean`, `EmittedSafetyMod.lean`, or `EmittedBoundsPhiMod.lean` exists; only theorem modules importing them are checked in.
- **Conclusion:** freshness is enforced by construction, so a separate fresh-output-vs-snapshot diff is not needed. Severity: N/A (control verified). Confidence: HIGH.

## GATES-2: compiler-pass mutants accept any Lean failure as kernel rejection
- **File/lines:** `scripts/proof/compiler-passes.sh:34-46` (especially 40-45).
- **Claim:** the script header says four broken mutants are "rejected by Lean's kernel" and each mutation is tied to a specific broken theorem.
- **Why it is a hole:** `reject_mutant` runs Lean with both stdout and stderr discarded, treats *every* nonzero exit as `REJECTED`, and never checks for `: error: (kernel)` or the intended theorem. A syntax error, missing import/declaration, malformed generated module, or other unrelated elaboration failure therefore makes the mutant gate green without exercising the claimed proof property.
- **Evidence:** the only positive assertion is `grep -qF "$mark"`, which checks that replacement text exists; the rejection branch is simply the `else` of `if ... lean ... > /dev/null 2>&1`. Unlike the IR gates, it never calls `kernel_rejected_at` (`scripts/proof/replay.sh:27-38`). All four compiler-pass mutants use this helper.
- **Severity:** HIGH. **Confidence:** HIGH (direct control-flow evidence; current mutants were not executed).

## GATES-2-CONTROL: 23 IR mutants have stronger rejection/no-op controls
- The six IR-Lean scripts account for 23 mutants. Their `awk` mutators require exactly one change or their `sed` mutators compare against the original, and every rejection calls `kernel_rejected_at` for each named theorem. That helper requires a kernel diagnostic whose source line lies within that theorem's declaration range. Thus the generic-any-nonzero hole above is specific to the four `compiler-passes.sh` mutants, not those 23 IR mutants.

## GATES-3: fiber mutant gate also treats any Lean error as rejection
- **File/lines:** `scripts/make/proof.mk:290-298`, invoked for four mutants at `scripts/make/proof.mk:304-307`.
- **Claim:** each edit breaks a stated fiber-lifetime/deadlock claim and the module "must fail to check"; surrounding target is presented as kernel verification.
- **Why it is a hole:** `kernel_rejects_mutant` discards all Lean output and succeeds after any nonzero Lean exit. It does not require a kernel error, a particular theorem, or even a mutation-specific diagnostic. An unrelated syntax/elaboration/import error prints `REJECTED` and leaves the gate green.
- **Evidence:** the macro is `if ... lake env lean ... > /dev/null 2>&1; then ... exit 1; fi` followed unconditionally by `@echo "REJECTED ..."`. The preceding grep only proves the mark exists. Four call sites use it: `FiberLifetime` leak/lost/early and `FiberDeadlock` wake.
- **Severity:** HIGH. **Confidence:** HIGH (direct make control-flow evidence).

## GATES-3-CONTROL: pipeline statuses and axiom checks
- All eight executable proof shell entry points audited set `set -euo pipefail`; `replay.sh` is a sourced helper. The MLIR and `llvm-extract | sed` pipelines therefore propagate a failing left-hand command despite `2>/dev/null`. The kernel-test `tail` recipe saves the compiler status before running `tail` (`scripts/make/proof.mk:23`). `proof-export.sh:77-78` uses `diff ... || true` only to show a diff and immediately calls `fail`, so it does not mask failure.
- `scripts/proof/replay.sh:12-15` anchors the complete `PASS <exact theorem> | axioms: ` prefix and compares the entire normalized axiom remainder with the expected set; it is not a loose grep and cannot be satisfied by a comment. `scripts/make/proof.mk:275-287` uses an exact full-string equality with `PASS ... | axioms: none`. No pipe/status/axiom-spoofing hole found in these paths. Confidence: HIGH.

## GATES-4: all seven emitted-IR proof gates are absent from CI
- **Files/lines:** `scripts/make/proof.mk:203,220-227`; `Makefile:54-75,153-166`; `.github/workflows/ci.yml:888-893`; `src/osprey/examples/proof/Makefile:41-44`; claims/context in `docs/reports/formal-verification-maxxing.md:46-73,84-96`.
- **Claim:** the listed `ir-lean`, ARC runtime/codegen, ownership runtime, checked arithmetic, bounds/phi and fiber-IR scripts are verification "gates" for current emitted code.
- **Why it is a hole:** none is reachable from `make ci` or any GitHub workflow. CI can be green when every emitted-IR property and every associated mutant is broken. The only exposed route is the manual `make -C src/osprey/examples/proof ir-lean` target.
- **Evidence:** `_test_proof_ci` includes `_test_compiler_proofs` but omits `_test_ir_lean_proofs`; root `ci` never invokes either proof aggregate. The workflow's final proof steps run only `make -j3 _test_proof_ci` and `make _check_fiber_proofs`. Repository-wide reference search finds `_test_ir_lean_proofs` only at its definition and the manual example Makefile, and finds no workflow invocation of any of the seven IR scripts or MLIR setup. Thus this is complete omission, not a dependency-tool skip.
- **Severity:** HIGH. **Confidence:** HIGH.

## GATES-4-CONTROL: reachable proof jobs do not silently skip missing Lean
- `_test_compiler_proofs` is a prerequisite of `_test_proof_ci` (`scripts/make/proof.mk:203,214-215`), and `_check_fiber_proofs` runs as a separate workflow step (`.github/workflows/ci.yml:890-893`). `test-proof` installs the pinned Lean toolchain and fails on nonzero commands. The IR scripts likewise have no missing-MLIR success path: their fallback executable path is used and the command fails under `set -euo pipefail`. Their CI problem is non-invocation, rather than skip-equals-green.

## GATES-5: arithmetic translation erases LLVM poison and assigns defined wrapping results
- **Files/lines:** `src/osprey/examples/proof/ir_lean/src/ops.py:20,155-158,202-205`; `src/toolchain/benchmarks/proof/tools/LlvmSubset/Exec.lean:29-35,165-176`.
- **Claim:** `ir_lean` translates LLVM-dialect operations to the `LlvmSubset` semantics used for emitted-code proofs.
- **Why it is a hole:** every `llvm.add/sub/mul/shl` is routed solely by operation name to `.bin`; the translator never reads `nsw`, `nuw` or any overflow-flag property. `LlvmSubset.binary` always returns a wrapped integer. Real LLVM produces poison on flagged signed/unsigned overflow, so the Lean model can prove a defined result for a program that has no such defined behavior. Oversized shifts are also assigned a wrapped value even though LLVM `shl` is poison when the shift amount is at least the bit width.
- **Concrete counterexamples:** `add nsw i8 127, 1` becomes `.bin .add` and evaluates to wrapped `-128`, rather than poison. `shl i8 1, 8` takes the `.shl` branch (only negative shift counts are rejected), computes `1 * 2^8`, then `wrap 8` yields `0`, rather than poison. These are direct semantic mismatches, not merely unsupported-program rejections.
- **Severity:** HIGH. **Confidence:** HIGH (source-level semantics and explicit counterexamples; no gate execution needed).

## GATES-5-CONTROLS: comparisons, casts, unknown operations and declarations
- `PREDICATES` uses the LLVM dialect ordering `eq,ne,slt,sle,sgt,sge,ult,ule,ugt,uge` (`ops.py:22,161-167`), and Lean implements signed and unsigned comparisons distinctly (`Exec.lean:198-212`). Casts retain source and target types (`ops.py:155-158`); no signed/unsigned predicate swap was found.
- Unknown operation names and unmodelled ordinary externs return `Error`, which becomes a `REFUSED` generated function (`ops.py:202-205`; `emit.py:143-151`), and each IR gate rejects generated files containing `REFUSED`.
- `--allow-declared` does not itself give arbitrary externs a successful semantic model. It numbers declarations (`emit.py:186-203`); calls to unknown declaration indices reach `fault .noFunction` in the runtime harnesses, which explicitly special-case named helpers. No arbitrary-extern assumption hole was confirmed there.
