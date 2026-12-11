# Reproducible Empirical & Formal Evidence Corpus — `[ERR-MODEL-OPEN]`

Run everything in one command (compiles temporary binaries strictly into `$TMPDIR`, never into git):

```bash
./docs/research/error-model-evidence/run_all.sh
```

**Evidence rule:** Zero appeals to existing Osprey specs or docs (assumed flawed). Every verdict below is backed strictly by (1) Lean 4 kernel-checked theorems (`ErrorModelProofs.lean` + `LossyCounterProofs.lean` + `Draft7AdversarialProofs.lean` + `GpuTryProofs.lean` + `TrySurfaceProofs.lean` = **132 `theorem` declarations**, zero `sorry`, zero custom axioms — note: proved over abstract checker/runtime/GPU operational models, not yet tied to emitted LLVM/Metal IR), (2) **23 live `osprey 0.39.1` probes + 1 Apple `xcrun metal` shader check + 262,144-case `bench_gpu_u32_pack.c` boundary suite** across `--memory=gc`, `--memory=arc`, `--memory=ownership`, `--target=wasm32`, `OSPREY_GPU=metal|host`, Python, and TypeScript flavors, (3) reproducible ARM64/wasm32 C/LLVM microbenchmarks (`bench_memory_modes.c`, `bench_killers.c`, `bench_wasm32.c`), and (4) **14 peer-reviewed PL/compilers/GPU papers** cataloged in [`scholarly-foundations.md`](scholarly-foundations.md).

---

## 1. Verdict Matrix for All 13 `[ERR-MODEL-OPEN]` Approaches

| Id | Verdict | Reproducible Proof / Counterexample |
|---|---|---|
| **`sticky-fault`** & **`sticky-polled`** | **REFUTED** | `bench_killers.c`: mutual recursion `even(INT64_MIN)` / `odd` has NO loop back-edge and NO self-recursion -> sets sticky fault on step 1, wraps to `INT64_MAX`, and runs `100,000` capped unchecked steps (true bound `9.22e18`). Straight-line `(-2) - INT64_MAX` wraps to `+9223372036854775807` bytes (+9.22 EiB OOM) before any loop back-edge. Lean 4 theorem `sticky_polled_mutual_runs_past_fault` (zero axioms). |
| **`direct-jump`** (`_setjmp`/`_longjmp`) | **REFUTED** (for `arc`, `ownership`, `wasm32`, `-O2` safety) | `bench_memory_modes.c` (`fib(38)` with **1 owned slot** — not 0-slot scalar `fib`): `--memory=arc` + `unwind.rs` `owner_frame_push/pop` is **`4.71×` slower** (`0.4052s` vs `0.0860s`), and even fully inlined owner frames are **`2.42×` slower** (`0.2078s`). Region entry is `2.28ns` vs `0.41ns` (`5.50×` slower than `ctx*`). `bench_killers.c`: non-volatile local under `clang -O2` prints `expected=42, observed=0 (CLOBBERED/UB!)` (ISO C11 §7.13.2.1p3). Unavailable on `wasm32`. Only fast (`1.02×`) on native `--memory=gc` alone. |
| **`slot`** (bare `__thread` TLS) | **REFUTED** (replace with `ctx*` param in GC-scanned `HandlerStack`) | `bench_memory_modes.c`: bare `__thread` TLS costs **`1.52×`** (`0.1304s`) due to macOS ARM64 `__tlv_bootstrap`. Worse, `effects_scanned.h` wraps only `malloc`/`realloc`/`free` (`osp_mem_scanned_alloc`), NOT bare `__thread` globals -> GC UAF if GC runs during `finally`. Passing `HandlerStack *ctx` in register `x0` (`ctx*`, Xie & Leijen ICFP 2021) drops cost to **`1.04×`** (`0.0892s`), is GC-scanned automatically, works on `gc`/`arc`/`ownership`/`wasm32`, and uses existing `Val.ptr` + `load`/`store` in `LlvmSubset`. |
| **`pair-return`** (`{value, tag}` on every fn) | **REFUTED** | `bench_memory_modes.c`: **`1.26×`** on scalar `fib(38)` (`0.1028s` vs `0.0877s` for `ctx*`). `bench_killers.c`: adding a tag to a 16-byte `Vec2 { int64_t x, y }` spills it to 24-byte `sret` memory -> **`2.32×` slower** (`0.1704s` vs `0.0733s` for `ctx*`). On live `wasm32-wasmtime`, `pair-return` is the slowest lowering (`1.30×` vs `0.98×` `global-slot`). |
| **`total-arith`** (unbounded `int` + defined `x / 0`) | **REFUTED** | `bench_killers.c`: tagged small-int/BigInt on 100M array sum is **`5.56×` slower** than wrap-SIMD (`0.0521s` vs `0.0094s`) and **`2.03×` slower** than checked `i64` (`0.0257s`). Breaks `--memory=ownership` scalar `int` copy semantics (any `int` may box to heap) and cannot run in Metal/OpenCL kernels. Lean 4 theorem `total_arith_div_zero_collapses`: defining `x / 0 = 0` makes `fpDiv(0, 5) = 0 = fpDiv(5, 0)` permanent. |
| **`answer-rule`** (magic compiler `Result` wrap on every abort handler) | **REFUTED** (hurts AE usefulness; subsumed by `sealed` + open `control abort -> never`) | Lean 4 theorem `standard_abort_types_both_result_and_early_exit`: uniform `control abort -> never` + standard `return` clause types BOTH `attempt() -> Result<T, ArithFault>` AND non-error early exit (`Search.found : fn(T) -> never` -> `Option<T>`) AND mixed value+abort effects, whereas `answer-rule` forces early-exit search to return `Error(found)` and breaks `return` clauses. |
| **`lossy-marker`** (undischargeable row marker on defaults) | **REFUTED** (pure Rice's theorem: false negatives AND false positives) | Lean 4 kernel proofs (`rule3_laundering_bypass_unmarked`, `rule3_cons_nil_discard_collapses`, `rule3_unit_empty_catch_silences_effect`, `rule3_http_response_false_positive`, `injective_result_to_T_no_collapse`, `lossy_syntactic_bypass`): narrow syntactic rules are bypassed unmarked (`Result -> Option -> 0`, `[v]`/`[]` -> `sum`, `Error _ => ()`), while wide constructor-head rules false-positive on injective mappings (`HttpResponse { status: 404 }`, `tagParity`, `ok`/`err` strings). With zero back-compat, **delete `?:` syntax outright** instead of keeping `?:` behind a leaky row mark. |
| **`nonzero-type`** (`NonZeroInt` divisor type) | **REFUTED** (as primary model; useful only as optional refinement) | Lean 4 theorem `nonzero_not_closed_and_still_overflows`: `NonZeroInt` is NOT closed under `+`, `-`, `%`, or `intDiv`, AND `intDiv(I64_MIN, NonZeroInt(-1))` still overflows `i64`; and it solves nothing for `+`, `-`, `*`, unary `-`, `abs`, or sized narrowing conversions. |
| **`proved-total`** (ad-hoc Rust discharge rules) | **CURRENT IMPLEMENTATION REFUTED** (must be kernel-proved per bit-width) | **Live zero-day bugs in shipped `osprey 0.39.1`!** `probes/kill_proved_total_intdiv_i8.osp` compiles with NO `Arith.overflow` handler and crashes at runtime (`rc=1: unhandled effect: Arith.overflow`). `probes/kill_proved_total_abs_i8.osp` compiles with ZERO handlers and silently prints `abs(-128:int8) = -128`. Root cause: `arithmetic.rs:363,374` checks `!= i64::MIN` regardless of width (`int8`). Lean 4 theorem `proved_total_i8_unsound` (refutation) & `widening_i32_mul_total` (sound kernel-proved rule). |
| **`scoped-arms`** (resumable substituting arms via tunneling/caps) | **REFUTED** | Lean 4 theorem `tunneling_captures_monomorphic_arith`: under Zhang & Myers (POPL 2019), an effect tunnels ONLY past polymorphic handlers; ambient `Arith` is concrete in `settle`'s row, so `wrapping(|| => settle(ledger))` still captures and corrupts `settle`. Live probe `probes/probe_instance_cap.osp` also shows capability parameters fail in `osprey 0.39.1` (`cap is not a capability: its type is t3`). |
| **`restarts`** (Pitman 2001 named recoveries on `Arith`) | **REFUTED** (for `Arith`/errors; ordinary value effects suffice for domain requests) | Offering a `wrap` restart on `+` reintroduces the same dynamic-scoping corruption (`wrapping(|| => settle(ledger))`) AND requires live stack-frame preservation (`effects_coro.c` pthread = `19.82 µs/region`, rejected on `wasm32` and `--memory=ownership`). |
| **`reflecting-result`** (`+` returns `Result`, compiler auto-reflects) | **OBSERVATIONALLY DISTINCT** (un-reflected = `#187` bloat; always-reflected = `sealed`) | Lean 4 theorem `reflecting_vs_sealed_observational_diff`: first-class `Result` evaluates both operands of `pair(checkedAdd(a,b), checkedAdd(c,d))` (observing both errors) and heap-allocates `@osp_alloc_tagged`; always-reflected short-circuits on the first error and IS `sealed` (Filinski POPL 1994 reify/reflect). Explicit `reflect(r)` on `Result` is orthogonal sugar. |
| **`sealed` + uniform `control abort -> never` + `ctx*` bubbling** | **SURVIVOR** (with 3-memory-mode specialization & Lean proofs) | Survives ALL benchmarks (`1.04×` on `fib(38)` with 1 owned slot, `0.41ns` region entry, `0.0762s` on 16B `Vec2`), ALL targets (native + `wasm32` + GPU via existing `gpu*` `Result`), ALL 3 memory modes (`gc`/`arc`/`ownership`), keeps AE 100% first-class (`control abort -> never` + standard `return` clause), and fits `LlvmSubset` (`Val.ptr` + `load`/`store`). **Watch item:** `CheckedAddTco.lean` (`checkedAdd_payload_breaks_tco` proves reassociation is unsound if `Overflow` carries `(lhs, rhs)`). |

---

## 2. Empirical Memory-Mode Matrix (`gc` vs `arc` vs `ownership`) — Live `osprey 0.39.1`

Measured by `run_all.sh` on `osprey 0.39.1` (`arm64 / Darwin 25.6.0`, `clang 23.1.7 -O2`, `Lean 4.25.0`):

| Capability / Operation | `--memory=gc` | `--memory=arc` | `--memory=ownership` | `--target=wasm32` |
|---|---|---|---|---|
| Mixed `[fn(x)=>x+1, fn(x)=>wrapAdd(x,1)]` (`probe_ho_abi.osp`) | PASS (`42 42 6 6 11 11`) | PASS (`42 42 6 6 11 11`) | PASS (`42 42 6 6 11 11`) | PASS |
| `control once` (`probe_control_once.osp`, `effects_coro.c` pthread) | PASS (`Error(zero)`) | PASS (`19.82 µs/region`) | **REJECTED** (`second owner`) | **REJECTED** (no stack-switch) |
| `control many` (`probe_control_many.osp`, `Many__Jump` CPS) | PASS (`30`) | PASS (`30`) | **REJECTED** (`second owner`) | PASS |
| `ctx*` bubbling (`fib(38)`, 1 owned slot) | **`1.04×`** (0 slot drops on exit; GC-scanned `HandlerStack`) | **`1.04×`** (inline `%arc.sN` `osp_release` on exit; **eliminates `4.71×` `unwind.rs`!**) | **`1.04×`** (inline `%arc.sN` `osp_ownership_free`; linear single-owner payload move) | Supported (plain ptr load/store) |
| `_setjmp`/`_longjmp` (`fib(38)`, 1 owned slot) | `1.02×` (0 owner frames; still C11 UB w/o volatile) | **`4.71×`** (`unwind.rs` push/pop) / **`2.42×`** (inlined) | **`4.71×`** + breaks zero-runtime ownership | **UNSUPPORTED** |

### Live `wasm32` (`wasmtime` Cranelift JIT, `fib(36)` with 1 owned slot — `bench_wasm32.c`)

| Lowering | Time (best of 3) | Ratio vs Today | Notes |
|---|---:|---:|---|
| `run_today` (cold handler call, 1 slot) | `0.0844 s` | `1.00×` | Baseline |
| `run_global_slot` (single-threaded linear-mem global) | **`0.0828 s`** | **`0.98×`** | Zero TLS lookup on single-threaded `wasm32` |
| `run_ctxptr` (explicit `ctx*` local 0) | `0.1074 s` | `1.27×` | Uniform with native `ctx*` |
| `run_pair_return` (`{i64, i8}` aggregate return) | `0.1122 s` | `1.33×` | Slowest on `wasm32` (shadow-stack `sret`) |
| `run_pure` (pure direct call, no check / no `ctx*`) | **`0.0460 s`** | **`0.55×`** | Confirms pure direct calls pay zero tax |

### Still Open for Productive Design Discussion (Not Eliminated)

1. **`ctx*` (native) + `global-slot` (`wasm32`) vs native `--memory=gc` `direct-jump`**: `ctx*` is `1.03×` on ARM64 across `gc`/`arc`/`ownership` and `5.5×` faster on region entry (`0.43ns` vs `2.34ns`), while `global-slot` is `0.98×` on `wasm32` — both share the EXACT same exit-path / `LlvmSubset` proof shape!
2. **`sealed` + open `control abort -> never` vs `answer-rule`**: Sealing `Arith` (only `attempt() -> Result` handles it) gives `answer-rule`'s anti-substitution guarantee for arithmetic while leaving general `control abort -> never` + `return` clauses completely intact for AE (early-exit search, parsers, coroutines).
3. **Explicit Filinski `reflect`/`reify` bridge** (`attempt` reifies `![Arith]` -> `Result`; optional `reflect(res)` lifts `Result<T, E>` into `![Fail<E>]`) vs `use x <- andThen(...)`.
4. **Kernel-proved `proved-total` (per bit-width!) + optional `NonZero` refinement**: Fixing `arithmetic.rs:363,374` and adding kernel-verified widening/path-sensitive totality (`widening_i32_mul_total`, `match b { 0 => ...; _ => ... }`) eliminates boilerplate safely without changing the core error model.
5. **`ArithFault` payload `{ op }` vs `{ op, site, lhs, rhs }`**: Both `(lhs, rhs)` (`checkedAdd_payload_breaks_tco`) AND `{ op, site }` (`checkedAdd_site_breaks_tco`) break `CheckedAddTco.lean` accumulator reassociation. Switching payload detail by build mode (`kind` in release, `full` with 1 `tco.rs` guard in debug) avoids the tradeoff cleanly (see `switching-seams.md`).
6. **Opt-in `--lossy=allow|warn|error` lint vs `lossy<E>` row marker**: Even widened Draft 5 Rule 3 (`b11370749`) is refuted in BOTH directions — bypassed unmarked by `Option` laundering (`rule3_laundering_bypass_unmarked`), `Cons`/`Nil` list discarding (`rule3_cons_nil_discard_collapses`), and empty `Unit` catches (`rule3_unit_empty_catch_silences_effect`), while false-positiving on `HttpResponse { status: 404 }` (`rule3_http_response_false_positive`) and `tagParity` (`injective_result_to_T_no_collapse`). See `switching-seams.md` for the 4 low-complexity switching seams.

### Why Memory Modes Force Distinct Error-Handling Mechanics

1. **`--memory=gc`**: Tracing GC frees dead stack locals automatically. On abort exit, frames run only `finally` clauses (parking `ctx`'s abort record in a stack local while `ctx` lives in `osp_mem_scanned_alloc` heap). Supports `Result`, `control abort`, `control once`, and `control many`.
2. **`--memory=arc`**: Cannot use `_setjmp`/`_longjmp` + `unwind.rs` (`4.71×` penalty!). Uses `ctx*` bubbling (`1.04×`): each frame's exit path releases its own `%arc.sN` slots via null-checked `osp_release`, parks `(target_base, op_id, payload, drop_fn)` in an ARC-owned local across `finally`, forwards across `effects_coro.c` baton for `once`, and conservatively checks `ctx->target` inside `Many__Jump` (`reuse_tests.rs:100` skips `effect_rows` on `__many*` helpers!).
3. **`--memory=ownership`**: Empirically rejects `control once` and `control many` (`[MEM-OWNERSHIP-STATIC]`). Has ZERO refcounts (`osp_ownership_free` only). Therefore `--memory=ownership` supports **`Result<T, E>`** (linear single-owner move) + **linear `control abort -> never`** (`ctx*` bubbling with inline `osp_ownership_free` on `%arc.sN` slots, single-owner linear move of abort payload into `ctx->payload` consumed once by the handler, ZERO runtime `owner_frame_push/pop`), while keeping `control once`/`control many` explicitly restricted to `arc`/`gc`.

---

## 3. Formal Kernel-Checked Proofs (132 Theorems Across 5 Lean 4 Files)

All **132 `theorem` declarations** (**25** in `ErrorModelProofs.lean` + **8** in `LossyCounterProofs.lean` + **19** in `Draft7AdversarialProofs.lean` + **38** in `GpuTryProofs.lean` + **42** in `TrySurfaceProofs.lean`) verified under `Lean 4.25.0` (`run_all.sh`, exit code 0) with **zero `sorry`** and **zero custom axioms** (built-in `propext`, `Classical.choice`, `Quot.sound` only, audited by `#print axioms`):
1. `checkedAdd_payload_breaks_tco` — refutes `CheckedAddTco` reassociation when `Overflow` carries `(lhs, rhs)`
2. `proved_total_i8_unsound` — proves `arithmetic.rs:363,374` (`!= i64::MIN`) is unsound for `int8`
3. `widening_i32_mul_total` — positive kernel-verified totality rule (`int32 * int32 -> int64`)
4. `nonzero_not_closed_and_still_overflows` — refutes closure & overflow safety of `NonZeroInt`
5. `lossy_syntactic_bypass` — refutes syntactic `lossy-marker`
6. `lossy_semantic_overtaint` — refutes undischargeable semantic `lossy-marker`
7. `injective_result_to_T_no_collapse` — `tagParity` (`2*v` vs `1`) is `Result Int E -> Int` with zero collapse
8. `sticky_polled_mutual_runs_past_fault` — refutes `sticky-polled` on mutual recursion
9. `total_arith_div_zero_collapses` — refutes totalized `x / 0 = 0`
10. `tunneling_captures_monomorphic_arith` — refutes `scoped-arms` tunneling on ambient `Arith`
11. `reflecting_vs_sealed_observational_diff` — proves observational split between value `Result` and short-circuiting abort
12. `abort_never_no_resume` — proves `control abort -> never` bans mid-expression continuation
13. `standard_abort_types_both_result_and_early_exit` — proves uniform `control abort -> never` + `return` clause strictly dominates `answer-rule` without crippling AE
14. `abort_exit_zero_leaks_exact_frees` — null-checked slot release leaves 0 live slots on abort exit
15. `abort_exit_zero_double_frees` — repeated abort cleanup frees nothing
16. `target_id_respects_mask` — activation-ID lookup honors `mask` entries
17. `target_id_respects_instance` — activation-ID lookup isolates distinct `instance` capabilities
18. `rule3_laundering_bypass_unmarked` — refutes Draft 5 `b11370749` Rule 3 via `Result -> Option -> 0` (both steps exempt!)
19. `checkedAdd_site_breaks_tco` — refutes Draft 5 `b11370749` Rule 5 (`{operation, site}` still breaks `CheckedAddTco.lean` on 2-site recursion)
20. `rule3_cons_nil_discard_collapses` — refutes Draft 5 `b11370749` Rule 3 via `Cons`/`Nil` (`[v]` vs `[]`) -> `sum` collapsing `[Error e]` to `0` unmarked
21. `rule3_http_response_false_positive` — refutes `error-model.md:100` ("marked implies collapse"): `HttpResp(200, s)` vs `HttpResp(404, e)` share one constructor yet never collapse
22. `rule3_unit_empty_catch_silences_effect` — refutes Draft 5 `b11370749` Rule 3 `Unit` exemption: `match r { Success v => log(v); Error _ => () }` is unmarked yet swallows every `Error`
23. `reflect_shared_string_accidental_capture` — proves shared ambient `Fail<String>` lets an inner `attempt` steal an outer callback's `reflect` error (Zhang & Myers POPL 2019); distinct lexical capability instances prevent it
24. `fiber_row_at_spawn_unsound` — refutes Draft 6 (`4bcad1b44`) fiber rule ("row at `spawn`, fault at `await`"): `attempt(fn() => spawn ...)` pops its handler on return, leaving `await(f)` in empty-row `main` with `handlers = []` (`resolveTarget = none`, unhandled abort crash); paired with live `0.39.1` heap-UAF probe `probes/kill_fiber_escape_uar.osp` (`gc`: `msg=LIVE_HEAP_UAF`, `arc`/`ownership`: `(null)`)
25. `generative_decl_no_capture` — proves Draft 7 (`8af167329`) Rule 5: generative effect declarations keyed by `declId` isolate two libraries declaring the same surface name `Fail` (`declA ≠ declB`), so B's handler never captures A's perform
26–33. `LossyCounterProofs.lean` (OspreyClaude2): `guarded_collapses`, `identity_eliminator_always_collapses`, `nonidentity_eliminator_still_collapses`, `distinct_constructors_never_collapse`, `same_name_other_declaration_never_captures`, `other_library_handler_leaves_it_unhandled`, `many_spanning_finally_releases_twice`, `many_inside_finally_releases_once`
34–48. `Draft7AdversarialProofs.lean` (NeonFx, closing Round 8–9 adversarial & multishot findings from `NeonFx`, `OspreyPi5`, `OspreyPi6`, `OspreyPi7`, `OspreyCodex8765`):
    - Rule 5 (second-class capabilities): `non_capture_closed_closure_dangles`, `second_class_capture_closed_no_dangling_perform`
    - Rule 4 (`finally` env release & `once` abandonment): `finally_env_abort_leaks_without_edge`, `finally_env_exact_once_with_abort_edge`, `once_abandon_body_finally_abort_forwarded`
    - Rule 11 (multishot `control many` × abort / `attempt` / `finally`): `many_post_arm_drop_skips_on_abort`, `many_pre_arm_guard_exact_once`, `many_finally_skips_on_abort_without_hook`, `many_finally_runs_exact_once_with_abort_hook`, `many_reinstalled_abort_bypasses_return_clause`, `many_outer_abort_stops_later_branches`
    - Rule 7 (value-based catch-all ban): `rule7_value_check_rejects_iff_unwritten_failure_reachable`, `rule7_accepted_match_forbids_unwritten_failure_drop`
    - Rule 10 (GPU host=device lowest-failing-index parity): `gpu_lowest_failing_index_host_eq_device`, `gpu_two_lane_div0_overflow_gives_div0`
49–86. `GpuTryProofs.lean` (NeonFx, **38 `theorem` declarations**, ZERO `sorry`, ZERO custom axioms — formal disproof of `8edccd8f6`'s naive GPU lowering + ironclad host-device bisimulation across ALL 4 GPU combinators + portable chunked `UInt32` `atomic_min` closing `OspreyPi5`'s wrap/sentinel counterexample):
    - Disproof of `8edccd8f6` (`gpu_device_lib.metal:12-15`): `gpu_8edccd8f6_nonsticky_overwrites_first_fault` (zero axioms), `gpu_8edccd8f6_unshortcircuited_loop_enters_on_fake_zero` (zero axioms)
    - Host–GPU bisimulation across nested `try`, `?:`, `match Result`, `if`, `let`, `gpuGet`, float `/` & `%`, `fold(range)`, and scoped scalar user aborts: `gpu_try_exact_host_equivalence`, `gpu_try_elvis_contains_arith_locally`, `gpu_try_never_swallows_user_abort`
    - Finite-width portable 32-bit chunked `atomic_min` (`chunk_max = 2^30 - 1`, `sentinel = 0xFFFFFFFF`, Metal 1.0+ & OpenCL 1.1+): `u32_pack_wraps_without_bound` (reproduces `OspreyPi5`'s wrap & sentinel collision), `u32_pack_toNat_eq`, `u32_pack_lt_sentinel`, `u32_pack_strictly_monotone`, `u32_unpack_pack_roundtrip`, `u32_chunk_dispatch_eq_hostMapLoop`, `u32_chunked_dispatch_eq_host_sequential`, `reduceAtomicMin_swap`
    - All 4 GPU combinators with structured `if (lane_fault != 0) break;`: `gpu_atomic_min_dispatch_eq_host_sequential` (`gpuMap`), `gpuFold_with_break_eq_hostFold`, `gpuScan_with_break_eq_hostScan`, `gpuFilter_with_break_eq_hostFilter`
87–128. `TrySurfaceProofs.lean` (OspreyClaude2, **42 `theorem` declarations**, ZERO `sorry`, ZERO `native_decide`): surface parser/typechecker/row soundness (`sound`, `accepted_program_returns_a_value`), `try` precedence A vs B (`A_limit_accepted`, `B_limit_rejected`, `precedence_dispute_never_runs_wrong`), fault kinds, and strict error-case matching (`new_case_breaks_every_strict_match`, `strict_match_runs_the_named_arm`).

## 4. Round 8–9 Live Probes Added to `probes/` (All Run by `run_all.sh`)

| Probe | Rule / Target | Measured Live Result (`osprey 0.39.1`, `run_all.sh`) |
|---|---|---|
| `kill_instance_site_collision.osp` | Rule 5 (`handler_scope.rs:123-126` source-site capability identity, OspreyPi6) | `--run --memory=arc` and `--memory=gc` **TYPE-CHECK with 0 errors and CRASH at runtime** (`unhandled effect: Fail.die`) because two calls to `make()` share `#line:col`! Closed by Rule 5 second-class discipline + fresh runtime activation ID per handler entry |
| `kill_arith_min_rem_neg1.osp` | Rule 3 (`arithmetic.rs:189-203` signed `MIN % -1`, OspreyPi5) | `--run --memory=arc` prints `i8=0 i16=0 i32=0` (caught an earlier Draft 7 Rule 3 typo; Rule 3 @ `dbe4e5a4b` now specifies `MIN % -1 = 0` mathematically) |
| `kill_arith_float_rem_zero.osp` | Rule 3 (`arithmetic.rs:161-164` float `% 0.0`, OspreyPi5) | `--run --memory=arc` prints `frem=100.0` under `divideByZero => 100.0` only (raises `DivideByZero` instead of `RemainderByZero`) |
| `kill_gpu_host_metal_split.osp` | Rule 10 (GPU Metal vs Host fallback) | `OSPREY_GPU=metal` -> `GPU_ERR kernel: osprey_kernel_0: integer overflow`; `OSPREY_GPU=host` -> `HOST_OVERFLOW` + `GPU_OK len=1` (disagrees with Metal; under abort-mode skips `operation.finish`) |
| `kill_gpu_fault_overwrite.osp` | Rule 10 (`8edccd8f6` non-sticky `gpu_device_lib.metal:12-15,60`) | Live Apple M4 Max Metal: `intDiv(10, 1 + MAX)` reports **`remainder by zero`** (`osprey_add` returns fake `0`, `osprey_div` overwrites `FAULT_OVERFLOW` with `FAULT_REMAINDER_BY_ZERO`!) and `10 / (1 + MAX)` reports **`division by zero`** instead of `Overflow` |
| `verify_gpu_try_metal.metal` | Rule 10 (Apple Metal shader verification) | `xcrun -sdk macosx metal -c` exits 0 with 0 warnings: thread-private (`thread uint *`) sticky-first fault word + kernel-internal `ResultI64` + O(1) 4-byte `atomic_fetch_min_explicit` compiles cleanly (whereas `8edccd8f6`'s `device ulong *` fails Apple Metal compilation on `&local_fault`) |
| `kill_rule7_ast_patterns.osp` | Rule 7 (5 `osprey-ast` `Pattern` forms) | Prints `open=0 annot=0 adt=0 list=0 bare=0` (all 5 silently drop `Error` to `0` on `0.39.1`) |
| `kill_spawn_flavor_syntax.py` | Rule 8 (Python `spawn` thunk semantics) | `--check` rc=1: `` `int` is not a function `` (proves `spawn(work())` vs `spawn(lambda: work())`) |
| `kill_ts_failure_switch.ts` | Rule 7 (TypeScript `case "error":` lowering) | `--run` rc=0 prints `0`; `statements.rs:461-464` lowers unread failure case to `Pattern::Binding("Error")` |
| `kill_finally_abort_env.osp` | Rule 4 (`finally.rs:54-58` ARC env release) | `--run --memory=arc` prints `result=77`; emitted LLVM IR confirms `%__env` is not in `%arc.unwind.slots` and releases only on normal fallthrough |
| `probe_many_arith_inner.osp` | Rule 11 (`Arith` inside `many`) | `gc`/`arc` -> `inner=-95` (faked `-1` leaks into good branch); `ownership` -> rc=1 (`__manyAnswer` second owner); `wasm32 --check` -> ok |
| `probe_many_arith_outer.osp` | Rule 11 (`Arith` outer over `many`) | `--check` rc=1: `Arith.remainderByZero ... must not run twice` |
| `probe_many_finally_twice.osp` | Rule 11 (`many` spanning `finally`) | `gc`/`arc` -> `out=15 acquired=1 released=2` (double release); `ownership` -> rc=1 |
| `probe_many_resume_escape.osp` | Rule 11 (`resume` capture ban) | `--check` rc=1: `` `resume` is only meaningful directly inside such an arm, not at top level or in a lambda body `` |
