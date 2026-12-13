# Performance Gate

**Status:** implemented; the cachegrind instruction gate and the optimisation oracle both run in CI.

## Performance gate [PERF-GATE]

Every optimisation lands with a test that asserts what LLVM did with the module, not how long the binary ran.

Wall-clock time is reported, never gated, on hosted runners. The gate uses a runner-independent measure.

The gate measures instruction counts, which do not depend on runner speed: `valgrind --tool=cachegrind` on Linux reports `Ir` for a binary deterministically to well under 1%, at roughly 50x slowdown, which on 10 ms to 100 ms cases is seconds. The job builds the Osprey and `c`/`rust-checked` binaries for a fixed subset of cases, records `Ir` for each, and fails when an Osprey/`rust-checked` ratio rises above the value in a thresholds file that only goes down, in the manner of `coverage-thresholds.json`. It is a required check with a job-level `if:`, never `on: paths:`.

## Profiling findings [PERF-GATE-FINDINGS]

Timings live in [`results.json`](../../../src/toolchain/benchmarks/results/results.json). The 2026-12-04 profiling pass (Apple M4 Max, `sample` and `objdump -d`) brought ARC to a 1.17× geomean of unchecked C over 24 cases. These results constrain later work:

- A cold fault path must not cost the hot path anything. Fault strings are built inside the cold block, and the branch carries unlikely weights. The cold thunk is `preserve_mostcc` plus `notail`, because LLVM AArch64 rejects `coldcc`. This gave `pascal` 1.15×.
- Tail-chaining children in the ARC drop loop regressed `binarytrees` (140.8 → 149.1 ms) on 50/50 branch mispredictions and was reverted. Re-measure before trying again.
- A `[h, ...t]` traversal must not heap-allocate a view per step, and `listGet` is one runtime call ([#520](https://github.com/Nimblesite/osprey/issues/520)). These gave `mergesort` and `quicksort` about 2×.
- Under ARC, a fold accumulator read and then updated (`mapGet(m, k)` then `mapSet(m, k, v)`) must still update in place. Losing that cost `wordfreq` 3.4× and broke `--memory=ownership`.
