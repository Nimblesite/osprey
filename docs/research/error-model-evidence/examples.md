# Error model examples — [ERR-MODEL-SEVEN-EXAMPLES]

The Osprey snippets use the proposed syntax in the [plan](../../plans/error-model.md). The proof and benchmark commands below run today. Release probes show current compiler behavior.

## One recovery boundary for a whole expression

```osprey
fn evenlyDivisible(total, parts) = try total % parts == 0 ?: false
fn quotient(total, parts) = try intDiv(total, parts)
fn isExpected(total, parts, expected) = (try intDiv(total, parts)) == expected
```

- `evenlyDivisible(10, 5)` gives `true`, `evenlyDivisible(10, 3)` gives `false`, and `evenlyDivisible(10, 0)` deliberately defaults to `false`.
- `quotient(10, 0)` gives `Failure` with `DivideByZero`. The caller can distinguish it from a legitimate quotient of zero.
- Parentheses in `isExpected` keep the comparison outside `try`. Its `expected` argument is a `Result`. [Parser and evaluation model](TrySurfaceProofs.lean)

## Adding a failure case forces a decision

An exported `LoadError` starts with `NotFound` and `Parse`. When it gains `Timeout`, turn the same consumer into three compiler cases.

| Consumer | Required result |
| --- | --- |
| Names `NotFound` and `Parse` | Reject and name `Timeout` |
| Names `NotFound` and `Parse` and has a wildcard | Reject because `Timeout` reaches the wildcard |
| Names `NotFound`, `Parse`, and `Timeout` | Accept and run the named arm |

Run `bash docs/research/error-model-evidence/probes/cross_module_exhaustiveness.sh` to see the provider evolve in a temporary project. Set `OSPREY_BIN` to run the same check with a compiler built from source. On 0.39.2, Default, ML, and Python all reject the missing case, print `something else` through a wildcard, and print `timeout` once the arm is named. TypeScript needs explicit imports for the case constructors as well as the type. With those imports, the unchanged switch reports the missing case, a switch with `default` is rejected, and the named repair prints `timeout`. The compiler assembles these sources together. The implementation gate still needs nominal error declarations, strict wildcard rejection, and a rebuild against an updated provider interface. [Cross-module probe](probes/cross_module_exhaustiveness.sh)

## Branch-local errors and fiber deadlines

```osprey
effect Choose { control many pick: fn() -> bool }
fn divisor() = if perform Choose.pick() { 0 } else { 2 }
fn both() = handle Choose { pick => listConcat(resume(true), resume(false)) }
            in [try intDiv(10, divisor())]
```

`both()` preserves the failure of the first branch and the value `5` of the second. The outer handler combines ordinary values and each branch keeps its own arithmetic result.

The [branch model](EffectRowSoundness.lean) also runs the two choices inside a fiber with a fallback, yielding `(0, 5)`. Moving an abort handler outside the multishot handler instead makes the first abort end the whole expression. The later branch never runs. The [cross-rule gate](verify_osprey_kernel.sh) replays all three results in Osprey's GC, ARC and WebAssembly kernels.

The release compiler already runs multishot handlers. The live probes below exercise the same placement choices with the features 0.39.2 ships. [Evidence runner](run_all.sh)

| Release probe | GC, ARC and Wasm | Ownership |
| --- | --- | --- |
| [Resume two ordinary branches](probes/probe_control_many.osp) | `30` from `10 + 20` | Compile error |
| [Put a value-substituting arithmetic handler inside the captured region](probes/probe_many_arith_inner.osp) | `inner=-95` from `(-1 × 100) + 5` | Compile error |
| [Acquire once, then capture across cleanup](probes/probe_many_finally_twice.osp) | `out=15 acquired=1 released=2` | Compile error |

Draft 7 preserves both branch outcomes in the second example and rejects the capture itself in the third. When the handler sits wholly inside the cleanup region, both resumptions can finish before the surrounding resource is released once. Affect and control-flow linearity give formal accounts of the interaction between resumption and affine resources. [Cleanup model](LossyCounterProofs.lean) · [Affect, POPL 2025](https://iris-project.org/pdfs/2025-popl-affect.pdf) · [Soundly Handling Linearity, POPL 2024](https://arxiv.org/abs/2307.09383)

### Fiber timeout boundaries

| Work | Result or compiler decision |
| --- | --- |
| `await(spawn try intDiv(10, 0))` | `Result<int, ArithFault>` containing `DivideByZero` |
| `spawn(deadline: d) try scanUntilReady()` for a `div` worker | `Fiber<Result<Result<T, ArithFault>, DeadlineExceeded>>` |
| Resume one saved copy at tick 9 with deadline 10 | The copy can resume |
| Resume it at tick 10 with one step of budget left | The guard rejects the resume and the fiber can start cleanup |
| Commit a normal return at tick 9 and finish cleanup at tick 10 | The original result survives cleanup |
| A timed worker attempts to commit a normal return at tick 10 | Cleanup ends with `DeadlineExceeded` |
| An ordinary untimed worker resumes a copy at the same clock reading | Resumption proceeds using its ordinary execution budget |
| Put an unbounded loop in the handler arm or its cleanup | The checker must reject the declaration |
| At tick 10, an expired worker has one saved copy and no work steps left. Each service interval is at most 2 ticks | It cancels, releases the copy and finishes with `DeadlineExceeded` by tick 16 |
| The same worker gets no service | It can still be running at tick 111, or any later tick |

Run the Lean examples with `lake build FiberDeadlineService` followed by `lake env lean ../../../../../docs/research/error-model-evidence/probes/ResumeAtDeadline.lean` from `src/toolchain/benchmarks/proof/tools`. The elapsed-time example assumes a bound on scheduling, blocked time and step execution. [Deadline examples](probes/ResumeAtDeadline.lean) · [Service model](../../../src/toolchain/benchmarks/proof/tools/FiberDeadlineService.lean)

## Host and GPU return the same fault

| Kernel workload | Required result |
| --- | --- |
| `intDiv(10, 1 + MAX)` | `Overflow` from evaluating the divisor |
| `try (10 % 0) ?: 42` | Value `42` with the fault handled locally |
| Lane 0 divides by zero while lane 1 overflows | `DivideByZero` regardless of completion order |
| A fault occurs at the boundary between two dispatch chunks | Ordered merge chooses the lowest failing input index |

The Metal benchmark runs those correctness checks on device, exercises scheduling with twenty 4,096-lane dispatches, and benchmarks **8,388,608 parallel lanes (~335 MB I/O)** directly on Apple M4 Max Metal GPU hardware (`GPUStartTime`..`GPUEndTime`, best of 7 runs after 2 warmups, bit-exact checksum `138835867774` matched to CPU). The C oracle checks chunking and fault-order agreement across 262,144 cases.

```osprey
// Rule 10: GPU `try` + `?:` + short-circuiting `fold` — exact Host parity, 4 bytes fault VRAM.
fn portfolioRisk(prices: GpuBuffer<int>, shares: GpuBuffer<int>, nav: GpuBuffer<int>) =
    gpuMap(prices, fn(p, idx) =>
        let notional = try (p * gpuGet(shares, idx)) ?: 0
        let ratio    = try intDiv(notional * 10000, gpuGet(nav, idx)) ?: 0
        ratio)                                         // Result<GpuBuffer<int>, ArithFault>

// Unhandled overflow/div0 inside a kernel aborts that lane cleanly; lowest lane wins via 4B atomic_min.
fn strictScale(xs: GpuBuffer<int>, factor: int, denom: int) =
    gpuMap(xs, fn(x) => intDiv(x * factor, denom))     // Result<GpuBuffer<int>, ArithFault>
```

| Apple M4 Max Metal GPU workload (8,388,608 lanes, `a * b + intDiv(c, d)`) | GPU time | Throughput | Ratio | Fault VRAM |
| --- | ---: | ---: | ---: | ---: |
| `metal-raw-unchecked` (unsafe: wraps on overflow, traps/UB on div0) | 1.160 ms | 7.23 Gelem/s | 1.00× | 0 B |
| `metal-rule10-unhandled-happy` (checked + sticky + 4B `atomic_min`, 0 atomics fired) | 1.276 ms | 6.57 Gelem/s | 1.10× | **4 B** |
| `metal-rule10-try-elvis` (`try (a * b + intDiv(c, d)) ?: 0` per lane) | 1.409 ms | 5.95 Gelem/s | 1.21× | **4 B** |
| `metal-rule10-sparse-32faults` (32 concurrent faults; deterministic lane `7777`, `Overflow`) | 1.152 ms | — | 0.99× | **4 B** |
| `metal-naive-per-lane-faultbuf` (withdrawn `8edccd8f6` `O(N)` fault buffer) | 1.275 ms | 6.58 Gelem/s | 1.10× | **32.0 MB** |

The fault-free checked workload reached **6.57 Gelem/s (1.10× the elapsed time of raw unchecked Metal)** using **4 bytes** of fault VRAM. Separate Metal cases checked selected integer values and lowest-fault ordering against the host. The packing oracle exercises chunk boundaries, and the equivalence models cover a broader set of host and device behaviors. [Metal benchmark](bench_gpu_metal_live.m) · [Packing oracle](bench_gpu_u32_pack.c) · [Equivalence model](GpuTryProofs.lean) · [Osprey-kernel model](ErrorModelKernelProofs.lean)

## Measured lowering costs

These are prototype microbenchmarks from an arm64 macOS run of `./docs/research/error-model-evidence/run_all.sh`. The native and Wasmtime rows use their own baselines. They measure the proposed ABI in isolation.

| Workload | Explicit context | Comparison |
| --- | ---: | ---: |
| Native `fib(38)` with one owned slot | 88.2 ms | 86.3 ms for the benchmark's current-lowering baseline and 413.0 ms for ARC with jump and unwind frames |
| Native handler-region entry, 50 million entries with no fault | 0.41 ns per entry | 2.26 ns with `_setjmp` |
| Native 16-byte return, 100 million calls | 76.3 ms | 178.9 ms with a tagged pair returned through memory |
| Wasmtime `fib(36)` | 105.7 ms | 82.5 ms for the benchmark baseline and 108.8 ms for a tagged pair, with startup included |

The native result favors explicit context over tagged returns and ARC jump frames on these workloads. The Wasmtime baseline is 23.2 ms faster than the prototype context path, so retain that comparison when measuring implementation builds. [Native ABI](bench_memory_modes.c) · [Aggregate return](bench_killers.c) · [WebAssembly](bench_wasm32.c) · [Generalized Evidence Passing, Xie and Leijen](https://doi.org/10.1145/3473576)

### One checked expression in four implementations

```osprey
fn price(a, b, c, d) = try a * b + intDiv(c, d) ?: 0
```

The calculation returns `18` for `price(5, 4, -5, 2)`. It returns the fallback on multiplication overflow, division by zero, division overflow, or addition overflow. Even if the final mathematical sum would fit, a failed intermediate operation still triggers the fallback. The Lean theorem proves that the expression and a single failure exit agree in the checked-integer model. A second theorem proves that, for an in-range numerator and nonzero divisor, checking the `INT64_MIN / -1` pair is sufficient. The C runner also checks the boundary cases before timing. [Model and boundary examples](TrySurfaceProofs.lean)

Run `bash docs/research/error-model-evidence/compare/compare.sh` for the C prototype and the available Rust, Swift, and Go toolchains. On Apple M4 Max, a replay on 11 December 2026 took the best of five timed passes over 100 million generated inputs. All four checked implementations produced checksum `17537142575821851062` and `97661` zero outputs.

| Implementation | ns per input |
| --- | ---: |
| C prototype failure exit | 1.19 |
| Rust checked-operation chain | 1.18 |
| Swift reporting-overflow operations | 1.20 |
| Go explicit overflow checks | 4.90 |

Clang's optimized prototype keeps the zero-divisor and minimum-divided-by-minus-one checks ahead of `sdiv`. The multiply and add use overflow intrinsics, and the return joins the scalar success and fallback paths. The quotient guard matters because LLVM leaves both signed division overflow and division by zero undefined. [Prototype source](compare/try_expr.c) · [LLVM signed division](https://llvm.org/docs/LangRef.html#sdiv-instruction)

Run `bash docs/research/error-model-evidence/compare/verify_emitted_price.sh` with the prebuilt Osprey proof runners to regenerate the prototype's LLVM, translate it through MLIR and `ir_lean`, and replay seven boundary cases on the GC, ARC and WebAssembly kernels. The two broken prototypes remove one division guard each and must fail at the corresponding theorem. The proof is over Clang's emitted prototype. The replay includes the valid quotients from dividing the smallest signed integer by `1` and `-2`. The interpreter builds large quotients one bit at a time and replays its equivalence to mathematical truncating division. [Emitted proof](compare/EmittedPriceChecks.lean) · [Verification command](compare/verify_emitted_price.sh)

The current compiler can expose the failing stage with two nested checked operations and a small result sum. The runnable example produces `Exact { value: 18 }`, `ProductOverflow`, `TotalOverflow`, and `TotalOverflow` on GC, ARC, ownership, and WebAssembly. The product-overflow case deliberately subtracts one after a product of `2^63`. The mathematical sum fits. Checked evaluation stops at the multiplication and gives `ProductOverflow`. [Runnable Osprey example](probes/multiply_add.osp)

The countdown exercises a semantic difference. At `n = 50000000`, the C prototype returns zero for the whole expression. The shipped Osprey handler substitutes zero for the division and still adds the product. The runner requires its checksum to be larger by exactly `150000000` and reports those times separately. [Comparison source and runner](compare/compare.sh)

### What each language makes you write for that line

The four programs in [compare/](compare/) take the same inputs and use the same overflow and zero-divisor checks. The timed comparison uses checksums. The separate [differential test](differential/run.sh) compares each of 20,736 boundary results. These are the bodies that were compiled and timed.

```osprey
fn price(a, b, c, d) = try a * b + intDiv(c, d) ?: 0
```

```rust
fn price(a: i64, b: i64, c: i64, d: i64) -> i64 {
    a.checked_mul(b)
        .and_then(|p| c.checked_div(d).and_then(|q| p.checked_add(q)))
        .unwrap_or(0)
}
```

```swift
func price(_ a: Int64, _ b: Int64, _ c: Int64, _ d: Int64) -> Int64 {
    let (p, mulOverflow) = a.multipliedReportingOverflow(by: b)
    if mulOverflow || d == 0 { return 0 }
    let (q, divOverflow) = c.dividedReportingOverflow(by: d)
    if divOverflow { return 0 }
    let (s, addOverflow) = p.addingReportingOverflow(q)
    return addOverflow ? 0 : s
}
```

```go
func price(a, b, c, d int64) int64 {
	p, over := mulOverflows(a, b) // 11 more lines, written by hand
	if over || d == 0 || (c == math.MinInt64 && d == -1) {
		return 0
	}
	q := c / d
	s := p + q
	if (p > 0 && q > 0 && s < 0) || (p < 0 && q < 0 && s >= 0) {
		return 0
	}
	return s
}
```

| | Osprey (proposed) | Rust | Swift | Go |
| --- | --- | --- | --- | --- |
| The arithmetic reads as arithmetic | Yes: `a * b + intDiv(c, d)` | No: a chain of method calls and closures | No: one statement per operator | Partly: `/` and `+` survive, the checks do not |
| Forgetting a check | Does not compile: the row still holds `Arith` | Plain `a * b` wraps in release builds | Plain `a * b` ends the process | Plain `a * b` wraps; `c / d` panics |
| Which fault it was | `ArithFault.kind`: `Overflow`, `DivideByZero` or `RemainderByZero` | Gone: `checked_div` gives `None` for a zero divisor and for `MIN / -1` alike | Recoverable, one flag at a time | Whatever the hand-written checks keep |
| Cost per input | 1.54 to 2.62 ns (C prototype of the lowering) | 1.50 to 2.95 ns | 1.54 to 2.70 ns | 5.20 to 10.66 ns |

The claims in the table about the other languages are what their compiled programs here do, plus two documented behaviours: Rust's `checked_div` returns `None` "if `rhs == 0` or the division results in overflow", and Swift's `*` traps on overflow. The Osprey column is the plan's design. Its cost is the C prototype's, because the compiler does not emit `try` yet. On speed the result is a tie with Rust and Swift, within the noise of a shared machine: the proposed line costs what the careful hand-written version costs.

### Against what 0.39.2 makes you write today

```osprey
fn price(a, b, c, d) = {
    handle Arith {
        overflow _ _ _ _ => 0
        remainderByZero _ => 0
    }
    a * b + intDiv(c, d)
}
```

This is [today_handler.osp](compare/today_handler.osp), compiled and run by the same script over a countdown of 100 million calls. It differs from the proposed line in three ways, all measured. It is seven lines against one. It took 38.4 to 41.5 ns per call over three runs, against 0.70 to 1.18 ns for the C prototype of `try` on the identical loop. And it gives a different answer: when the divisor is zero the arm resumes the division with `0` and the product is still added, so the sum is `15000000250000000` where the checked expression gives `15000000100000000`. The gap of `150000000` is exactly the one call where the handler invented an operand, which is the flaw the plan removes. The time is for a released build with its handler-region machinery, measured from process start; it shows the room the new lowering has, not a like-for-like compiler comparison.

### Deep 12-operation arithmetic and Rule 12 loop-poll cost

```osprey
// 12 checked operators in one readable formula — zero intermediate Result plumbing.
fn monster(a, b, c, d, e, f) =
    intDiv(((a * b + c) * (d - e)) % (f + intDiv(a, b - c)),
           (a + b * (c - d)) + (e % f))

fn safeMonster(a, b, c, d, e, f) = try monster(a, b, c, d, e, f) ?: 0
```

Measured by [bench_elegance_perf.c](bench_elegance_perf.c) (`clang -std=c11 -O2`, ARM64 Apple M4 Max, best of 5):

| Workload | Time | Ratio | Notes |
| --- | ---: | ---: | --- |
| 12-op `rule2-try-fused-exit` (10M inputs, `sum=9846`) | 2.67–3.82 ns/call | 1.00× | 1 line of arithmetic, single failure exit |
| 12-op `inlined-Result-chain` (`#187` fully inlined) | 3.55 ns/call | 0.93× | Same speed only with 14 manual `if (!ok)` checks |
| 12-op `un-inlined-Result-chain` (`#187` combinator boundary) | 19.08–32.14 ns/call | 7.16–8.42× | Struct packing + branch across call boundary |
| 12-op `direct-jump (_setjmp)` | 4.65–7.90 ns/call | 1.74–2.07× | C11 UB without `volatile`, no `wasm32`, `4.71×` on ARC |
| Rule 12 algebraic loop (200M iterations) | 1.261 ns/iter | 1.00× | Same loop body with no clock read |
| Rule 12 poll every back edge | 1.270 ns/iter | 1.01× | One relaxed atomic tick read per iteration and one at result commit |
| Rule 12 poll every 64 back edges | 1.266 ns/iter | 1.00× | One relaxed atomic tick read per 64 iterations and one at result commit |

All three loops returned checksum `11511020034248903169`. The benchmark checks a zero-iteration return on either side of the deadline, an expired result after 63 iterations with a 64-iteration poll budget, and expiry at the first scheduled poll. It measures a cached clock read and a branch in a tight loop. Clock acquisition, scheduler wakeup, and cleanup costs require separate measurements.

The emitted-code check runs the every-iteration benchmark worker with clock readings immediately before, at, and after expiry. Every loop cycle and return path after work crosses an unsigned comparison of a fresh clock read against the deadline. The expired edge sets the flag and suppresses the normal result. An empty worker returns its result at tick 9 and reports expiry at tick 10 for a deadline of 10. The replay rejects a version that keeps the final clock load but discards its value, as well as versions that let equality pass, move the loop clock load to the prologue, or omit the final check. [Proof](compare/EmittedDeadlineChecks.lean) · [Replay command](compare/verify_emitted_price.sh)

---

## Application examples for Draft 7

### 1. Financial ledger & layered recovery (Rules 1, 2, 3, 6)

```osprey
// Pure checked arithmetic: no handler boilerplate, no invented numbers, Arith stays in the row.
fn settleLedger(entries: List<int>, feeBps: int) =
    let gross = foldList(entries, 0, fn(acc, x) => acc + x)
    let fee   = intDiv(gross * feeBps, 10000)
    gross - fee                                              // int ! Arith

fn reportSettlement(entries: List<int>, feeBps: int) =
    match try settleLedger(entries, feeBps) {
        Success { value } => "settled ${value} cents"
        Failure { error } => match error.kind {
            Overflow        => "rejected: ledger overflow"
            DivideByZero    => "rejected: zero divisor"
            RemainderByZero => "rejected: zero modulus"
        }
    }

// Layered recovery: inner `?: 1` replaces a bad divisor locally; outer `try` still catches sum overflow.
fn cellRatio(total: int, width: int, row: int, col: int) =
    try intDiv(
        try intDiv(total, row) ?: 1,
        try (col % (try intDiv(width, row - col) ?: col)) ?: 1)
```

### 2. Flat multi-stage domain pipeline with nominal `error type` & user `control abort` (Rules 4, 5, 7)

Instead of nesting five `andThen` closures, declare one nominal `error type` and one module-private `control abort` effect. Every stage stays flat and straight-line, and adding a new error variant (`RateLimited`) breaks every consumer at compile time until explicitly handled:

```osprey
error type OrderError =
    InvalidQty { qty: int }
  | InsufficientFunds { shortfall: int }
  | PricingFault { fault: ArithFault }
  | InventoryTimeout

effect OrderAbort {
    control abort fail(err: OrderError) -> never
}

fn orFail<T>(r: Result<T, OrderError>) -> T ! OrderAbort = match r {
    Success { value } => value
    Failure { error } => perform OrderAbort.fail(error)
}

fn placeOrder(qty: int, unitCents: int, balance: int) -> Result<int, OrderError> =
    handle OrderAbort {
        fail err => Failure { error: err }
        return total => Success { value: total }
    } in {
        let validQty = orFail(validateQty(qty))
        let total    = orFail(mapError(try (validQty * unitCents), fn(f) => PricingFault { fault: f }))
        let receipt  = orFail(debit(balance, total))
        receipt
    }
```

### 3. Module isolation, `mask`, and second-class handler capabilities (Rule 5)

Two libraries declaring `effect Fail<E>` get distinct generative identities, and nested handlers of the same exported effect are kept apart by `mask` or a second-class `handle E as cap` instance that cannot escape its handler (eliminating the live `0.39.2` crash in [kill_instance_site_collision.osp](probes/kill_instance_site_collision.osp)):

```osprey
error type ParseError = BadSyntax { offset: int } | TooLarge
effect ParseFail { control abort die(err: ParseError) -> never }

fn parsePair(a: string, b: string) -> Result<(int, int), ParseError> =
    handle ParseFail as cap {
        die err => Failure { error: err }
        return pair => Success { value: pair }
    } in (parseWith(cap, a), parseWith(cap, b))

// `cap` is second-class (Brachthäuser et al. OOPSLA 2020): may be passed down and used, never returned or spawned.
fn parseWith(cap: instance ParseFail, raw: string) -> int ! cap = match parseInt(raw) {
    Success { value } => value
    Failure { error } => perform cap.die(error)
}
```

### 4. Exact-once `finally` cleanup across GC, ARC & Ownership (Rules 4, 8)

```osprey
// Whether `work(conn)` returns normally, aborts on `Arith`, or aborts on a user effect,
// `releaseConn(conn)` runs once and every live ARC/owned local is freed inline via `ctx*` (zero `unwind.rs` frames).
fn withConnection<T>(pool: Pool, work: fn(Conn) -> T ! Arith) -> Result<T, ArithFault> = {
    let conn = acquireConn(pool)
    try {
        work(conn)
    } finally {
        releaseConn(conn)        // Row must be control-free and `div`-free (Rules 4 & 12)
    }
}
```

### 5. Non-error early exit vs failure effects (Rule 4)

The handler returns an `Option`. The early exit uses the found item, while normal completion uses the handler's return clause.

```osprey
effect Found<T> { control abort hit(item: T) -> never }

fn firstMatch<T>(xs: List<T>, pred: fn(T) -> bool) -> Option<T> =
    handle Found<T> {
        hit item => Some { value: item }
        return _ => None
    } in {
        forEach(xs, fn(x) => if pred(x) { perform Found.hit(x) } else { () })
    }
```

### 6. Structured concurrency & deadline-bounded `div` fibers (Rules 8, 12)

```osprey
// Algebraic worker: zero polls, plain `Fiber<Result<int, ArithFault>>`, one-line fan-out.
fn spawnShare(pair: (int, int)) = spawn try intDiv(pair.0, pair.1)
fn batchShares(pairs: List<(int, int)>) -> List<Result<int, ArithFault>> =
    mapList(mapList(pairs, spawnShare), fn(f) => await(f))

// Diverging (`div`) search: MUST carry a deadline (or `spawnDaemon`), polled at back-edges/calls,
// and returns `Result<Result<Score, ArithFault>, DeadlineExceeded>`.
fn boundedSearch(grid: Grid) -> Result<Result<int, ArithFault>, DeadlineExceeded> =
    await(spawn(deadline: 50ms) try refineUntilConverged(grid))
```

### 7. Site-explicit total arithmetic beside checked defaults (Rule 9)

```osprey
// Intentional wraparound (hashes, RNGs) and saturation (DSP audio) name their policy right at the site:
fn djb2(bytes: List<int>) -> int =
    foldList(bytes, 5381, fn(h, b) => wrapAdd(wrapMul(h, 33), b))      // row: empty (total!)

fn mixSample(left: int16, right: int16) -> int16 =
    satAdd(left, right)                                                // row: empty (clamps cleanly)
```

### 8. Four-flavor parity on the same computation (Default, ML, Python, TypeScript)

The proposed desugaring gives all four flavors the same arithmetic handler. The expression uses a deliberate fallback when any arithmetic operation fails.

```osprey
// Default Osprey
fn spread(a, b, c, d) = try intDiv(a * b + c, d - a) % (b + c) ?: 0
```

```ocaml
(* ML flavor *)
spread (a, b, c, d) = try intDiv (a * b + c, d - a) % (b + c) ?: 0
```

```python
# osprey: flavor=python
def spread(a, b, c, d):
    return unwrap_or(attempt(lambda: intDiv(a * b + c, d - a) % (b + c)), 0)
```

```typescript
// TypeScript flavor
const spread = (a: number, b: number, c: number, d: number) =>
  unwrapOr(attempt(() => intDiv(a * b + c, d - a) % (b + c)), 0);
```

