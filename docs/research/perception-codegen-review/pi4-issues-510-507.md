# Hostile review: #510 (2135e2fa0) and #507 (81c2438f6 vs 70dd1825b)

Reviewer: OspreyPi4. Rules read: `AGENTS.md`, `.agents/rules/rust.md`, `.agents/rules/osprey-code.md`.

The verdicts below describe the commits in the title. Follow-up commit
`4ede53800` fixes single-segment interpolation under ownership. Commit
`36af76cb1` covers generic tail calls with parameter-capturing closures, and
`3b9b99bd4` checks the runtime's live-object count. The Perception integration
suite passed all 11 tests with these changes in the checkout.

## Method and caveats

- Every claim about a commit is taken from `git show <sha>` (the working tree is dirty with later, uncommitted work).
- Programs were run with `target/debug/osprey` (built 21:16, after HEAD) under `nice -n 15 timeout 60/120`. That binary also contains uncommitted edits to the same files (`self_loop.rs`, `monofn.rs`, `genfn.rs`, `expr/calls.rs`, ...). They do not touch the #510 code. For #507 they add an inline-lambda tail scan and a `begin_self_tco` call in `monofn::lower_body`; the `$mono` gap reported below still reproduces with that binary, so it is not an artefact of the binary being older than the follow-up.
- Debug builds were produced with `OSPREY_OPT=-O0` (what `--debug` does: `osprey-cli/src/native/options.rs:30-36`, default `-O2` at `native.rs:171`).
- Baseline for regressions: released `osprey 0.38.0` at `/opt/homebrew/bin/osprey`.
- Leak checks used the runtime's own report (`OSPREY_ARC_DEBUG=1` → `[osp-arc] exit: N live objects`).
- Not run (forbidden): cargo, make, the Rust unit tests, the C runtime tests, the proof gates. Findings that depend on them are marked *unverified*.
- The filenames below refer to the reviewer's temporary scratch directory. The
  checked-in regression cases live in `src/osprey/tests/regressions/issues/`
  and `src/toolchain/crates/osprey-cli/tests/perception_codegen_e2e.rs`.

## Verdicts

| Issue | Commit | Verdict |
|---|---|---|
| #510 string interpolation vsnprintf | 2135e2fa0 | **PARTIAL** — fixed for all-`string` parts (the issue's stated scope), but it **rejects valid programs in ownership mode** (BLOCKER regression), ships no regression program, and its leak sentinel is vacuous |
| #507 self-tail recursion stack growth | 81c2438f6 (+70dd1825b) | **PARTIAL** — the issue's program is a real loop now, but the lowering **misses every function whose inferred signature has a type variable** (the commonest shape, `loop (xs, i)`); those still recurse and exhaust the stack in a debug build, and pass a release build only through clang's tail-call optimiser |

---

# Issue #510 — commit 2135e2fa0

## What it does

`gen_interpolation` (`osprey-codegen/src/expr.rs:252-297`) builds `InterpSeg::{Literal, Dynamic}` segments and emits `osp_string_concat` (2 parts) or `osp_string_concat_parts(N, &array)` (≥3 parts, array in a hoisted `[N x i8*]` alloca, `runtime.rs:119-162`). A single literal segment becomes a string constant; a single dynamic segment is returned as is unless it is a `string` under static ownership (then copied via `concat(s, "")`).

## What works (verified)

- Issue repro `"${a}${b}"` → one `call i8* @osp_string_concat`; the 8-part `hex8` → one `osp_string_concat_parts(8, …)`; zero `@osp_format_size/into` in the three module functions **and in `main`** (the e2e test does not check `main`; I did).
- `%` and `%s` in literals are no longer format syntax (`mixed` fixture, `l02`).
- ARC balance: 0 live objects at exit for aliasing single segments, nested interpolation, 18 parts, int/float/bool/list/record/Result parts, 300k×8-part loop (`l01`–`l05`, `l07`). GC and ownership outputs identical.
- GC roots: the parts array is an alloca in the Osprey frame; the GC scans the stack conservatively (`memory_gc.c` "conservative scanning"), so the array is a root across the allocation inside `osp_string_concat_parts`.
- Performance (issue is a perf report; 2M iterations of an 8-part interpolation of call results, single runs): ARC 2.16 s → 1.35 s, GC 2.23 s → 0.93 s against released 0.38.0; it now beats the issue's own `join (map …)` control (1.73 s / 1.89 s). The speedup the issue asks for is delivered for this shape.

## Findings

### 510-B1 — BLOCKER — ownership mode now rejects valid programs (`expr.rs:276`)

`[InterpSeg::Dynamic(s, from_str)] if !from_str || !cg.ownership.on => Ok(s.clone())` hands the `toString` result of a single non-string segment straight to the binder. For `bool` that is a rodata constant, for `Result` a phi of constants/`sprintf_wrap` buffers; binding either to a name trips the static-ownership check. The old `format_sized` always produced a fresh owned buffer, so released 0.38.0 accepts these.

```osprey
main () =
    d = "${true}"
    print d
    0
```

| program | 2135e2fa0 (`--memory=ownership`) | released 0.38.0 |
|---|---|---|
| `d = "${true}"` | error: ``ownership: `d` needs a second owner in `main`: it is bound to a name that can outlive the value it was read from [MEM-OWNERSHIP-STATIC]`` | `true` |
| `d = "${1 < 2}"` | same error | `true` |
| `d = "${Success(value = 7)}"` | same error | `Success(7)` |
| `d = "${Error(message = "bad")}"` | same error | `Error(bad)` |
| `d = "${42}"`, `"${1.5}"`, `"${[1, 2]}"`, `"${"lit"}"`, `"${true}x"` | ok | ok |

`run_all_modes` in the e2e suite does run ownership mode, but the fixture only binds a `string` segment (`y = "${x}"`), which takes the copy path, so the regression is invisible to the test.

**Required fix:** return `s` directly only when it is provably a fresh owned heap string (int/float/list/record renders); otherwise produce one (route through `concat_strings`, or make the single-segment case always copy under ownership). Add the five rows above to the ownership fixture.

### 510-M1 — MAJOR — no regression program (`rust.md`: codegen change → `src/osprey/tests/regressions/`)

The commit adds only `perception_codegen_e2e.rs` coverage. An untracked `src/osprey/tests/regressions/issues/string_interpolation_concat_parts.test.osp` exists in the working tree; it is not in the commit. **Fix:** land a Default/ML twin pair with the issue's IR shape (one `osp_string_concat`, one `osp_string_concat_parts(8, …)`, no `osp_format_*`) as the expected artifact.

### 510-M2 — MAJOR — the "ARC leak sentinel" is vacuous (`perception_codegen_e2e.rs:66`)

`assert!(!stderr.contains("LEAK") && !stderr.contains("leaked"))`. The runtime's leak report (`memory_tracked_heap.h:141-183`, `arc_report_leaks`) prints `[osp-arc] exit: %zu live objects, %zu KiB (+%zu immortal)` and per-kind lines; the string `LEAK`/`leaked` appears nowhere in non-comment runtime code (`grep -rn "LEAK\|leaked" src/toolchain/compiler/runtime/*.{c,h}`). The assertion can never fire, for this commit or for #507's `run_gc_and_arc`. The module doc advertises "ARC (with leak sentinel)". **Fix:** `assert!(stderr.contains("exit: 0 live objects"), …)`.

### 510-M3 — MAJOR (unverified) — proof coverage neither proved nor ratcheted

[PROOF-COVERAGE-RATCHET]: "Adding code means proving code"; `proof-coverage` "fails unless each figure equals its floor". The commit changes the emitted IR of every interpolation in the corpus — `src/osprey/tests/regressions/ownership/single_owner.test.osp` alone has 148 — and introduces a new IR shape (stores into a `[N x i8*]` alloca passed to a new extern). `src/toolchain/benchmarks/proof/proof-coverage-floor.json` was not touched (last change: release 0.38.0, e3e1fd727). Either the `ir` figure moved (CI red until the floor is rewritten) or `ir_lean` cannot translate the array stores (coverage of every interpolating function drops, CI red). **Fix:** run `make -C src/osprey/examples/proof proof-coverage`, write the new figure and any added/lost proofs into the floor, and add a proof of the new lowering if the kernel can express it.

### 510-M4 — MINOR — the title's promise holds only when every part is a `string`

Non-string parts still go through `vsnprintf`: `show.rs:68,102`, `anybox/render.rs:110,206`, `result_string`'s `sprintf_wrap`. `"${i}|${f}|${b}|${xs}|${p}|${r}|${e}|…"` emits 12 `osp_format_*` calls. The issue's *Expected behavior* scopes the fix to all-`string` parts and Perception's `PcmWords::le32` is in that scope, so this is not a defect of the fix — but the commit message and test name ("bypasses C vsnprintf", "emits_no_vsnprintf") overclaim. **Fix:** either say so, or lower the remaining `%s`-only templates in `show.rs`/`render.rs` through `concat_strings` too.

### 510-m1 — MINOR — NULL part silently rendered as empty (`string_runtime.c:94,102`)

`parts[i] ? osp_strlen(parts[i]) : 0` turns a NULL string into `""`. `osp_string_concat` (same file, line 77) returns NULL for a NULL input. A NULL `i8*` reaching here means an allocation failed upstream; papering it over as an empty string is exactly the "fake zero/empty values for errors" [FAILURE-EXPLICIT] forbids. **Fix:** `if (!parts[i]) return NULL;` like the pair version (and then make the caller's NULL handling explicit instead of `puts(NULL)`).

### 510-m2 — MINOR — the 16-slot length cache is needless two-path complexity (`string_runtime.c:95,102`)

For >16 parts the second pass calls `osp_strlen` again (a locked registry probe for owned strings); for ≤16 it does not. Two behaviours for one function, both unmeasured, with the C test only checking 18 × `"ab"`. **Fix:** either two plain passes or a VLA sized by `count`; delete the `16`.

### 510-m3 — MINOR — rule violations (length)

- `gen_interpolation` is 37 LOC (`expr.rs:252-297`), limit 20. Split segment building from emission.
- `concat_many` is 24 LOC (`runtime.rs:138-162`).
- `test_compare_and_concat` (`string_runtime_tests.c`) grew to ~45 lines; the three new cases belong in their own test function.

### 510-m4 — MINOR — thin permutations in the IR test (`perception_codegen_e2e.rs:253-289`)

Only "no `osp_format_*` in three functions" is asserted: no positive shape (exactly one allocation call per interpolation, N `strlen`s), no `main` body, and only 2-, 8- and 5-part fixtures. Missing: single segment of each type, nested `"${"${a}${b}"}"`, empty segment `"${""}"`, >16 parts, non-ASCII/`%`/NUL-free escapes, a `Result` part, an ownership-mode binding (which would have caught B1).

### 510-m5 — MINOR — no benchmark for a perf issue

Nothing in `src/toolchain/benchmarks/`. The issue's 94 %-of-samples claim deserves a pinned micro-benchmark (8-part interpolation vs the `join` control) so the gain cannot regress unnoticed. My one-off numbers above are indicative only.

---

# Issue #507 — commits 70dd1825b and 81c2438f6

## What they do

- 70dd1825b: function-exit releases become null-guarded (`release_exit_entries`), so clang can turn a self-tail call with no live release after it into a loop; adds the regression program `basics/memory/self_tail_call_constant_stack.test.osp{,ml}`.
- 81c2438f6: explicit loop lowering. `begin_self_tco` (`tco/self_loop.rs:173-218`) scans the body for tail-position self-calls, allocates a slot per varying parameter, emits `br %loop`; `try_emit_self_tail_jump` (`:284-335`) turns the call into stores + `release_frames_from` + back-edge; `push_arm`/`finish_phi`/`emit_function_body` learn that an arm or a whole body may have jumped.

Duplication/conflict between the two commits: none. 81c2438f6 refactored 70dd1825b's `release_exit_entries` to share `release_exit_slots` (`arc/frames.rs:57-76`). They compose.

## What works (verified)

- The issue's exact `packet.ospml` is a loop (`br label %L0` back-edge, no self-call) and prints `2097152` in GC, ARC and ownership, at `-O2` and `-O0`; ARC reports 0 live objects. wasm32 IR also has the loop.
- ARC balance, 0 live objects at exit, `-O0` and `-O2`: string accumulator rebuilt per iteration, swap/alias of two string params, early `Error` exit after 200k iterations with a grown list, record + closure varying params, bool/float/int/string mix, an *owned invariant* param that the function yields, `let`-shadowed param passed on, invariant param re-bound through a catch-all pattern, positional + reordered named arms, list-pattern arms, Or-pattern arms, fused `listGet` match arms.
- Ownership mode passes for the issue's program and the string cases.
- "All arms jumped" in statement position falls back to a real recursive call (the scan only looks at tail positions), so no instruction is ever emitted after `unreachable`; the block/match/lambda tail tracking is consistent with the scan, and `TailState` is saved across nested functions.
- Qualified self-calls inside a module (`Wave::encode (…)`) are lowered (t16).

## Findings

### 507-B1 — BLOCKER for the "general" claim / MAJOR for the issue — generic-signature functions are never lowered

Any self-recursive function whose inferred signature still contains a type variable is not emitted by `emit_function_body` at all: `genfn.rs:31-32` routes `calls_itself` to `monofn::specialize`, whose `emit_at` lowers the body through `monofn.rs:378` → `closure::lower_fn_body`, which never calls `begin_self_tco`. Even if it did, `self_loop.rs:293` compares the call's source name with the `$monoN` symbol. This covers:

- the commonest loop shape, an unannotated list parameter:
  ```osprey
  count (xs, i) = match i >= listLength xs
      true => i
      false => count (xs, satAdd i 1)
  print "${count (toList (map (range (0, 300000), \_ => 1)), 0)}"
  ```
- any `Result`-returning recursion without an `Error` arm (open error type variable). The issue's own function only escapes this because its `Error(message = "nonfinite")` arm pins the error type; delete that arm and the identical function becomes `encode$mono0` and recurses again.

Evidence (IR emitted by the reviewed code, `--memory=arc`):

| program | symbol | self-call in body | `-O0` run | `-O2` run |
|---|---|---|---|---|
| `count (xs, i)` above (t15) | `count$mono0` | `call i64 @count$mono0(…)` | **exit 71 `stack exhausted`** | ok (clang TCO, 5M iterations) |
| issue's `encode` minus the `Error` arm, fully annotated (t12) | `…encode$mono0` | recursive call | **exit 71** | ok |
| same with the `Error` arm (t14) | `…encode` | loop | ok | ok |

So the commit message's "any self-tail-recursive function … constant native stack under GC, ARC, ownership, debug (`-O0`), and wasm32" is false for the most common class, and the module doc of `tco/self_loop.rs:1-5` repeats it. In a release build these functions are still at the mercy of clang's tail-call optimiser, i.e. exactly the mechanism the issue complained about, kept alive by 70dd1825b's null-guarded epilogue.

**Required fix:** call `begin_self_tco` from `monofn::lower_body` with the source name (the uncommitted working tree already does this — it must land *with* the commit's tests), match `monofn::source_name(&state.name)` in `try_emit_self_tail_jump`, and add e2e fixtures for the two shapes above asserting no self-call **and** an `-O0` run (`OSPREY_OPT=-O0` or `--debug`). Until then the claim must be narrowed.

### 507-M1 — MAJOR — the regression program cannot detect a regression of the loop

`osprey test` builds Release (`-O2`) unless `--debug`. At `-O2` a program with a *recursive call in its IR* passes: t15 above completes 5,000,000 iterations with `call i64 @count$mono0` in its body. `self_tail_call_constant_stack.test.ospml` therefore validates 70dd1825b's null-guarded epilogue (clang TCO), not 81c2438f6's explicit loop; delete `self_loop.rs` and the regression still passes — 70dd1825b added this very program and its message says it passed, one commit before the loop lowering existed. The only discriminating checks are the two IR-shape e2e tests, and only for their monomorphic fixtures. **Fix:** add `OSPREY_OPT=-O0` (or `--debug`) execution to the e2e tests and a `--debug` run of the regression program.

### 507-M2 — MAJOR — vacuous leak sentinel (`perception_codegen_e2e.rs:66`)

Same as 510-M2; `run_gc_and_arc` at `:389` uses it.

### 507-M3 — MAJOR — no proof, floor not ratcheted

A new 335-line lowering that rewrites control flow and ARC lifetimes ships with no kernel-checked theorem. `scripts/proof/tco-inline-ir-lean.sh`, `examples/proof/safety/tco_and_inline.osp` and `EmittedTcoAndInline.lean` exist only as untracked files in the working tree; `proof-coverage-floor.json` is untouched (last change: 0.38.0). [PROOF-COVERAGE-RATCHET] is an "absolute, mandatory invariant": adding code means proving code, and the figure must be re-written if it moved. **Fix:** land the gate and the theorem with this change and ratchet the floor (unverified here — I could not run `make`).

### 507-m1 — MINOR — tail calls the lowering does not recognise

`x |> \k => f (xs, k)`, the `?:` right-hand side, handler/`select` arms and method-call form are not treated as tail positions; they fall back to a real call (t03). Safe, but they are the same "source-level tail call" the issue asks to lower. List them as unsupported in the doc comment instead of "any".

### 507-m2 — MINOR — per-iteration release cost is O(all ledger entries above the loop frame)

`release_frames_from` emits one guarded release sequence (load, icmp, br, call, br, store, br) per entry in every frame at or above the loop frame, including entries that only ever come alive in sibling arms: three such sequences per iteration in the issue's `encode` (`%arc.s1`, `%arc.s3`, `%arc.s4`). Correct, and cheaper than a call — but it scales with the number of owned locals in the function, not with the ones live at the back edge. No benchmark was added; the issue did not ask for speed, so this is a note, not a defect.

### 507-m3 — MINOR — rule violations (length)

- `tco/self_loop.rs`: `TailScan::visit` 46 LOC (`:121-167`), `begin_self_tco` 46 (`:173-218`), `allocate_varying_slots` 43 (`:220-262`), `try_emit_self_tail_jump` 52 (`:284-335`); limit 20.
- `lower.rs::emit_function_body` grew from 57 to 76 LOC (`:395-470`); the `jumped_all` epilogue (`:446-461`) duplicates the return-type spelling of the normal path.
- `lower.rs` is 555 LOC (was already 536; the commit moved it further from the 500 limit instead of splitting).
- `pattern.rs::push_arm` 21 LOC.

### 507-m4 — MINOR — stale rationale on the code it replaced (`arc/frames.rs:69-72`)

`release_exit_entries`' doc still says the null test exists "so the optimiser sees no call after the recursive one and turns the recursion into a loop". After 81c2438f6 that is false for lowered functions and true only for the `$mono` class — which is the one thing keeping those functions working at `-O2`. Say that.

### 507-m5 — MINOR — e2e test inaccuracies (`perception_codegen_e2e.rs:345-393`)

- The test name promises `…_and_list_pattern`; the fixture has no list pattern.
- `!body.contains("call i8* @swapLoop(")` would not see `call i8* @swapLoop$mono0(`; it passes only because the fixture annotates every parameter. Match on the mangled stem, as the first test does, or the assertion is one annotation away from vacuity.

### 507-m6 — MINOR — unexplained guard removal (`arc/params.rs:316-318`)

`scope_parameters` dropped `cg.arc.frames.len() != 1`. Correct with the loop frame present, but the diff gives no reason; state it.

### 507-m7 — MINOR — no spec or plan describes either lowering

`grep -rln "self-tail\|tail call\|TCO" docs/specs docs/plans` finds only symbolic-execution, test-runner, wasm-target and KLEE documents; nothing specifies when the compiler guarantees O(1) stack, which is exactly what B1 turns on. [Quality mandate: specs, plans, tests, code and docs agreeing.]

---

## Reproducers (all under the scratchpad directory)

| file | shows |
|---|---|
| `packet.ospml` | issue #507 exact program: loop, `2097152`, GC/ARC/ownership, -O0/-O2 |
| `b1/t15_toplevel_int.ospml`, `b1/t15_5m.ospml` | generic loop: recursive IR; exit 71 at -O0, survives 5M at -O2 only via clang |
| `b1/t12_unqualified_annotated.ospml` vs `b1/t14_with_error_arm.ospml` | one `Error` arm decides loop vs recursion |
| `b1/t07_generic.ospml`, `b1/t16_qualified_nongeneric.ospml` | generic never lowered; qualified self-call is lowered |
| `b2/c02_alljump_stmt.ospml`, `b4/*` | statement-position and shadowing/pattern/named-arg cases |
| `b3/a01…a06`, `b4/s01…s11` | ARC balance under `OSPREY_ARC_DEBUG=1` |
| `c510/o.ospml` variants | ownership-mode rejection of `d = "${true}"` etc. |
| `c510/l05_loop.ospml`, `l06_joined_control.ospml` | timing before/after; `l02_types.ospml` shows the 12 remaining `osp_format_*` calls |

## Not verified

`make ci`, clippy, the Rust and C unit tests, `proof-coverage`, and the wasm32 *runtime* behaviour (IR only). 510-M3 and 507-M3 are unverified for that reason and stand on the rule text plus the untouched floor file.
