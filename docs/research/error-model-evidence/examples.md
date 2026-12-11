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

Run the executable Lean examples for the two resume times and copy cleanup with `lake build FiberDeadline` followed by `lake env lean ../../../../../docs/research/error-model-evidence/probes/ResumeAtDeadline.lean` from `src/toolchain/benchmarks/proof/tools`. The model bounds fiber steps. Elapsed time requires scheduler and blocking-operation guarantees. [Deadline examples](probes/ResumeAtDeadline.lean) · [Deadline model](../../../src/toolchain/benchmarks/proof/tools/FiberDeadline.lean)

## Host and GPU return the same fault

| Kernel workload | Required result |
| --- | --- |
| `intDiv(10, 1 + MAX)` | `Overflow` from evaluating the divisor |
| `try (10 % 0) ?: 42` | Value `42` with the fault handled locally |
| Lane 0 divides by zero while lane 1 overflows | `DivideByZero` regardless of completion order |
| A fault occurs at the boundary between two dispatch chunks | Ordered merge chooses the lowest failing input index |

The Metal benchmark runs the first two cases on device and exercises scheduling with twenty 4,096-lane dispatches. The C oracle checks chunking and fault-order agreement across 262,144 cases. [Metal benchmark](bench_gpu_metal_live.m) · [Packing oracle](bench_gpu_u32_pack.c) · [Equivalence model](GpuTryProofs.lean)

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

Run `bash docs/research/error-model-evidence/compare/compare.sh` for the C prototype and the available Rust, Swift, and Go toolchains. These are the observed range across three Apple Silicon runs, each taking the best of five timed passes over 100 million generated inputs. All four checked implementations produced checksum `17537142575821851062` and `97661` zero outputs.

| Implementation | ns per input |
| --- | ---: |
| C prototype failure exit | 1.54–2.62 |
| Rust checked-operation chain | 1.50–2.95 |
| Swift reporting-overflow operations | 1.54–2.70 |
| Go explicit overflow checks | 5.20–10.66 |

Clang's optimized prototype keeps the zero-divisor and minimum-divided-by-minus-one checks ahead of `sdiv`. The multiply and add use overflow intrinsics, and the return joins the scalar success and fallback paths. The quotient guard matters because LLVM leaves both signed division overflow and division by zero undefined. [Prototype source](compare/try_expr.c) · [LLVM signed division](https://llvm.org/docs/LangRef.html#sdiv-instruction)

Run `bash docs/research/error-model-evidence/compare/verify_emitted_price.sh` with the prebuilt Osprey proof runners to regenerate the prototype's LLVM, translate it through MLIR and `ir_lean`, and replay five boundary cases on the GC, ARC and WebAssembly kernels. The two broken prototypes remove one division guard each and must fail at the corresponding theorem. The proof is over Clang's emitted prototype. Large valid quotients still run in the native comparison fixture, and the mathematical model covers their result. [Emitted proof](compare/EmittedPriceChecks.lean) · [Verification command](compare/verify_emitted_price.sh)

The countdown exercises a semantic difference. At `n = 50000000`, the C prototype returns zero for the whole expression. The shipped Osprey handler substitutes zero for the division and still adds the product, so its checksum is larger by `150000000`. The script reports those times separately. The C prototype timings measure a proposed lowering, and the Lean theorem applies to the mathematical model. [Comparison source and runner](compare/compare.sh)

### What each language makes you write for that line

The four programs in [compare/](compare/) compute the same function and agree on every one of the 100 million inputs. This is the function body in each, copied from the files that were compiled and timed.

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

