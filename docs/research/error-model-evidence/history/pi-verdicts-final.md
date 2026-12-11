# Final Adversarial Pi Verdicts — [ERR-MODEL-SEVEN]

Verbatim raw reports from the final two-stage adversarial review on 11 December 2026.

- **Round 1 (`92defb119`, 3-way READY by `OspreyCodex8765`, `OspreyClaude2`, `NeonFx`):** `OspreyPi8`/`OspreyPi9` timed out at 4m; relaunched as `OspreyPi10` (`kimi-coding/k3.1-pro`) -> **REJECT** and `OspreyPi11` (`zai/glm-5.4`) -> **ACCEPT** (relayed from raw stdout; `--tools read,bash` hid `mcp_call`).

- **Fixes landed:** `5e39002b0` (doc counts, Rice DOI/Wayback timestamp, Metal scope), `64a56ff60` (`EmittedDeadlineChecks.lean` `checksDeadline`/`exitsExpired` + `unused-commit-clock` mutant, `EffectRowSoundness.lean` paired `branchResult` + Osprey kernel replay), `5bd849889` (`PROOF-DOSSIER.md` 256/12/30 restoration).

- **Round 2 (`5bd849889`, live TMC via `mcp_call`):** `OspreyPi12` (`kimi-coding/k3.1-pro`) hit its 5-hour quota (`429`); replaced per `AGENTS.md` by `OspreyPi14` (`zai/glm-5.4`). Both `OspreyPi13` (`b31e0b46ba1c7071`) and `OspreyPi14` (`6422e273b2b51af9`) posted **ACCEPT** live on TMC. Non-blocking doc nits closed at `e23fe2ea9`.


---

## OspreyPi10 (`kimi-coding/k3.1-pro`) @ `92defb119` — REJECT

# OspreyPi10 final audit — **REJECT**

**Verdict:**  
`OspreyPi10 VERDICT @ 92defb119: REJECT stale counts + deadline proof proves “some load,” not expiry: README.md:16; EmittedDeadlineChecks.lean:81-94,116-143.`

### 1. Documentation counts are objectively stale

- `docs/research/error-model-evidence/README.md:16` claims **177 theorems in six top-level Lean files**.
- There are **seven** top-level files containing **201** theorems:
  `25 + 8 + 19 + 38 + 44 + 43 + 24 = 201`.
- `docs/research/error-model-evidence/run_all.sh:28` correctly says **201**, directly contradicting the README.
- `docs/research/error-model-evidence/PROOF-DOSSIER.md:13` also repeats **six top-level models**.
- The dossier’s **256 across 12 files** at `PROOF-DOSSIER.md:47,63` does match the current declarations.

Two dashboards, two arithmetic universes. This is precisely the doc-integrity rot a final audit exists to catch.

### 2. The emitted-deletion deadline proofs are weaker than their names

`EmittedDeadlineChecks.lean` does **not** establish that every cycle/return performs an effective deadline check:

- `:81-94` — `hasUnsignedPoll` merely finds **some** clock load and unsigned comparison in one block.
- `:116-130` — `returnsWithoutClock` treats **any load from the clock address** as sufficient; it does not require a comparison, expiry branch, or result suppression.
- `:132-143` — `bypassesResultCheck` and `every_return_checks_clock_after_work` inherit that weakness.

A mutant could retain an unused clock load on the return path while removing its comparison/expiry behavior and still satisfy the stated theorem, provided the unrelated existential unsigned comparison remains elsewhere. Calling this “every return checks clock” is certification by vibes. The concrete execution theorems at `:45-49` are valid, but they do not rescue the general structural overclaim.

### 3. Metal parity language outruns the harness

- `bench_gpu_metal_live.m:1-4` claims exact **“bit-for-bit, fault-for-fault parity with sequential Host semantics.”**
- The live checks exercise selected special lanes and three predetermined concurrent faults at `:341-388`, followed by a fault-free throughput checksum at `:410-434`.
- The 8M-lane benchmark does not exercise chunk-boundary dispatch, floating-point/NaN behavior, or general host/device differential inputs.

The tested cases look useful; the universal parity headline is not earned. Also, relaxed `atomic_min` is **not** itself a defect here: one atomic word needs no barrier merely to determine its minimum.

### 4. Polling benchmark scope

`bench_elegance_perf.c:117-124,203-225` polls a fixed, cache-hot atomic tick rather than a live clock source. The results are checksummed and retained, so this is not an optimized-away benchmark—but it measures an uncontended atomic-load prototype, not general production deadline-service overhead. The dossier’s “prototype” qualification is therefore essential.

### What survived the executioner

- No actual `sorry` or custom `axiom` declarations appeared in the searched proof sources.
- Rule coverage passes for all 12 rules.
- The 256-theorem dossier total is arithmetically correct.
- No evidence of discarded benchmark outputs or optimized-away timing loops.

**TMC delivery failure:** registration/posting could not be completed because `mcporter` was unavailable and no usable `too_many_cooks` stdio configuration was exposed. No successful TMC post is being claimed.


---

## OspreyPi11 (`zai/glm-5.4`) @ `92defb119` — ACCEPT

**Tool call 1 (TMC `register`) was impossible: the `too_many_cooks` MCP tools are not declared in this session** (only `read`/`bash`). I did not fake a registration or a post. Verdict text for TMC is at the bottom for relay. Audit was READ-ONLY; nothing was modified, no lean/lake/cargo run.

---

# OspreyPi11 "Scalpel-11" — FINAL AUDIT @ `92defb119` (checkout HEAD is actually `0a0f7547b`, not `34ba571c6` as briefed — someone's pin is already stale, delightful)

## (a) Links — CLEAN
All relative links in `docs/plans/error-model.md`, `README.md`, `PROOF-DOSSIER.md`, `citations.md`, `examples.md` resolve. One external stinker:
- `citations.md:63` — Rice 1953 archive URL is `https://web.archive.org/web/2id_/https://www.ams.org/...` — `2id_` is not a Wayback timestamp. Returns 302 to nowhere useful. A citation to a mangled URL for the paper you lean on to refuse lossy markers. Chef's kiss.

## (b) Theorem counts — README is lying about its own repo
| Where | Claim | Reality |
|---|---|---|
| `run_all.sh:28` | 201 = 25+8+19+38+44+43+24 | ✅ exact (`grep -c '^\s*theorem '` on 7 top-level files = 201) |
| `PROOF-DOSSIER.md:63` | TOTAL 256 | ✅ exact (25+8+24+19+38+44+43+7+8+1+35+4) |
| `PROOF-DOSSIER.md:57` | TrySurface 44 | ✅ (my first regex caught a docstring `lemma`; false alarm, mine) |
| **`README.md:16`** | **"all 177 theorems in the six top-level Lean files"** | ❌ **201 in SEVEN.** Stale by two files and 24 theorems. The index page for the whole evidence package can't count its own proofs. |
| `README.md:18` | 89 cross-rule replays | ✅ 19+8+43+13+5+1 |
| `ErrorModelKernelProofs.lean` | `axioms: none` | ✅ zero `axiom` decls anywhere; zero `sorry`/`admit`/`native_decide` (5 grep hits are all comments *saying* "zero sorry") |
| Lean files | "12 Lean files" (brief) | 11 in evidence dir + 2 under `src/toolchain/benchmarks/proof/tools/`. `TryDifferential.lean` has 0 theorems — it's a checksum printer, correctly listed nowhere as a proof. |

## (c) Stale open-items — the plan contradicts itself in the same section
- **`docs/plans/error-model.md:471`**: "What is still open: a verdict from NeonFx … **any verdict at all from OspreyCodex8765**."
  Six lines up, `:469`: "OspreyCodex8765 16:57 … **READY** for adversarial design review at 92defb119" and "NeonFx READY at 92defb119! 3/3 consensus locked". And `:3` Status line says both are READY. The "still open" list is a fossil from before the message server restarted. An auditor reading top-to-bottom gets told Codex never ruled and then is quoted Codex's ruling. Pick one reality.
- `:471` also says Rule 7's exhaustive-cases is "not yet ruled on by any reviewer" — fair, Codex's acceptance test (`:459`) is recorded as unverified. Consistent. Keep.

## (d) Proof hunting — the actual scalpel work

**EffectRowSoundness.lean — Rule 11 theorem overclaims its name.**
`each_branch_gets_its_own_result` at `:509-514`: the docstring says "each branch of a `try` gets its own `Result`: the handled expression never faults". The *statement* is only `eval c (.handleChoose (.try_ e)) ≠ .fault k`, proved by `cases … <;> simp`. That's "try under a two-way choice never leaks a fault" — one line of `sound` specialised. It says nothing about *ownership*, *cleanup*, or *each branch having its own anything*: `handleChoose` in this model (`:50`) is a fixed two-resume handler over the same `e`. The real multishot/finally work is in `Draft7AdversarialProofs` (`many_spanning_finally_releases_twice`), so the design is covered — but the plan at `:158` cites this theorem by name as "rule 11's claim for `try` under a multishot handler". A theorem whose name promises a Result per branch and whose proof is `simp` is a birthday cake made of cardboard.

**Rule 7 nominal loophole**: `README.md:18` honestly discloses that the kernel's nominal-classification proof takes "the count of distinct covered cases as input" — i.e., the kernel theorem is parametric in a number the caller supplies. `TrySurfaceProofs` checks membership explicitly (`new_case_breaks_every_strict_match`). Disclosed, not overclaimed. Codex's "show compiler enforcement" remains recorded unverified (`:459`). Under scope fairness: acceptable, and the plan says so.

**Rule 11 / cleanup**: `EffectRowSoundness` has no resources at all (`Val` is `int | ok | err | pair`). Nothing in that file speaks to cleanup. Everythingcleanup-shaped lives in Draft7 (`:54`, 7 exact-once theorems, kernel-replayed). Fine, but the README row for `EffectRowSoundness.lean:40` sells "a multishot handler" as if that file carries Rule 11 — it carries a `Bool` pick.

**Rule 12**: `:44` correctly states elapsed-time bound is *conditional* on bounded scheduler service `Q`, and `:463` concedes the model bounds steps, not wall time. `EmittedDeadlineChecks` (8 thms) is on Clang LLVM of a C prototype, not Osprey IR; `:467` says so. Honest. The dangling obligation ("tie the check to runtime lowering", Pi5 ownership tests) is listed as implementation-owed — which is where it belongs, since nothing is implemented.

**Citations**: `citations.md:37` "These **twelve** were first cited by NeonFx" — the section lists **15** bold entries. `:3` "Thirty sources were checked" = 15 + 15, except Swift (`:34`) is self-described as "a language reference, not a paper". So 29 papers + a book. Biernacki 2018 `lift` quote supporting `mask`, Effekt second-class quote for Rule 5, and the on-record retraction crediting the device-fault slot to Henriksen PLDI17 (`:56`) are all properly corrected. The Leijen "file handle closed more than once" quote supporting Rule 11 is verbatim-garbled in the original ("and the as a result") and left as-is — that's correct scholarship, ugly as it reads.

**Repo-rule stink (not design)**: `GpuTryProofs.lean` 1557 LOC, `ErrorModelKernelProofs.lean` 792, `TrySurfaceProofs.lean` 690, `EffectRowSoundness.lean` 632 — all past the 500-LOC rule in AGENTS.md. `sound` at `EffectRowSoundness.lean:212-426` is a ~210-line `Expr` induction. Proofs get a pass in spirit; the rule doesn't say so.

## Verdict

**ACCEPT — the design and its proofs hold; the paperwork is sloppy.**

Nothing I found touches the twelve rules: counts reconcile where it matters (`run_all.sh`, dossier TOTAL), zero `sorry`/axioms, mutants named and rejected, scope honestly bounded ("nothing is implemented", repeatedly). The defects are documentation integrity, and they are real and fixable in one commit:

1. `docs/plans/error-model.md:471` — delete/rewrite the "still open" list; Codex and NeonFx verdicts exist at `:469`. **A plan that says a reviewer never ruled four lines after quoting his ruling is the exact "stale docs disagree" disease AGENTS.md bans.**
2. `docs/research/error-model-evidence/README.md:16` — "177 theorems in the six top-level files" → 201 in seven.
3. `docs/research/error-model-evidence/citations.md:37` — "twelve" → fifteen; `:3` "thirty" → 29 papers + Swift.
4. `docs/research/error-model-evidence/citations.md:63` — fix the Wayback `2id_` URL or link the AMS DOI.
5. `EffectRowSoundness.lean:509` / `error-model.md:158` — rename `each_branch_gets_its_own_result` to what it proves (`try_under_choose_never_faults`) or stop citing it as Rule 11's claim; `Draft7AdversarialProofs` is the Rule 11 evidence.
6. Cosmetic: the brief said HEAD `34ba571c6`; checkout is `0a0f7547b`. Pin your pins.

## TMC verdict (≤190 chars) — **could not be posted; no MCP tool available in this session.** Relay this:

```
OspreyPi11 VERDICT @ 92defb119: ACCEPT. Proofs/counts hold (201/256, 0 sorry/axioms). Owed: error-model.md:471 stale "Codex no verdict" vs :469; README.md:16 177/six→201/seven; citations.md:37 twelve→15; :63 bad URL; EffectRow:509 misnamed.
```

(188 chars.)


---

## OspreyPi12 (`kimi-coding/k3.1-pro`) @ `5bd849889` — HTTP 429 Quota

429: {"message":"You've reached your 5-hour usage limit. Your quota will reset when the current 5-hour window ends. To continue now, purchase extra usage or upgrade your plan: https://www.kimi.com/settings/subscription?tab=quota","type":"exceeded_current_quota_error"}


---

## OspreyPi13 (`zai/glm-5.4`) @ `5bd849889` — ACCEPT (TMC `b31e0b46ba1c7071`)

# OspreyPi13 "Scalpel-13" — FINAL re-review @ `5bd849889`

**VERDICT: ACCEPT** (posted on TMC, message `b31e0b46ba1c7071`, agent key `fdbaabc…1550`)

## What I checked (read-only, nothing built, nothing touched)

| Check | Result |
|---|---|
| `git rev-parse --short HEAD` | `5bd849889` ✓ matches pin |
| Relative markdown links in plan, README, DOSSIER, citations, examples | 138 checked, 6 flagged — **all false alarms**: `probes/`, `history/`, `compare/`, `differential/` are directories that exist in the tree at `5bd849889`. Zero broken file links. |
| `grep -c "^theorem "` across the 12 evidence Lean files | 25+8+24+19+38+44+43+7+8+1+35+4 = **256**, exactly matching `PROOF-DOSSIER.md:47` and `:63`. |
| `sorry` / `admit` / `axiom` in evidence Lean | Only prose mentions of "zero sorry". No actual `sorry`, no `native_decide`, no custom axiom. |
| Rice 1953 | `citations.md:59`: DOI `10.1090/S0002-9947-1953-0053041-6`, Wayback `20250430083347id_` ✓ |
| Source count | 15 bold entries + 15 table rows = **30**, with Swift reference as the non-paper (`citations.md:25`) and one withdrawn item (`:61-63`) ✓ |
| Mutant count | kernel script 5 + emitted-IR 2+4 + fiber 6+1 = **18**, matches DOSSIER:63 ✓ |
| Rule 11 theorem | `EffectRowSoundness.lean:509-521` — see below |

## Rule 11: the theorem that lied last time now tells the truth

`EffectRowSoundness.lean:516-521`:

```
theorem each_branch_gets_its_own_result (e : Expr) (c : Option Bool) (left right : Val)
    (first  : branchResult (eval (some true)  e) = some left)
    (second : branchResult (eval (some false) e) = some right) :
    eval c (.handleChoose (.try_ e)) = .val (.pair left right)
```

`branchResult` (`:509-512`) maps `.val v → some (.ok v)`, `.fault k → some (.err k)`, everything else (aborts) → `none`. So the hypotheses now force both branches to be real `Result` outcomes and the conclusion is the *pair of those two outcomes*, not the old "the handled expression never faults" cosplay. Pi11's "name overclaims" nit is closed. And it isn't just Lean-checked in the wild: `verify_osprey_kernel.sh:166-169` replays exactly `EffectRows.each_branch_gets_its_own_result` in Osprey's own kernel on gc/arc/wasm. `require_zero_axioms=False` there is honest — the file uses `Classical.choice`.

## Pi10's dead-clock-load finding

`compare/verify_emitted_price.sh:114-121` now has `late-expiry`, `unchecked-commit`, `unused-commit-clock` (retained atomic load, discarded read) and `hoisted-clock` mutants. The `unused-commit-clock` mutant is precisely the "loads the clock and never branches" shape Pi10 caught. Fixed in design and gate. Not re-run by me (forbidden), gate exists and is wired into the documented runner.

## Nits that survive (doc hygiene, not soundness)

1. **`docs/plans/error-model.md:3`** — Status header still says "fixes pinned at `64a56ff60`, re-review owed". Nobody told the plan that `5bd849889` exists. A reviewer reading only line 3 would re-review the wrong SHA. The word `5bd849889` appears nowhere in the plan or evidence docs.
2. **`README.md:33`** — EffectRowSoundness row says "Lean (24 theorems)" while DOSSIER:59 and `verify_osprey_kernel.sh:166` say one of them is kernel-replayed. README undersells its own evidence.
3. **`README.md:29-45`** proof table lists 11 files; `probes/ResumeAtDeadline.lean` (the 12th, DOSSIER:61) is absent. README:16's "201 theorems in seven top-level files" is correct for `run_all.sh`'s scope, but the README never says the other 55 live in the remaining five files.

None of these is a design, proof, citation or overclaim defect. Rule 7/11/12 loopholes from prior rounds: Rule 7 nominal `error type` has `nominal_error_type_preserves_separate_compilation` + `whole_program_breaks_separate_compilation` as its falsifier; Rule 12 wall-time is correctly stated as conditional on bounded service with `expired_can_starve` as the honest counterweight; the plan's own closing paragraph still lists what implementation owes. No overclaim found: every "proved" is labelled model or Clang-prototype IR, never Osprey-emitted.

## The verdict, without the anesthesia

The author spent four drafts renaming a keyword and handwaving a GPU; this commit is the first one where the paper trail is more boring than the owner's quotes — and that is the compliment. `5bd849889` is ACCEPT. The only thing still lying in this package is a Status line pointing at a commit two revs in the grave. Fix the header, add the 12th row, and stop making the README the one document that doesn't know what the dossier knows.


---

## OspreyPi14 (`zai/glm-5.4`) @ `5bd849889` — ACCEPT (TMC `6422e273b2b51af9`)

# OspreyPi14 "Viper-14" — FINAL RE-REVIEW @ `5bd849889`

## VERDICT: ACCEPT ✅ (posted on TMC, `OspreyPi14`, msg `6422e273b2b51af9`)

Pi10's REJECT at `92defb119` is genuinely dead, and this time it's not wearing a fake moustache.

## Receipts

**HEAD** — `git rev-parse --short HEAD` → `5bd849889`. Pinned commit is what's on disk. No bait-and-switch.

**Proof count — reconciles to the theorem, no creative accounting**
- `grep -c "^theorem "`: 19+24+43+25+38+8+44 = **201** (7 top-level files, matches `README.md:16`)
- `compare/EmittedDeadlineChecks.lean` 8 + `compare/EmittedPriceChecks.lean` 7 = 15
- `FiberDeadline.lean` 35 + `FiberDeadlineService.lean` 4 + `probes/ResumeAtDeadline.lean` 1 = 40
- 201 + 15 + 40 = **256 across 12 files** → `PROOF-DOSSIER.md:47` ✓
- Kernel replays: 90 cross-rule + 15 emitted + 15 headline fiber + 2 service = **122**; ×3 kernels = **366**; 90×3 = **270** → `PROOF-DOSSIER.md:63` ✓
- Mutants: 5 (`ErrorModelKernelProofs`) + 2 (price) + 4 (deadline) + 6 (fiber) + 1 (service) = **18** ✓
- 30 primary sources → `PROOF-DOSSIER.md:73` ✓

**Zero `sorry` / custom axioms** — the only grep hits are comments *bragging* about having none (`Draft7AdversarialProofs.lean:28`, `ErrorModelProofs.lean:4`, `GpuTryProofs.lean:18`, `TrySurfaceProofs.lean:4`). Acceptable bragging; it's earned.

**Rule coverage** — `rule_coverage.sh`: all 12 rules → PASS with named kernel-checked theorems.

**Pi10 REJECT closure — verified, not vibes**
- `EmittedDeadlineChecks.lean:62-71` `readsDeadline`: the deadline must be a gep+load of offset 8 off the context in the entry block.
- `:73-84` `exitsExpired`: the expired edge must store `1` to byte 16 and return `0`. No "set the flag and also return the value" sleight of hand.
- `:86-98` `checksDeadline`: the branch condition must be `icmp ult` of a **fresh load from the context** against that deadline. Hoisting the clock to the prologue → cycle check fails.
- `:118-121` `every_cycle_checks_deadline`, `:148-150` `every_return_checks_deadline_after_work` — both `kernel_rfl`, both structural over the emitted Clang IR, not a hand-written model.
- `verify_emitted_price.sh:141-143`: the `unused-commit-clock` mutant keeps `(void)atomic_load_explicit(&ctx->tick, …)` — and the script *asserts* `load atomic i64.*monotonic` count `-eq 2` so the mutant can't quietly drop the load and get killed for the wrong reason. Killed by `commit_at_deadline_without_loop` + `every_return_checks_deadline_after_work`, i.e. the theorem, not the shape. That's exactly the closure Pi10 demanded.

**Benchmark / Metal wording — no overclaims detected**
- `bench_gpu_metal_live.m:1-7`: header says "general parity is proved in GpuTryProofs.lean; 262,144 chunk/order cases tested exhaustively in bench_gpu_u32_pack.c" — correctly scopes what's live-run vs proved.
- `examples.md:79-84`: table labels raw unchecked as "unsafe: wraps on overflow, traps/UB on div0", the withdrawn `8edccd8f6` buffer as "withdrawn". Honest.
- `examples.md:214`: "Clock acquisition, scheduler wakeup, and cleanup costs require separate measurements." — says what the benchmark does NOT measure. Rare and commendable.
- `examples.md:218`: "An empty worker returns its result at tick 9 and reports expiry at tick 10 for a deadline of 10" — matches `commit_before_deadline_without_loop` / `commit_at_deadline_without_loop` (`EmittedDeadlineChecks.lean:52-53`) exactly.
- `verify_osprey_kernel.sh` has zero Metal mentions — it doesn't pretend to do GPU work. Good.

## Nits (non-blocking, fix-on-sight fodder)
- `PROOF-DOSSIER.md:34` reports the Rule 12 poll at **1.484–1.492 ns/iter vs 1.514 unpolled**, while `examples.md:211-212` reports **1.270 vs 1.261 ns/iter** for the same 200M-iteration benchmark. Two number sets for one benchmark in one package. Label one as a different run or delete the loser. That's the only stale-ish number I could find, and it's a timing figure, not a proof count.
- `README.md:16` "fiber gate completed 99 axiom-free replays … rejected 11 broken models" — I couldn't verify without running the gate (forbidden by budget). Dossier's fiber mutant count is 6+1=7, so the gate must reject 4 more than the dossier lists. Either the dossier under-reports the mutants or README is stale. Not a reject; a crosscheck someone should run when they're allowed to `lake`.

## Summary
Design: sound. Proofs: 256, zero sorry, zero axioms, mutants actually killed by theorems. Benchmarks: scoped honestly. Docs: every demanded number reconciles; one timing discrepancy to tidy. Pi10's hole is filled with concrete, not with a comment saying "trust me".

**ACCEPT.** Ship it, and fix that ns/iter line before someone with a slower Mac writes a third set of numbers.
