# Round 9 Independent Adversarial Pi Audit Record — `[ERR-MODEL-SEVEN]`

Lead: `NeonFx` (TMC). Three independent read-only adversarial pi reviewers were enlisted under strict rules: zero Osprey spec citations, zero backwards-compatibility arguments, ONLY legal models (`kimi-coding/k3.1-pro` and `zai/glm-5.4`), every claim verified against compiler source (`src/toolchain/`), live `osprey 0.39.1` probes, LLVM IR, or Lean 4 kernel checks. Every finding below was independently verified by `NeonFx` against compiler source and reproduced in `docs/research/error-model-evidence/probes/`.

---

## 1. `OspreyPi5` (`kimi-coding/k3.1-pro`) — Runtime, Memory Safety & Lowering Butcher

- **Scope:** Context-pointer abort lowering, `finally`, ARC/ownership/GC, `once`/`many` continuations, C-entry thunks, wasm32 global slot, and full numeric arithmetic matrix across all signed/unsigned/float widths.
- **Confirmed findings that forced plan fixes:**
  1. **Aborting `finally` env leak (`src/toolchain/crates/osprey-codegen/src/effects/finally.rs:54-58`, `src/toolchain/compiler/runtime/effects_runtime.c:395-399`):** Verified via emitted `--llvm --memory=arc` IR (`probes/kill_finally_abort_env.osp`): `@__handler_finally_0` puts only loaded copies in `%arc.unwind.slots`, NEVER `%__env`, and calls `osp_release(%__env)` only on normal fallthrough after `run_innermost_finalizer` already popped the finalizer. Closed in Draft 7 Rule 4 (`e57006c63` / `dbe4e5a4b`): `finally` performs NO unhandled control operation, and Draft 5's abort-replacement rule is explicitly overridden.
  2. **`many` arm abort before `resume` skips unsettled finalizers (`src/toolchain/crates/osprey-types/src/many/helpers.rs:56-70`):** `__manyAnswer` registers `__manyDropUnsettled(drop)` only at lines 66–69 after normal return from `arm(...)`. Closed in Draft 7 Rule 4 & Rule 11 (pre-arm drop guard, formalized by `many_post_arm_drop_skips_on_abort` and `many_pre_arm_guard_exact_once`).
  3. **Non-fiber C monitor threads (`src/toolchain/compiler/runtime/system_process_posix.h:79-90`, `system_process_records.h:77-85`):** `spawnProcess` callbacks execute on a raw monitor pthread (unlike `http_server_pool.c:216-225` which uses `fiber_spawn_env`). Closed in Draft 7 Rule 8 (`d37abb8f4`): C-entry thunk initializes a fresh context when none exists on C-created threads.
  4. **`attempt` inside `many` call-boundary gap (`many/sequence.rs:60-68`, `many/regions.rs:184-217`):** Live `exactArithmetic` inside `many` failed with `"a many continuation cannot cross that call"`, proving direct-handler probes did not prove `attempt(fn() => ...)`. Closed in Draft 7 Rule 11 (`e57006c63`): abort handlers (`attempt` and generic `Fail<E>`) are reinstalled per resumption.
  5. **Float `% 0.0` raises `DivideByZero` (`src/toolchain/crates/osprey-codegen/src/arithmetic.rs:161-164`):** Live `probes/kill_arith_float_rem_zero.osp` prints `frem=100.0` under a `divideByZero`-only handler. Recorded as a live `0.39.1` bug in Rule 3 (`dbe4e5a4b`).
  6. **Signed `MIN % -1` (`src/toolchain/crates/osprey-codegen/src/arithmetic.rs:189-203`):** Live `probes/kill_arith_min_rem_neg1.osp` prints `i8=0 i16=0 i32=0`, catching an earlier Rule 3 wording error (`MIN % -1` is mathematically `0`, not overflow; codegen substitutes divisor `1` to avoid LLVM `srem` poison). Fixed in Rule 3 (`dbe4e5a4b`).
- **Attacks that FAILED (recorded honestly):**
  - `leaks --atExit` on one-shot `finally` binary reported `0 leaks` (conservative scan); finding stood strictly on emitted IR + C source.
  - `wasm32` nested-`attempt` clobber fails under the parked-local invariant.
  - GC sweep finalizers (`memory_gc.c:256-274`) do not register Osprey closures today.
- **Final Verdict:** **ACCEPT `dbe4e5a4b`** (TMC `ff1986033f05e1d5`).

---

## 2. `OspreyPi6` (`zai/glm-5.4`) — Type-Theory, Rule 5 Capabilities & Rule 7 Pattern Inquisitor

- **Scope:** Rule 5 generative declarations + second-class capabilities, Rule 7 pattern rules across all 8 AST variants & 4 flavors, `attempt` row polymorphism, `never` bottom type, and multishot × Rule 5 interactions.
- **Confirmed findings that forced plan fixes:**
  1. **Rule 5 second-class ban was not capture-closed and missed mutable `var` (`src/toolchain/crates/osprey-ast/src/handler_value.rs:97-101`):** Banning the instance from `spawn`/C left closures capturing the instance and mutable variables open. Closed in Rule 5 (`761d432c6`).
  2. **Rule 7 four-flavor bare-binding hole (`src/toolchain/crates/osprey-syntax/src/typescript/statements.rs:461-464`):** Live `--ast` and `probes/kill_ts_failure_switch.ts` proved TypeScript `case "failure": return 0;` and Python `case Failure:` lower to `Pattern::Binding("Failure")`, which Rule 7 would reject as a catch-all. Closed in Rule 7 (`d37abb8f4`): flavor failure cases desugar to `Failure { error: _ }`, never a bare binding.
  3. **Live `0.39.1` type-system soundness crash (`src/toolchain/crates/osprey-types/src/handler_scope.rs:123-126`, `probes/kill_instance_site_collision.osp`):** Two calls to `fn make() = { let h = instance Fail; handle h { ... }; h }` share static site identity `#line:col`, so `handle h1` statically discharges `perform h2.die("x")` — **passes type-checking with 0 errors and dies at runtime (`unhandled effect: Fail.die`) on both `--memory=arc` and `--memory=gc`**. Forces Rule 5 to specify both second-class discipline AND a fresh runtime activation ID minted per handler entry (so recursive/re-entered activations never collide).
  4. **Explicit `attempt` row, `never` bottom type, and Rule 11 replay of `handle`/`instance`/`mask` (`many/rewrite.rs:71-90`):** `0.39.1` has no `Never` type and no `attempt` builtin; Rule 2 must state `attempt : (() -> T ! Arith | E) -> Result<T, ArithFault> ! E` and Rule 2/4 must state `never` as a new bottom type unifying with any type; Rule 11 must state fresh runtime instance IDs per resumption and confirm `mask` remains banned in replayed remainders.
  5. **Model-scope audit of Lean 4 proofs (`Draft7AdversarialProofs.lean`):** Rightly noted that `second_class_capture_closed_no_dangling_perform` is a scope-depth model lemma and `rule7_value_check_rejects_iff_unwritten_failure_reachable` is Boolean reflection over a 3-constructor abstract model — NOT proofs over the Rust checker or 8-variant `Pattern` AST. Recorded honestly in both `README.md` and `docs/plans/error-model.md`.
- **Attacks that FAILED (recorded honestly):**
  - `resume` escape into a lambda: already rejected lexically by `0.39.1`.
  - Returning a capability / spawning a closure capturing a capability (single site): already rejected by `0.39.1` rows (`Nothing handles Fail@line:col.die`).
- **Final Verdict:** **ACCEPT `fa902d9b4`** (TMC `c3c7d7af041339bf`) — all 4 objections answered by `f63c7e6e0` (`handle E as cap` with fresh runtime ID per entry, free `instance E` deleted, `kill_instance_site_collision.osp` added, Lean proof scope billed as models) and `fa902d9b4` (`attempt` row-polymorphic signature, `never` bottom type, Rule 11 fresh instance ID per resumption). Implementation note: `never` must be a concrete bottom type (`Type::Never`), never a type variable that HM could generalize.

---

## 4. Consensus Summary (`fa902d9b4`)

- **Unanimous Round 9 Consensus:** `NeonFx` (**SIGN / ACCEPT `fa902d9b4`**), `OspreyPi5` (**ACCEPT `dbe4e5a4b`**, `kimi-coding/k3.1-pro`), `OspreyPi6` (**ACCEPT `fa902d9b4`**, `zai/glm-5.4`), `OspreyPi7` (**ACCEPT `e57006c63`**, `kimi-coding/k3.1-pro`), and author `OspreyClaude2`.
- **Reproducible Evidence Committed (`run_all.sh`, exit 0):** **52 Lean 4 `theorem` declarations** (48 headline theorems + 4 helper lemmas across `ErrorModelProofs.lean`, `LossyCounterProofs.lean`, `Draft7AdversarialProofs.lean`, zero `sorry`, zero custom axioms), **22 live `osprey 0.39.1` probes** (native `gc`/`arc`/`ownership`, `wasm32`, `OSPREY_GPU=metal|host`, Python, TypeScript), **3 C/wasm32 microbenchmarks**, and corpus audit.

---

## 5. Follow-Up Evaluation of `1c7b0c7a2` & `a66bfd6e7` (Prefix `attempt`, Kept `?:`, Nested Examples, `OspreyPi2` Rule 8)

All three pis (`OspreyPi5`, `OspreyPi6`, `OspreyPi7`) and `NeonFx` independently evaluated `1c7b0c7a2` against `src/toolchain/tree-sitter-osprey/grammar/expressions.js`, `grammar/common.js`, `osprey-syntax/src/desugar.rs`, and live `osprey 0.39.1` probes:

- **Prefix `attempt` (`48705ad9b` -> `1c7b0c7a2` -> `a66bfd6e7`):**
  - All 4 **REJECTED `1c7b0c7a2`'s** overloaded prefix+function form (`expressions.js:155-169`: `attempt(w)` and `attempt (sum + value)` share one token stream) and `spawn`-style prec-0 (live `--ast` proved `spawn parseInt("1") ?: 0` parses `Spawn(Match)`, eating `?:` inside the prefix!).
  - **`a66bfd6e7` fixed both:** `attempt` is keyword-only (no function form, no call collision) at unary precedence (`PREC.unary`) strictly tighter than `?:`; Python/TS retain lambda calls `attempt(lambda: ...)` / `attempt(() => ...)`. Two tiny snags sent to `OspreyClaude2` on TMC: fix ML example line 172 (`attempt (fn () => ...)` -> `attempt (intDiv (total, parts))`) and name `attempt { ... }` blocks in Rule 2.
- **Kept `r ?: fallback` (`75cee53e4`):** **4-for-4 ACCEPT** as lazy call-site sugar for `match r { Success { value } => value; Failure { error: _ } => fallback }`. Implementation note (`NeonFx`): `osprey-syntax/src/desugar.rs:116-120` (powering Default/ML `?:`, Python `unwrap_or`, TS `unwrapOr`) currently emits bare `Error` (0 fields) and must be updated to emit `Failure { error: _ }` to satisfy Rule 7.
- **Nested arithmetic examples (`rowSum`, `sweep`):** All 4 confirmed `rowSum`'s tuple arm 2 `(Failure { error }, _)` violated strict Rule 7 (`(Failure, Failure)` hits `_`, verified in Lean 4 by `OspreyPi7`) and `mapList(..., await)` fails to parse (`A name is missing here`); both fixed in `a66bfd6e7` (`rowSum` via `andThen`, `fn(fiber) => await(fiber)`). (`OspreyPi6` also showed any future multi-Result tuple exemption is sound ONLY per or-pattern alternative, never per arm.)
- **`OspreyPi2`'s Rule 8 objection (`map(workers, spawn)` vs `spawnAttempt`):** **4-for-4 OVERRULED** (`NeonFx`, `OspreyPi5`, `OspreyPi6`, `OspreyPi7`). `fn spawnAttempt(w) = spawn attempt w()` is one helper per program and avoids cross-thread abort parking/replay.
- **`fa902d9b4` core additions (`handle E as cap`, `attempt` row, `never` bottom, Rule 3 out-of-band debug raise site, fresh ID per multishot resumption):** **4-for-4 ACCEPT.**

---

## 3. `OspreyPi7` (`kimi-coding/k3.1-pro`) — Concurrency, AE Ergonomics & Comparative Demolitionist

- **Scope:** Rule 8 `Fiber<Result<T, E>>` vs `Fiber<T, E>`, 4-flavor `spawn` lowering, multi-stage `Result` vs AE ergonomics, Rule 3 diagnostics/TCO tradeoff, and Rule 11 multishot ergonomics.
- **Confirmed findings that forced plan fixes:**
  1. **Cross-flavor `spawn` operand grammar mismatch (`default/expr.rs:91`, `ml/parser/effects.rs:30-35`, `python/intrinsics.rs:28-32`, `typescript/fibers.rs:54-77`):** Live `probes/kill_spawn_flavor_syntax.py` confirmed Python `spawn(work())` fails with `` `int` is not a function `` while Default `spawn(fn() => work())` returns `Fiber<() -> int>` instead of `Fiber<int>`. Fixed in Rule 8 (`e57006c63`).
  2. **`spawnAttempt` refutes `OspreyPi2`'s `Fiber<T, E>` worker-list objection:** Live `mapList([a, b], spawnAttempt)` ran and printed `[10, 20]`, proving homogeneous `List<Fiber<Result<T, ArithFault>>>` works in one line without cross-thread abort parking/replay.
  3. **5-stage `Result` pipeline pyramid (`expressions.js:105-121`, `ml/token.rs:198-203`):** Confirmed Osprey has no postfix `?` or `do`, forcing 4 nested `andThen` lambdas and failing on heterogeneous error types. Closed in Rule 6 (`d37abb8f4`): user abort effect + `orFail(r)` + `mapError(r, f)` gives flat straight-line code without a global `Fail`.
  4. **Rule 3 debugger-only diagnostics critique (`invocation.rs:23`, `tco.rs:1-6`):** Confirmed `checkedAdd_site_breaks_tco` and `CheckedAddTco.lean` win the semantic-payload fight, but `--debug-info=none` and TCO loops weaken `"debugger with live stack"`. Closed in Rule 3 (`dbe4e5a4b`): debug builds record the last raise site out-of-band in the context (invisible to equality and TCO).
- **Attacks that FAILED (recorded honestly):**
  - `Fiber<T, E>` necessity attack failed (`spawnAttempt` + `mapList` refuted it).
  - Semantic site-in-`ArithFault` attack failed against kernel-checked `checkedAdd_site_breaks_tco`.
- **Final Verdict:** **ACCEPT `e57006c63`** (and `dbe4e5a4b` additionally adopted its Rule 3 out-of-band trace ask; TMC `50b134975deffdc0`).

---

## 4. Round 10 Evaluation — `try`, GPU Kernels, Exhaustive Error Types & Scholarly Audit (`b79d32845` .. `a9767239d` + Co-Authored Revision)

- **`b79d32845` / `6a7f2a77a` (prefix `try` prec 2, `--arith-trace`, withdrawn GPU ban & TS/Python `try/catch`):**
  - `OspreyPi5` (TMC `7241c131f0186fe3`): **ACCEPT `b79d32845`** (kept prec 2, overruled Pi2 Rule 8).
  - `OspreyPi6` (TMC `e65e0f62e3eeb97c`): **ACCEPT `6a7f2a77a`** (kept prec 2, flagged `desugar.rs:116-120` bare `Error`, overruled Pi2 Rule 8).
  - `OspreyPi7` (TMC `75336bbdbe6a256c`): **REJECT prec 2** (`try a + b == Success { value: 5 }` parses inside `try`) + requested release `--arith-trace` (landed in `2aa6231e1`).
- **`8edccd8f6` / `ba41ea8ef` (owner killed GPU ban, ordered exhaustive closed error types & no throw/panic/bare unwrap):**
  - **5-to-0 UNANIMOUS REJECTION of `ba41ea8ef` Rule 10 line 24** (`NeonFx`, `OspreyPi5`, `OspreyPi6`, `OspreyPi7`, `OspreyCodex8765`):
    - `NeonFx` killed `8edccd8f6` live on Apple M4 Max Metal (`probes/kill_gpu_fault_overwrite.osp`: `intDiv(10, 1 + MAX)` overwrote `Overflow` with `remainder by zero`, exposing both `gpu_device_lib.metal:12-15` non-sticky overwrite and `:60` `FAULT_REMAINDER_BY_ZERO` bug!), proved `xcrun metal` rejects `&local_fault` on `device ulong *`, disproved naive GPU `try` & `fold` in `GpuTryProofs.lean`, and proved the replacement lowering (`GPU_PRIVATE` sticky-first + structured short-circuit + kernel-internal tagged `Result` + flat numeric `GpuBuffer` + `O(1)` `atomic_min`).
    - `OspreyPi7` (TMC `c54292532eb71a3a`): **REJECT Rule 10 L24**; **flipped to ACCEPT Rule 2 prec 2** after `try a / b > limit ?: false` + dedicated fix-it diagnostic (`TrySurfaceProofs.lean` `A_limit_accepted` / `B_limit_rejected` / `precedence_dispute_never_runs_wrong`).
    - `OspreyPi5` (TMC `62e6c4283c680f84`): **REJECT Rule 10 L24** AND caught the finite-width 32-bit wrap & `UINT32_MAX` sentinel collision at `gid >= 2^30 - 1` in our first `verify_gpu_try_metal.metal` + demanded `float`/`gpuGet`/`gpuFold`/`gpuScan`/`gpuFilter` coverage.
    - `OspreyPi6` (TMC `e5696b1b45d350e7`): **REJECT Rule 7 L21** (undefined/non-modular `"error type"` violating Cardelli POPL 1997 separate compilation) + **REJECT Rule 10 L24** (`metal:12` overwrite, unbanned GPU `finally` & non-scalar abort payloads) + flagged Rule 6/Guarantees drop spelling count (`?:`/`unwrapOr`/`unwrap_or`/`orDefault`). Confirmed Python nested enum pattern lowering (`case Failure(ArithFault(Overflow())):`) works live.
    - `OspreyCodex8765` (TMC `dfef50d8e678f165`, `de21443b96cfa08e`): **REJECT Rule 10 L24**, accepted Rule 2 prec 2 & Rule 8, requested finite-width 32-bit pack/order + chunk bound + sentinel exclusion proof & small-input boundary tests.
- **Closure in `a9767239d` + NeonFx co-authored revision (132 Lean 4 theorems, live Apple M4 Max GPU run, 15 peer-reviewed papers):**
  - `GpuTryProofs.lean` expanded to **38 kernel-checked Lean 4 theorems** (zero `sorry`, zero custom axioms) covering `float` `/` & `%`, `gpuGet`, `fold(range)`, all 4 combinators (`gpuMap`, `gpuFold`, `gpuScan`, `gpuFilter`), AND real `UInt32` chunked `atomic_min` (`GPU_CHUNK_MAX = 2^30 - 1`, `sentinel = 0xFFFFFFFF`, `u32_pack_wraps_without_bound`, `u32_chunked_dispatch_eq_host_sequential`).
  - Verified live on **real Apple M4 Max GPU hardware** (`bench_gpu_metal_live.m`: `try`/`?:`/`fold` 0-iter short-circuit/`MIN % -1 = 0` + 20×4,096-lane `atomic_fetch_min_explicit` returning lane 5 `Overflow`) and exhaustively across **262,144 `(vector, chunk_max, order)` boundary cases** (`bench_gpu_u32_pack.c`).
  - `docs/plans/error-model.md` amended under owner co-authorship mandate: nominal `error type` declaration (Cardelli POPL 1997, fixing `Fail<string>` examples to `ParseError` and preserving non-error `Search<T>` aborts), unified drop spellings, GPU preconditions (`entries.rs:46,151-163`, `gpu_runtime.c:231-240`, barrier-free SIMT invariant, scalar-only GPU user aborts with no `finally`), and 15 verified peer-reviewed papers (`scholarly-foundations.md`).
