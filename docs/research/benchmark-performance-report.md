# Osprey Benchmark Performance & Profiling Report

Profiling investigation of the cross-language benchmark suite ([`src/toolchain/benchmarks/results/results.json`](../../src/toolchain/benchmarks/results/results.json), [`raw.jsonl`](../../src/toolchain/benchmarks/results/raw.jsonl)) on `origin/workbench` (`569fb28cc`, Apple M4 Max, macOS arm64), with LLVM IR inspection, ARM64 disassembly (`objdump -d`), and CPU stack sampling (`sample`).

## 1. Published Baseline vs. C, Rust, and OCaml

From `src/toolchain/benchmarks/results/results.json` (2026-12-04 Osprey run on Apple M4 Max), sorted by worst Osprey/C ratio. Cases where Osprey already ties or beats C/Rust (`primes`, `gcdsum`, `factorial`, `nestedloop`, `josephus`, `tak`, `fib`) are omitted from the bottleneck list.

| Case | C (ms) | Rust (ms) | OCaml (ms) | Osprey ARC (ms) | Osprey GC (ms) | Osprey Own (ms) | ARC / C | GC / C | Primary Stress |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `mergesort` | 2.50 | 3.37 | 4.84 | 16.70 | 31.08 | 16.84 | 6.67x | 12.41x | Persistent `List<int>` `[h, ...t]` + `listPrepend` |
| `quicksort` | 2.52 | 4.11 | 5.77 | 12.66 | 21.70 | 12.79 | 5.02x | 8.60x | Persistent `List<int>` `[h, ...t]` + `listPrepend` + `listConcat` |
| `wordfreq` | 1.86 | 9.14 | 2.48 | 5.75 | 15.07 | 5.85 | 3.09x | 8.10x | Persistent `Map<string, int>` HAMT + string hashing |
| `listops` | 1.29 | 1.47 | 2.24 | 3.50 | 5.21 | 3.37 | 2.71x | 4.03x | Persistent `List<int>` `listAppend` + `[h, ...t]` traversal |
| `textstats` | 2.18 | 2.02 | 4.04 | 5.58 | 4.86 | 5.96 | 2.56x | 2.23x | String `length`, `contains`, `startsWith` on literals |
| `digitsum` | 6.07 | 6.12 | 19.54 | 11.72 | 11.68 | 11.68 | 1.93x | 1.92x | Recursive `digsum` with `intDiv` + `%` + checked `+` |
| `pascal` | 28.16 | 27.93 | 45.09 | 41.22 | 41.29 | 41.45 | 1.46x | 1.47x | Double recursion with checked `-` and `+` |
| `mutual` | 12.88 | 13.08 | 29.08 | 18.84 | 18.67 | 18.78 | 1.46x | 1.45x | Mutual recursion `isEven`/`isOdd` (checked `-`) |
| `hanoi` | 38.46 | 37.45 | 62.87 | 55.43 | 55.80 | 54.96 | 1.44x | 1.45x | Exponential recursion with tail loop + checked `-`/`+` |
| `isqrt` | 10.59 | 10.86 | 20.57 | 14.16 | 14.08 | 14.01 | 1.34x | 1.33x | Newton loop with `intDiv` |
| `collatz` | 10.80 | 13.39 | 64.55 | 13.94 | 13.95 | 13.85 | 1.29x | 1.29x | Checked-add TCO loop (`3n + 1` overflow check) |
| `coprime` | 65.02 | 66.38 | 119.39 | 76.79 | 76.38 | 77.20 | 1.18x | 1.17x | Nested loops + Euclidean `gcd` |
| `binarytrees` | 891.51\* | 1967.19\* | 52.35 | 141.21 | 244.76 | 145.52 | 2.70x vs OCaml | 4.68x vs OCaml | 19.6M short-lived `Node(Tree, Tree)` alloc/drop |

\*C and Rust `binarytrees` in `results.json` were recorded on AMD Ryzen 9 3900X; OCaml (`52.35 ms`) and Haskell (`17.01 ms`) are the relevant allocation baselines alongside Osprey's Apple M4 Max timings.

## 2. Live `workbench` (`569fb28cc`) Baseline & Regression Caught

Re-timing the slow cases directly on `origin/workbench` (`569fb28cc`, loaded host) surfaced a severe **regression** on `wordfreq`:

- `wordfreq` under `--memory=arc` regressed from **5.75 ms** to **19.62 ms** (3.4x slower, slower than GC's 15.29 ms).
- `wordfreq` under `--memory=ownership` **fails to compile**:
  `17:8: ownership: 'm' needs a second owner in 'main': a new version of the collection is derived from it while another owner keeps it [MEM-OWNERSHIP-STATIC]`.

## 3. Per-Bottleneck Profiling Evidence and Root Causes

CPU stack samples below come from 1-second `sample` runs on scaled-iteration scratch copies of each benchmark (excluding idle watcher `poll`/`thread_start` and `_dyld_start`).

### 3.1 `wordfreq` (Regression + Map Hot Path)

Active samples (`wordfreq`, ARC, 577 active samples):

| Symbol | Samples | Share | Cause |
|---|---:|---:|---|
| `arc_drop_child` + `arc_drop_masked` + `arc_release_zero_locked` + `tracked_drop` | 225 | 39.0% | Dropping copied HAMT spine on every update |
| `copy_internal_except` + `osprey_map_node_assoc` + `osp_alloc_tagged_noinit` + `memmove`/`memcpy` + `osprey_map_set_of` | 174 | 30.2% | Calling `osprey_map_set_of` instead of `osprey_map_set_take` |
| `osp_retain` | 70 | 12.1% | Retaining copied HAMT children + rodata string keys |
| `osprey_map_hash_key` + `osprey_map_node_lookup` + `osprey_map_try_get` | 90 | 15.6% | Hashing key twice per update (lookup + insert) |
| `__closure_fn_0` | 23 | 4.0% | Loop & RNG arithmetic |

**Root causes:**

1. **`iter/callback.rs` `takes_accumulator` (`read_at_most_once`)**: `wordfreq` reads accumulator `m` twice in the `fold` lambda body — once borrowed by `mapGet(m, w)` and then moved at its last use into `mapSet(m, w, seen)`. Because `takes_accumulator` rejected any callback with more than one textual occurrence of `m`, `iter.rs` refused to own `m` in the step, so `versions::give` failed and codegen emitted `osprey_map_set_of` + `osp_release` on every iteration (and `--memory=ownership` rejected `wordfreq`).
2. **Rodata key retention/release**: `Bench::word(k)` only ever returns rodata literals, yet callers treat its return as potentially heap-allocated and pass it through `osp_retain`/`osp_release`.
3. **HAMT lookup/update overhead**: `osprey_map_set_take` walks `osp_mem_sole_owner` per internal node with lock checks, calls `osp_release(key)` on rodata keys, and re-hashes string keys byte-by-byte via FNV-1a.

### 3.2 `mergesort`, `quicksort`, and `listops` (Persistent List Pattern Matching, Prepend, Concat)

Active samples (`mergesort`, ARC 535 active / Ownership 496 active; `quicksort`, ARC 545 active; `listops`, ARC 297 active):

| Symbol Group | `mergesort` ARC | `mergesort` Own | `quicksort` ARC | `listops` ARC | Root Cause |
|---|---:|---:|---:|---:|---|
| `arc_release_zero_locked` + `tracked_drop` | 202 (37.8%) | 184 (37.1%) | 199 (36.5%) | 77 (25.9%) | Dropping per-step `[h, ...t]` view headers + trie nodes |
| `osp_retain_body` + `osp_retain` | 84 (15.7%) | 0 | 98 (18.0%) | 38 (12.8%) | Retaining `root`/`tail`/`front` per `osprey_list_drop`; redundant retain+release in `self_loop.rs` |
| `osprey_list_drop` / `osprey_list_view` + `osp_mem_set_layout` | 38 (7.1%) | 88 (17.7%) | 27 (5.0%) | 28 (9.4%) | Heap-allocating 56-byte `OspreyList` header per element; `osprey_list_view` calling `osp_mem_set_layout` right after `alloc_list` |
| `osprey_list_get` + `osprey_list_length` | 67 (12.5%) | 58 (11.7%) | 71 (13.0%) | 15 (5.1%) | Out-of-line C calls per element, including dead `osprey_list_get` on wildcard `_` |
| `osprey_list_prepend_take` + `_of` + `osp_mem_sole_owner` + `replace_path` | 68 (12.7%) | 64 (12.9%) | 59 (10.8%) | — | 1-element list starts at `offset = 0`, forcing `open_front` + `root` + `front` alloc on the 2nd prepend |
| `osprey_list_builder_push_of` (in `listConcat`) | — | — | 11 (2.0%) | — | `osprey_list_concat` heap-allocates builder, walks `osprey_list_get(src, i)` one element at a time, path-copies transient nodes |
| User code (`merge`/`evens`/`odds`/`below`/`atLeast`/`sumL`/`belowL`/`weigh`) | 58 (10.8%) | 78 (15.7%) | 83 (15.2%) | 78 (26.3%) | Eager dual `osprey_list_drop` in `merge`; `[]` ownership builder churn |

**Root causes:**

1. **Heap-allocated `[head, ...tail]` views on non-escaping traversals**: Every recursive step of `evens`, `odds`, `copied`, `merge`, `below`, `atLeast`, `sumL`, `belowL`, and `weigh` heap-allocates a 56-byte `OspreyList` header, retains 3 node pointers (ARC), and drops it on unwind. When `...rest` never escapes its match arm (passed only to non-escaping borrowers), a **stack-allocated `OspreyList` view** (`osprey_list_view_into`) eliminates the heap allocation, 3 retains, 1 `tracked_drop`, and 3 child releases on every element across ARC, GC, and ownership.
2. **Eager dual `osprey_list_drop` in `merge`**: `merge(left, right)` binds both `ls` and `rs` before branching on `r < l`, doing twice as many view constructions and drops as needed.
3. **Dead `osprey_list_get` on wildcard `[_, ...tail]`**: `pattern/nested.rs` emits `osprey_list_get(xs, 0)` even for `_`, and because `osprey_list_get` lacks LLVM `readonly nounwind willreturn` attributes, LLVM cannot eliminate it.
4. **Redundant `osp_retain` + `osp_release` in `tco/self_loop.rs`**: In `quicksort`'s `below`/`atLeast`, tail-calling with the loop-owned `tail` view calls `osp_retain` right before releasing the exact same slot (`osp_retain` = 8.5% of `quicksort` ARC).
5. **Ownership `[]` literal heap-builder churn**: Under `--memory=ownership`, `listlit.rs` lowers `[]` with a known element type into a heap-allocated `{ 0, null }` flat literal, which `to_runtime_list` immediately copies through a heap `OspreyListBuilder` (`calloc` + TLS list link/unlink + `free`) just to produce `osprey_list_empty()`, then calls `osp_ownership_free`.
6. **Ownership `osprey_list_view` double-tagging**: `osprey_list_view` allocates with `LIST_HDR_LAYOUT` and immediately calls `osp_mem_set_layout(view, OSP_MEM_RAW)` (a full registry probe — **10.5% of `mergesort (ownership)`**).
7. **`osprey_list_prepend_of` / `_take` cold start at `offset = 0`**: Prepending onto an empty list places the first element at physical slot `0` (`tail_count = 1`), so the 2nd prepend sees `j = offset - 1 = -1`, misses the in-place fast path, and allocates a `root` node, a `front` node, and a new header even for 2-element lists. Starting prepended singletons in `front` at slot 31 (`offset = 31`) lets the first 32 prepends extend in place with zero extra allocations.
8. **`osprey_list_concat` element-by-element trie walk + transient path-copying**: `list_rebuild.c` heap-allocates `OspreyListBuilder`, calls `osprey_list_get(src, i)` per element instead of copying 32-element leaf chunks, and calls path-copying `push_tail` inside a uniquely-owned transient builder.
9. **Double runtime call on `listGet` (issue #520)**: `listGet(xs, i)` emits `osprey_list_in_bounds` + `osprey_list_get`, checking bounds twice across two out-of-line calls. Replacing this with a single `osprey_list_try_get(l, i, &out)` (plus inline `length` read at offset 0) removes half the call overhead for indexed list loops.
10. **Missing LLVM function attributes**: Pure C query functions (`osprey_list_length`, `osprey_list_get`, `osprey_map_try_get`, `osp_strlen`, `osp_string_starts_with`, `osp_string_index_of`) are declared without `readonly nounwind willreturn`, blocking CSE, LICM, and dead-call elimination.

### 3.3 `textstats` (String Builtins on Short Strings & Literals)

Active samples (`textstats`, ARC 660 active / GC 647 active):

| Symbol | ARC Samples | Share | GC Samples | Share |
|---|---:|---:|---:|---:|
| `osp_mem_string_length` | 166 | 25.2% | 146 | 22.6% |
| `_platform_strlen` + stub + `osp_strlen` | 196 | 29.7% | 225 | 34.8% |
| `osp_string_index_of` + `find_internal` + `memchr` + stub | 103 | 15.6% | 120 | 18.5% |
| `osp_string_starts_with` + `memcmp` | 40 | 6.1% | 49 | 7.6% |
| `tracked_drop` / `osp_release` | 45 | 6.8% | 11 | 1.7% |
| `__closure_fn_0` | 107 | 16.2% | 73 | 11.3% |

**Root causes:**

1. **6 `osp_strlen` + `osp_mem_string_length` calls per iteration**: `length(w)` calls `osp_strlen(w)`, `contains(w, "o")` calls `osp_strlen(w)` + `osp_strlen("o")` + `memchr`, and `startsWith(w, "t")` calls `osp_strlen("t")` + `osp_strlen(w)` + `memcmp` whenever `w[0] == 't'`.
2. **Literal needle overhead**: For compile-time string literals with no embedded NULs, `startsWith(s, "t")` is simply `s != NULL && s[0] == 't'` inline (zero calls), and `contains(s, "o")` only needs a single byte search (`osp_string_index_of_byte`) that uses `strchr` directly when `osp_mem_string_length(s) < 0` (rodata/C strings have no embedded NULs), eliminating the redundant `strlen` pass.
3. **`arc_lookup_body` check ordering**: `memory_arc_registry.h` probes two 32 KiB direct-mapped tables (`g_recent`, `g_missed`) *before* checking `body < g_arc_lowest || body > g_arc_highest`. Moving the 2-register bounds guard first rejects rodata literals in 2 instructions without cache pollution.
4. **Spurious `osp_release` on rodata-returning functions**: `Bench::word(k)` always returns rodata pointers, yet `__closure_fn_0` emits `osp_release(w)` on every iteration (6.8% of `textstats` ARC). Tracking rodata-only return functions eliminates these calls.

### 3.4 `binarytrees` (ARC/Ownership Allocation & Drop Walk)

Active samples (`binarytrees`, ARC 596 active / Ownership 633 active):

| Symbol | ARC Samples | Share | Own Samples | Share |
|---|---:|---:|---:|---:|
| `arc_release_zero_locked` | 247 | 41.4% | 277 | 43.8% |
| `check` | 172 | 28.9% | 159 | 25.1% |
| `make` | 92 | 15.4% | 94 | 14.8% |
| `osp_alloc_tagged_noinit` | 85 | 14.3% | 103 | 16.3% |

**Root causes:**

1. **`arc_release_zero_locked` worklist overhead (41–44%)**: Every `Node(l, r)` pushes both children onto the heap worklist `g_wl` and immediately pops one back, checks `!g_arc_track && !g_scribble_frees` inside `arc_free_or_recycle` on every node, and loops bitmask/size checks per child. Tail-chaining one child directly in a register cuts `g_wl` push/pop traffic in half (and to zero for linear chains), and hoisting the fast-path loop avoids repeated global loads.
2. **`arc_fast_pop` multi-flag prologue (14–16%)**: `osp_alloc_tagged_noinit` checks `!heap_is_mt() && !g_arc_track && g_debug_armed && size > 0 && size <= OSP_POOL_MAX_CAP` via 5 separate conditions on every allocation. Collapsing the three mode booleans into one `g_arc_slow_path` byte leaves a single fast-path guard.
3. **`tracked_drop` registry probe on known-managed roots**: `osp_release` probes `arc_lookup_body` even on compiler-allocated `List`, `Map`, record, and union handles that are statically known to be managed ARC bodies. Adding `osp_release_body` mirrors `osp_retain_body`.
4. **`check` recursion & `make` callee-saved spills (44%)**: `make` saves 2 extra callee-saved registers (`x21`, `x22`) solely for the cold overflow call, and `check` recurses on both `l` and `r` (39.3M calls, half of them `Leaf`) when right-branch accumulation is eligible for checked-add TCO.

### 3.5 Arithmetic & Recursion (`digitsum`, `hanoi`, `pascal`, `mutual`, `isqrt`, `collatz`, `coprime`)

Disassembly (`objdump -d`) revealed two concrete compiler bottlenecks:

1. **`digitsum` (1.93x–2.51x slower than C) is not tail-call optimized**:
   `digsum(n) = match (n < 10) { true => n  false => add(modp(n, 10), digsum(div10(n))) }`.
   In C (`clang -O2`), LLVM converts `digsum` into an 8-instruction loop inlined into `main` (zero calls). In Osprey, `tco.rs` only accepts literal non-negative summands and base cases, so `digsum` stays recursive (~14M stack frames). Under `n >= 10` (the `false` branch of `n < 10`), `n % 10 >= 0`, `intDiv(n, 10) >= 0`, and every subsequent recursive call stays `>= 0` (so base `n >= 0`); for `n < 10`, the loop exits immediately on iteration 0 with `acc = 0`, returning `n` without overflow. Extending `tco.rs` to prove non-negative `modp`/`intDiv` summands and guarded non-negative base cases (with a corresponding Lean kernel proof) turns `digsum` into a tight checked-add loop that LLVM inlines into `main`.
2. **Cold arithmetic fault paths inflate hot register frames (`hanoi` 1.50x, `pascal` 1.40x, `binarytrees::make`)**:
   In `arithmetic.rs`, `cg.string_constant(op)` is emitted *before* `cg.diamond(bad)` (in the hot block), and `recover` emits unweighted `br i1 %bad` branches to a single shared `osp.arith.fault.overflow` taking 4 arguments. On ARM64, LLVM hoists `adrp+add` for `"+"` and `"-"` into `hanoi`'s function prologue and saves **6 callee-saved registers (`x19..x24`, 64-byte frame)** on every one of 33.5M calls vs. C's **2 callee-saved registers (`x19..x20`, 32-byte frame)**. Moving operator string materialization into the cold block (or operator-specialized cold fault thunks), attaching LLVM `!prof` unlikely branch weights, and using `coldcc` eliminates the hot-path prologue spills and `adrp+add` instructions.

## 4. Fix Roadmap

Ordered by expected benchmark impact and zero overlap with active GC runtime work (`memory_gc*`, #516):

1. **Fix `fold` accumulator ownership (`wordfreq` regression + `--memory=ownership`)**: Track named fold accumulator ownership through ARC last-use so `mapGet(m, w)` followed by `mapSet(m, w, seen)` lowers to `osprey_map_set_take`.
2. **ARC/Ownership runtime hot paths (`binarytrees`, `mergesort`, `quicksort`, `listops`, `textstats`, `wordfreq`)**:
   - Range guard first in `arc_lookup_body` and `osp_mem_string_length`.
   - Single-flag `g_arc_slow_path` in `arc_fast_pop`.
   - Tail-chaining fast loop in `arc_release_zero_locked`.
   - Direct `osp_release_body` for known-managed allocations (`List`, `Map`, unions, records).
   - Direct raw layout in `osprey_list_view` (remove `osp_mem_set_layout` probe).
3. **Persistent list runtime & pattern-matching optimizations (`mergesort`, `quicksort`, `listops`, #520)**:
   - Stack-allocated non-escaping list views (`osprey_list_view_into`) for `[h, ...t]` recursion on provably non-escaping list parameters.
   - Lazy `...rest` binding (only emit view/drop in branches that use it — cuts `merge` drops in half) and skip `osprey_list_get` on wildcard `_`.
   - Eliminate redundant `osp_retain` + `osp_release` in `tco/self_loop.rs`.
   - Fix ownership `[]` empty list literal to emit `osprey_list_empty()` directly.
   - Single-call `osprey_list_try_get` for `listGet` (#520) + inline `length` load at offset 0.
   - Prepend-friendly singleton layout (`front` slot 31) so prepends 1..32 extend in place.
   - Stack builder, chunked leaf copy, and in-place transient trie in `list_rebuild.c` (`osprey_list_concat`).
4. **String literal specialization & rodata-return tracking (`textstats`, `wordfreq`)**:
   - Inline `startsWith(s, lit)` for non-NUL literals and `osp_string_index_of_byte` for 1-byte `contains`/`indexOf` literals.
   - Track functions whose every return is rodata (`Bench::word`) to elide spurious `osp_retain`/`osp_release`.
   - Mark pure C query externs `readonly nounwind willreturn`.
5. **Arithmetic & TCO codegen (`digitsum`, `hanoi`, `pascal`, `binarytrees`)**:
   - Move `string_constant` into cold fault blocks, emit unlikely `!prof` branch weights, and specialize cold overflow thunks (`coldcc` where supported) to eliminate callee-saved spills in `hanoi`/`pascal`/`make`.
   - Extend checked-add accumulator TCO (`tco.rs`) to non-negative `modp`/`intDiv` expressions and guarded base cases (covering `digsum`, plus formal proof ratchet in Lean).

## 5. After-Fix Measurements

*(To be filled in after implementing, testing, and re-running `make -C src/toolchain/benchmarks bench-osprey`.)*
