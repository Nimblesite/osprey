# Low-Complexity Switching Seams for Osprey's Error Model

**Core rule:** Keep **ONE** semantic core (`Result<T, E>` + `sealed` compiler failure effects + uniform `control abort -> never` with `return` clauses) so `osprey-ast`, `osprey-types`, the stdlib, packages, and the Lean 4 proof kernel NEVER fork into incompatible type worlds. Switch only at **4 thin, isolated seams** where real empirical/formal tradeoffs exist.

## 1. The 4 Cheap Switching Seams (Zero AST / Type-System Fork)

| Seam | What Switches | Compiler Footprint | Why It Exists (Formal / Empirical Evidence) |
|---|---|---|---|
| **1. Abort Lowering** *(auto by `--memory` / `--target`, optional `--abort-lowering=ctx\|slot\|jump`)* | **`ctx*`** (default native `gc`/`arc`/`ownership`), **`global-slot`** (default `wasm32`), optional **`jump`** (`gc`-only if ever needed) | ~150–250 LOC isolated in `osprey-codegen` (abort emit/test/enter); `osprey-types` untouched | ARM64 `fib(38)` (1 owned slot): `ctx*` is `1.03×` (`0.43ns` entry) across all 3 modes vs `arc` `_setjmp` `4.80×` (`2.34ns` entry); live `wasmtime` `fib(36)`: `global-slot` is `0.98×` vs `ctx*` `1.27×`. Same `LlvmSubset` exit-path model (`Val.ptr` + `load`/`store`). |
| **2. Memory-Mode Cleanup Hook** *(driven by existing `--memory=gc\|arc\|ownership`)* | Slot drop on abort exit: **no-op** (`gc`), **`osp_release`** (`arc`), **`osp_ownership_free`** + linear payload move (`ownership`); `once`/`many` stay gated to `gc`/`arc` | Reuses existing `osprey-codegen/src/arc/` slot ledger (`ownership.rs`); zero new flag | `probe_control_once`/`probe_control_many` already reject `--memory=ownership`. Lean 4 (`abort_exit_zero_leaks_exact_frees`, `abort_exit_zero_double_frees`) proves exact cleanup without `unwind.rs` frames. |
| **3. Lossiness Policy** *(delete `?:` syntax; `--lossy=allow\|warn\|error` on `match` payload drops, default `warn` + explicit `orDefault(r, d)` / `toOption(r)`)* | Delete silent `?:` operator completely (zero back-compat). Deliberate defaults/conversions use explicit `orDefault(r, d)` / `toOption(r)`; lint flags `Error _ => …` / unused-error `match` arms (`warn` default, `error` strict, `allow` off) | ~100 LOC single diagnostic pass after `osprey-types`; **zero new effect, zero row-solver changes** | By Rice's theorem + Lean 4 (`rule3_laundering_bypass_unmarked`, `rule3_cons_nil_discard_collapses`, `rule3_http_response_false_positive`, `rule3_unit_empty_catch_silences_effect`), no syntactic row marker is sound & complete. Deleting `?:` kills the silent default footgun outright instead of grandfathering old sites. |
| **4. Arithmetic Fault Diagnostics** *(out-of-band debug info / `--arith-trace`, ONE `ArithFault { kind }` type)* | **ONE type** `ArithFault { kind }` (`Overflow \| DivideByZero \| RemainderByZero`) across all builds (preserves `CheckedAddTco.lean` & avoids type forks); optional out-of-band debug info / trace records `{ site, lhs, rhs }` | **Zero** type change; debug metadata / 1 `if` trace hook | Lean 4 (`checkedAdd_payload_breaks_tco`, `checkedAdd_site_breaks_tco`) proves non-singleton fields break `CheckedAddTco.lean`, and changing `ArithFault`'s fields by flag would fork the type system (§3). Keeping `ArithFault { kind }` uniform preserves TCO and type compatibility everywhere. |

## 2. Switching Between Value-First & Effect-First Needs ZERO Flag

Inside the ONE semantic core, callers already switch freely per function/module between:
- **Value-first (`Result<T, E>` + `andThen`):** explicit values, crosses fibers/collections/GPU/ownership with zero hidden control flow.
- **Effect-first (`control abort -> never` + `attempt` / lexical capability `withFail(fail)`):** straight-line `a + b + c`, domain early-exit (`Search.found`), and collision-free `Result` propagation (`target_id_respects_instance`), reified at boundaries (Filinski POPL 1994; Brachthäuser et al. OOPSLA 2020).
- **Explicit total math (`wrapAdd`, `satAdd`, `checkedAdd`):** site-explicit policy, zero ambient handler capture.
- **Flavor syntax (`# osprey: flavor=python|ts|ml|osprey`):** desugars `try/except`/`try/catch` to `attempt` + `match` with ZERO AST changes.

## 3. What MUST NOT Be Switched by a Flag (Complexity Trap)

Do **not** add a flag that changes core typing rules (e.g., `+` returns `Result` vs `+` performs `Arith` vs `+` is unbounded `BigInt`, or resumable vs abortive `Arith`). That forks every function signature, stdlib API, package on `osprey-packages`, and Lean 4 semantics into N mutually incompatible languages.

