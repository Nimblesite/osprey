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

The countdown exercises a semantic difference. At `n = 50000000`, the C prototype returns zero for the whole expression. The shipped Osprey handler substitutes zero for the division and still adds the product, so its checksum is larger by `150000000`. The script reports those times separately. The C prototype timings measure a proposed lowering, and the Lean theorem applies to the mathematical model. [Comparison source and runner](compare/compare.sh)
