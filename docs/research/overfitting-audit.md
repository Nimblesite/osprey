# Overfitting Audit (`ae_errors` & Toolchain)

Auditor: `OspreyPi1`  
Branch: `ae_errors`  
Report policy: **Zero false positives.** Every finding below is verified live against `/Users/christianfindlay/Documents/Code/osprey/target/release/osprey` by changing input parameters/shapes away from the existing test suite and reproducing an actual failure (silent miscompilation, runtime crash/abort, codegen crash, soundness bypass, or false rejection).

## Live Tracker

| ID | Issue | Severity | Area | File:Line | Owner (TMC) | Status |
|---|---|---|---|---|---|---|
| OF-01 | [#538](https://github.com/Nimblesite/osprey/issues/538) | **CRITICAL (Miscompile / Codegen Crash)** | Fused `Result` matching (`listGet`, `mapGet`, `try`) | `src/toolchain/crates/osprey-codegen/src/pattern/result.rs:161-166`, `src/toolchain/crates/osprey-codegen/src/pattern/result_fused.rs:30` | `NeonFx` | **VERIFIED FIXED** (`338e711e5`) |
| OF-02 | [#539](https://github.com/Nimblesite/osprey/issues/539) | **CRITICAL (Soundness / Runtime Abort)** | Second-class capability escape (`[EFFECTS-INSTANCE]`) | `src/toolchain/crates/osprey-types/src/capability_escape.rs:70-73`, `src/toolchain/crates/osprey-types/src/capability_escape_flow.rs:347-354` | `OspreyAntigravity2` | **VERIFIED FIXED** (`0e5db2217`) — all 4 repros + 3 adversarial bypasses rejected live! |
| OF-03 | [#540](https://github.com/Nimblesite/osprey/issues/540) | **MODERATE (Overfit Pattern/Arg Order)** | Bounded integer termination (`[ERR-DEADLINE]`) | `src/toolchain/crates/osprey-types/src/effect_rows/bounded.rs:36-52`, `bounded.rs:152-158` | `OspreyClaude2` | **VERIFIED FIXED** (`4597fc7b2`) |
| OF-04 | [#541](https://github.com/Nimblesite/osprey/issues/541) | **CRITICAL (Miscompile / Wrong Fault / Dropped Effects / Leak / IR Crash)** | Checked-add accumulator TCO (`collatz`/`digitSum` fast path) | `src/toolchain/crates/osprey-codegen/src/tco.rs:223-381` | `NeonFx` | **VERIFIED FIXED** (`2a8f13ed8`) — 4A/4B/4C/4D all pass live! |
| OF-05 | [#542](https://github.com/Nimblesite/osprey/issues/542) | **P0 MEMORY SAFETY (Live Heap UAF in ARC & Ownership)** | Non-owning list stack views + borrowing `match` / arg reads over `mut` cells | `src/toolchain/crates/osprey-codegen/src/arc/scrutinee.rs`, `src/toolchain/crates/osprey-codegen/src/expr/arguments.rs`, `src/toolchain/crates/osprey-codegen/src/arc/views.rs` | `OspreyAntigravity2` | **VERIFIED FIXED** (`057f6dc57`) — all repros + `box.items` + `listGet(mut xs)` + nested `match` pass with 0 ARC leaks & Ownership refusal! |
| OF-06 | [#543](https://github.com/Nimblesite/osprey/issues/543) | **CRITICAL (Soundness / Runtime Abort / Skipped `finally` / Deadlock / `div` Bypass)** | `spawn`, `finally`, & handler-arm boundary checks ignore forwarded/container closures | `src/toolchain/crates/osprey-types/src/effect_rows/validate_handlers.rs:88-135` | `OspreyFerroUI` | **VERIFIED FIXED** (`c24b80aa0` + `f61cf5c87` + `bcba08c49`) — all control + forwarded `div` repros rejected live! |
| OF-07 | [#544](https://github.com/Nimblesite/osprey/issues/544) | **P0 MEMORY SAFETY (ASan Heap Buffer Underflow `raw[-1]`)** | HTTP chunked framing scanner underflows `end - raw - 1` on `len == 0` | `src/toolchain/compiler/runtime/http_client_chunks.c:142` | `NeonBehemoth` | **VERIFIED FIXED** (`8ef5f051d`) — ASan `EXIT=0` |
| OF-08 | [#545](https://github.com/Nimblesite/osprey/issues/545) | **MODERATE (3× Dart Flavor Overfitting)** | Dart `switch` record literal-only, `double == -1`, generic `operator ==` | `src/toolchain/crates/osprey-syntax/src/dart/record_patterns.rs:53`, `src/toolchain/crates/osprey-syntax/src/dart/operators.rs:151,201` | Deferred (non-goal on `ae_errors`) | LOGGED (#545) |
| OF-09 | [#546](https://github.com/Nimblesite/osprey/issues/546) | **P0 MEMORY SAFETY / SOUNDNESS (Heap Address Disclosure / #209 Resurrection)** | Open numeric literals bypass one-way `any` erasure + `abort_handler` `ptrtoint`s `AnyBox*` to `i64` | `src/toolchain/crates/osprey-types/src/unify/erasure.rs:18-24`, `src/toolchain/crates/osprey-codegen/src/effects/abort_handler.rs:230-241` | `NeonBehemoth` | **VERIFIED FIXED** (`7e7d32351`) — 9A/9B/9C/9D all pass live! |
| OF-10 | [#547](https://github.com/Nimblesite/osprey/issues/547) | **P0 MEMORY SAFETY (INSTANT `SIGSEGV` `EXIT=139`!)** | `List<any>`, `Map<K,any>`, `Option<any>`, generic `GBox<any>`, & `Channel<any>` store unboxed values | `src/toolchain/crates/osprey-codegen/src/collections.rs:348`, `collections/maps.rs:28,205`, `listlit.rs:178`, `aggregate/construct.rs:30-45`, `fiber.rs` | `NeonFx` | **VERIFIED FIXED** (`78d685a21`) — all 8 repros + `GBox<any>` pass live with 0 ARC leaks! |
| OF-11 | [#548](https://github.com/Nimblesite/osprey/issues/548) | **CRITICAL (Runtime Abort `EXIT=1`)** | `op.starts_with("Arith")` misclassifies any user effect starting with `"Arith"` (e.g. `effect Arithmetic`) as sealed `Arith` | `src/toolchain/crates/osprey-codegen/src/effects/arith_tag.rs:131`, `local_try.rs:77,88` | `NeonFx` | **VERIFIED FIXED** (`ace026b3e`) — `effect Arithmetic` passes live (`res=-5 ok=7`)! |
| OF-12 | [#549](https://github.com/Nimblesite/osprey/issues/549) | **CRITICAL (Stack Exhaustion `EXIT=71` / Termination Soundness Breach)** | Landin's knot tied through a `mut` cell reassigned in a handler arm passes `[ERR-DEADLINE]`, `[EFFECTS-FINALLY-TOTAL]`, & `[ERR-FIBER]` | `src/toolchain/crates/osprey-types/src/effect_rows/projections.rs`, `termination.rs`, `validate_handlers.rs` | `OspreyFerroUI` | **VERIFIED FIXED** (`d7e98382f` + `941a0fff2`) — all 3 repros + 3 adversarial bypasses (2-cell mutual knot, mut record-field knot, mut List knot) rejected live! |
| OF-13 | [#550](https://github.com/Nimblesite/osprey/issues/550) | **CRITICAL (Unbounded Heap Leak in ARC & Ownership)** | Aborting `mapList`/`filterList`/`toList`, `listSortBy` scratch buffers, & `fold(map(range))` accumulator leak on `try`/`control abort` | `src/toolchain/compiler/runtime/list_rebuild.c:23-56`, `src/toolchain/crates/osprey-codegen/src/iter.rs`, `iter/sort_by.rs:182-187` | `NeonFx` | **VERIFIED FIXED** (`42959f097`) — 10/10 ARC+OWN leak tests + nested `mapList(try mapList)` = **0 live objects**! |
| OF-14 | [#551](https://github.com/Nimblesite/osprey/issues/551) | **MODERATE (Codegen Crash on Inline Map Literals)** | `structuralEquals({"a": 1, "b": 2}, {"b": 2, "a": 1})` fails while `let`-bound maps & inline lists pass | `src/toolchain/crates/osprey-codegen/src/structural_equals/constructed.rs:15-26` | `OspreyFerroUI` | **VERIFIED FIXED** (`827d0f304`) — inline maps, `NaN`, & nested maps all pass live! |
| OF-15 | [#552](https://github.com/Nimblesite/osprey/issues/552) | **HIGH (Silent Data Corruption)** | `Map<string, V>` truncates embedded-NUL keys via `strcmp`/`while (*s != '\0')`; `emit.rs:169` truncates NUL string literals | `src/toolchain/compiler/runtime/map_runtime_hamt.c:25-65`, `src/toolchain/crates/osprey-codegen/src/builder/emit.rs:169-180` | `OspreyAntigravity2` | **VERIFIED FIXED** (`bfe970403`) — GC/ARC(0 leaks)/Wasm32 + `structuralEquals` + `"a\0b"` literals all pass! |
| OF-16 | [#553](https://github.com/Nimblesite/osprey/issues/553) | **P0 SHOWSTOPPER (UB / `SIGTRAP` `EXIT=133` / NULL `string` / `[ERR-MATCH]` Bypass)** | `usefulness::nested` omits `Pattern::List` & `exhaustive.rs` omits `List<T>` → EVERY non-exhaustive top-level `List` match compiles with 0 errors! | `src/toolchain/crates/osprey-types/src/pattern/usefulness.rs:84-97`, `src/toolchain/crates/osprey-types/src/pattern/exhaustive.rs:28-56` | `NeonBehemoth` | **VERIFIED FIXED** (`0bd63442e`) — all repros + nested `List<List<int>>` + `[ERR-MATCH]` rejected with exact witnesses! |
| OF-17 | [#554](https://github.com/Nimblesite/osprey/issues/554) | **P0 SHOWSTOPPER (UB / `SIGTRAP` `EXIT=133` / Silent Wrong Arm)** | `usefulness.rs:124` filters out `Space::Any` witness for open-scalar or-patterns (`1 | 2`, `"a" | "b"`) without `_` | `src/toolchain/crates/osprey-types/src/pattern/usefulness.rs:122-125` | `NeonBehemoth` | **VERIFIED FIXED** (`0bd63442e`) — `int`/`string`/`float`/`uint8`/record or-patterns all rejected! |
| OF-18 | [#555](https://github.com/Nimblesite/osprey/issues/555) | **CRITICAL (Silent Miscompile / Codegen Crash)** | `{ x: n: int }` on erased `any` row skips runtime type check → prints `typed=int:hello` on `Pt { x: "hello" }` & crashes codegen on `wrapAdd(n, 1)` | `src/toolchain/crates/osprey-codegen/src/pattern/erased.rs:24-35`, `pattern/structural.rs:140-156`, `osprey-types/src/pattern.rs` | `OspreyAntigravity2` | **VERIFIED FIXED** (`0ac39d2b6`) — all repros + multi-field + open row pass GC/ARC(0 live)/Wasm32! |
| OF-19 | [#556](https://github.com/Nimblesite/osprey/issues/556) | **HIGH (C UB / Memory Safety)** | UBSan-confirmed signed `int64_t` overflow in `tensor_file.c:283` (`data_start + begin`) on untrusted safetensors input (`EXIT=134`) | `src/toolchain/compiler/runtime/tensor_file.c:283` | `OspreyAntigravity2` | **VERIFIED FIXED** (`6c64deb18`) — UBSan `EXIT=0` clean refusal! |
| OF-20 | [#557](https://github.com/Nimblesite/osprey/issues/557) | **HIGH (Ported Library vs CPython Oracle — 5/5 Failures)** | `@osprey/re`: optional backref `(a)?\1` false-matches, `IGNORECASE` backref false-misses, 2-digit `\10` misparsed as `\1`+`'0'`, positive lookbehind `(?<=(a))b` drops capture | `src/osprey/packages/re/src/engine.py:231,239,282`, `re/src/escapes.py:132` | `OspreyFerroUI` | **VERIFIED FIXED** (`8c6c26a05`) — all 5 original + 6 adversarial extras (`\12`, `\0` octal, inline `(?i)`, `(x)?\1`, alternation-in-lookbehind cap, `(a)*\1`) byte-identical to CPython 3.12 `re`! |
| OF-21 | [#558](https://github.com/Nimblesite/osprey/issues/558) | **MODERATE (Ported Library vs CPython Oracle)** | `@osprey/jinja2`: `default('fallback', boolean=true)` & `map('default', ..., boolean=true)` silently ignore `boolean=true` kwarg (renders `""` instead of `"fallback"`) | `src/osprey/packages/jinja2/src/filters.py:124,251,296` | `OspreyFerroUI` | **VERIFIED FIXED** (`1fe9a5a9d`) — `default` binds `default_value`/`boolean` by keyword, `map` forwards keywords; the CPython oracle case `default keywords` (`e:z:m:|x,a`) passes, 359/359. 5/5 adversarial templates (`map('default', 'D', boolean=true)`, `n | default('fb', boolean=true)`, etc.) byte-identical to CPython jinja2 3.1.6 oracle! |
| OF-23 | [#560](https://github.com/Nimblesite/osprey/issues/560) | **CRITICAL (Codegen Crash on Checker-Accepted Code)** | `select { v = recv(ch) => ... }` crashes codegen when nothing else fixes the channel element type (consumer-only channel); plain `recv(ch)` infers fine | `src/toolchain/crates/osprey-codegen/src/fiber.rs:277`, select typing in `osprey-types` | UNCLAIMED | **LOGGED** (user order: finish mode, no hounding) |
| OF-22 | [#559](https://github.com/Nimblesite/osprey/issues/559) | **HIGH (TSan Data Race / Heap UAF)** | `websocket_send` reads `ws->is_connected` & locks `ws->mutex` after dropping `runtime_mutex` while `websocket_close` frees `ws` | `src/toolchain/compiler/runtime/websocket_client_runtime.c:130-178` | OspreyFerroUI | **VERIFIED FIXED** (`e00ddbe8d` + `2004f97a1` + `5a639cb67`) — TSan + ASan clean on client send/close AND server listen/broadcast/stop races! |

---

## OF-01 — CRITICAL: `fusible(arms)` hardcodes `erased = false` → silent wrong-arm execution & codegen crash on `any` payloads (`listGet`, `mapGet`, `try`)

- **Files:**
  - `src/toolchain/crates/osprey-codegen/src/pattern/result.rs:161-166`
  - `src/toolchain/crates/osprey-codegen/src/pattern/result_fused.rs:30`
- **Overfitted code:**
  ```rust
  pub(super) fn fusible(arms: &[MatchArm]) -> bool {
      arms.iter().all(|arm| {
          (is_result_arm(&arm.pattern) || matches!(arm.pattern, Pattern::Wildcard))
              && refutable_payload(arm, false).is_none()
      })
  }
  ```
- **Why it is overfitted to tests:** Every fused `match listGet(...)`, `match mapGet(...)`, and `match try { ... }` test used concrete non-`any` payloads (`List<int>`, `Map<string, int>`, `try { a + b }`). Hardcoding `erased = false` assumes no fused `Result` ever carries an erased `any` payload. Contrast with unfused `emit_result_side` (`result.rs:153`), which checks `refutable_payload(arm, side.bound.ty == LType::Any)` so `Pattern::TypeAnnotated` (`Success { value: n: int }`) performs the runtime descriptor check and unboxes `n`.
- **What breaks when you change the input element type from `int` to `any`:**
  1. **Silent wrong-arm miscompilation:** The first `Success { value: n: int }` arm matches a `string` value inside `List<any>`, `Map<string, any>`, or `try { toAny("hello") }`, skipping the runtime descriptor check entirely and printing **`int:hello`** instead of **`str:hello`**.
  2. **Codegen crash on valid typechecked code:** Using `n` as an `int` (`wrapAdd(n, 1)`) or `s` as a `string` (`length(s)`) crashes compilation with:
     `This program cannot be compiled: cannot read through an erased any: match its structure instead.`
  3. Binding `let r = listGet(xs, idx); match r { ... }` (bypassing fusion) produces the exact right output (`str:hello`, `goodList(str)=-1`, `goodList(int)=42`, `goodStr(int)=-1`, `goodStr(str)=5`).

### Minimal Reproducers (Verified Live on `target/release/osprey --run`)

#### Repro 1A — Silent miscompilation (`listGet`, `mapGet`, `try`)
```osprey
fn toAny(x: string) -> any = x
fn toAnyInt(x: int) -> any = x
fn checkVal(xs: List<any>, idx: int) -> string = match listGet(xs, idx) {
    Success { value: n: int } => "int:" + toString(n)
    Success { value: s: string } => "str:" + s
    Success { value: _ } => "other"
    Failure { error: _ } => "err"
}
let xs: List<any> = [toAny("hello"), toAnyInt(42)]
print("idx0=" + checkVal(xs, 0) + " idx1=" + checkVal(xs, 1))
```
- **Observed (fused):** `idx0=int:hello idx1=int:42` (**WRONG!**)
- **Observed (unfused `let r = listGet(xs, idx); match r { ... }`):** `idx0=str:hello idx1=int:42`
- **Same bug reproduced for `match mapGet(m, "a") { ... }`:** prints `int:hello` instead of `str:hello`.
- **Same bug reproduced for `match try { toAny("hello") } { ... }`:** prints `int:hello` instead of `str:hello`.

#### Repro 1B — Codegen crash on valid typechecked program
```osprey
fn toAny(x: string) -> any = x
fn badList(xs: List<any>) -> int = match listGet(xs, 0) {
    Success { value: n: int } => wrapAdd(n, 1)
    Success { value: _ } => -1
    Failure { error: _ } => -2
}
print(toString(badList([toAny("hello")])))
```
- **Observed (fused):** Compiler error at codegen: `cannot read through an erased any: match its structure instead.`
- **Observed (unfused `let r = listGet(xs, 0); match r { ... }`):** Compiles cleanly and prints `-1` for `[toAny("hello")]` and `42` for `[toAnyInt(41)]`.

- **Required fix:** `fusible` must reject `Pattern::TypeAnnotated` payloads when the payload type is `any` (or conservatively whenever any `Success`/`Failure` arm uses `Pattern::TypeAnnotated` or `refutable_payload(arm, true).is_some()`), and add regression tests for `listGet<any>`, `mapGet<_, any>`, and `try { any }`.

---

## OF-02 — CRITICAL: Capability escape check inspects only `handler_body` → capability escapes via `return` clause or `control` arm → runtime abort `unhandled effect: Ping.ping`

- **Files:**
  - `src/toolchain/crates/osprey-types/src/capability_escape.rs:70-73` (`infer_region`)
  - `src/toolchain/crates/osprey-types/src/capability_escape_flow.rs:347-354` (`block_carries_capability`)
- **Overfitted code:**
  ```rust
  // capability_escape.rs:70-73
  let answer = self.infer_expr(handler, &local);
  let carried = handler_body(handler)
      .and_then(|body| self.value_carries_capability(body, &local))
      .filter(|(source, _)| source == capability);
  ```
  ```rust
  // capability_escape_flow.rs:347-354
  if let Some((capability, handler)) =
      crate::capability_escape::region_capability(statements, value)
  {
      local.remove(capability);
      return crate::capability_escape::handler_body(handler)
          .and_then(|body| self.value_carries_capability(body, &local))
          .map(|(cap, p)| (cap, p.or(position)));
  }
  ```
- **Why it is overfitted to tests:** Every escape test in `capability_escape_tests.rs` returned the escaping closure/capability from the handler **body** (`handle Fail as h { die _m => 1 }; fn() => perform h.die("x")`). Both `infer_region` and `block_carries_capability` called `handler_body(handler)` directly instead of inspecting the full `Expr::Handler` (which includes `arms` and `return_clause`!).
- **What breaks when you move the escaping closure from the handler body into the `return` clause or a `control` arm (or escape an outer capability through an inner `handle Inner as inn`'s arm/return clause):**
  1. Zero type errors, zero capability escape errors, zero warnings.
  2. Two activations of the same static `handle` site share one static identity (`Ping@4:8`), so the second activation wrongly discharges the dead first activation's effect — the **exact soundness bug** documented in `capability_escape.rs:1-8`.
  3. At runtime, the compiled program **aborts with `unhandled effect: Ping.ping` (exit code 1)**, violating `[FAILURE-EXPLICIT]` and `[EFFECTS-INSTANCE]`.

### Minimal Reproducers (Verified Live on `target/release/osprey --run`)

#### Repro 2A — Escape via `return` clause → runtime crash `unhandled effect: Ping.ping` (EXIT=1)
```osprey
effect Ping { ping: fn() -> int }
fn reenter(tag: int, escaped) -> int = {
    let f = {
        handle Ping as h {
            ping => tag
            return _v => fn() => perform h.ping()
        }
        match tag == 1 {
            true => 0
            false => escaped()
        }
    }
    match tag == 1 {
        true => reenter(999, f)
        false => 42
    }
}
print("exploit5=" + toString(reenter(1, fn() => 0)))
```
- **Observed:** Compiles cleanly (0 errors, 0 warnings); at runtime prints `unhandled effect: Ping.ping` and exits with `EXIT=1`.

#### Repro 2B — Escape via `control` handler arm → runtime crash `unhandled effect: Ping.ping` (EXIT=1)
```osprey
effect Ping { control ping: fn() -> int }
fn reenter(tag: int, escaped) -> int = {
    let f = {
        handle Ping as h {
            ping => fn() => perform h.ping()
        }
        match tag == 1 {
            true => {
                let _ = perform h.ping()
                fn() => 0
            }
            false => {
                let v = escaped()
                fn() => v
            }
        }
    }
    match tag == 1 {
        true => reenter(999, f)
        false => 42
    }
}
print("exploit5_arm=" + toString(reenter(1, fn() => 0)))
```
- **Observed:** Compiles cleanly (0 errors, 0 warnings); at runtime prints `unhandled effect: Ping.ping` and exits with `EXIT=1`.

#### Repro 2C — Outer capability escapes via inner `handle Inner as inn` arm or `return` clause
```osprey
effect Outer { ask: fn() -> int }
effect Inner { control trig: fn() -> int }
fn escapeOuter() = {
    handle Outer as out { ask => 99 }
    {
        handle Inner as inn {
            trig => fn() => perform out.ask()
        }
        let _ = perform inn.trig()
        fn() => 0
    }
}
print("ok")
```
- **Observed:** Passes typecheck with `ok (4 statements)` — `out` escapes through `inn`'s handler arm (and similarly via `return _v => fn() => perform out.ask()`).

- **Required fix:** Both `infer_region` and `block_carries_capability` must analyze the full `Expr::Handler` (`body`, `arms`, and `return_clause`, reusing `handler_carries_capability`), and add regression tests for arm escape, return-clause escape, and nested outer-capability escape through inner `handle as` arms/return clauses.

---

## OF-03 — MODERATE: Bounded termination overfits to `_` wildcard and `[p, 1]` argument order

- **File:** `src/toolchain/crates/osprey-types/src/effect_rows/bounded.rs:36-52`, `bounded.rs:152-158`
- **Overfitted code:**
  1. `arm_truths` handles `Pattern::Wildcard` (`_`) as the complement of the earlier boolean literal arm, but returns `None` for `Pattern::Binding(name)` (e.g. `other => loop(i + 1, n)`).
  2. `steps` handles commutative `1 + p` for `+`, but for `wrapAdd`/`satAdd` ONLY checks `matches!(arguments.as_slice(), [p, step] if is_p(p) && one(step))` — rejecting commutative `wrapAdd(1, i)` and `satAdd(1, i)`.
- **Verified Live Repro (`target/release/osprey`):**
  ```osprey
  fn loopWild(i: int, n: int) -> int = match i < n { false => i, _ => loopWild(i + 1, n) }       // ACCEPTED as total
  fn loopBind(i: int, n: int) -> int = match i < n { false => i, other => loopBind(i + 1, n) }   // REJECTED as div!
  fn loopSatComm(i: int, n: int) -> int = match i < n { true => loopSatComm(satAdd(1, i), n), false => i }   // REJECTED as div!
  fn loopWrapComm(i: int, n: int) -> int = match i < n { true => loopWrapComm(wrapAdd(1, i), n), false => i } // REJECTED as div!
  ```
  Passing `loopWild` to an `extern` C callback passes; renaming `_` to `other` or commuting `satAdd(i, 1)` to `satAdd(1, i)` fails with `The C callback may run forever: Osprey cannot prove that the code it calls terminates.`

---

## OF-04 — CRITICAL: Checked-add TCO (`tco.rs`) overfits to `collatz`/`digitSum` → invalid LLVM IR crash, silent wrong `ArithKind` fault, dropped side effects, AND 100% unbounded ARC/Ownership memory leak

- **File:** `src/toolchain/crates/osprey-codegen/src/tco.rs:223-381`
- **Why it is overfitted to benchmarks:** `try_emit_checked_add_tco` was built to turn `1 + collatz(next)` into a tight `i64` accumulator loop. `eligible()` checks only that parameters/return are `i64` and that `k_expr` is `is_pure_nonneg`, NEVER checking:
  1. The type of the `match` scrutinee (`emit_match` at `tco.rs:304` hardcodes `Expr::Integer(n) => ("i64", ...)`!).
  2. Whether recursive `args` or the `match` scrutinee can fault (`DivideByZero`/`RemainderByZero`) or perform observable side effects (`perform Trace.log(...)`) BEFORE the outer addition runs!
  3. Whether the `match` scrutinee or `args` allocate managed heap objects (`try_emit_checked_add_tco` emits ZERO per-iteration ARC scope frames and ZERO releases on loop back-edge or normal return!).

### Verified Live Reproducers (`target/release/osprey`)

#### Repro 4A — Invalid LLVM IR / Clang crash on ANY sized-integer `match` scrutinee
```osprey
fn steps32(n: int) -> int = match toInt32(n) {
    0 => 0
    _ => 1 + steps32(n - 1)
}
print(toString(try steps32(5) ?: -1))
```
- **Observed:** `error: '%r6' defined with type 'i32' but expected 'i64'` at `%r7 = icmp eq i64 %r6, 0` → Clang compilation failure (`EXIT=1`). Removing recursion compiles and prints `1`.

#### Repro 4B — Silent miscompilation: WRONG `ArithKind` fault (`Overflow` instead of `DivideByZero`)
```osprey
fn withTco(n: int) -> int = match n == 0 {
    true => 0
    false => 5000000000000000000 + withTco(n - 1 + (0 * intDiv(1, n - 1)))
}
fn noTco(n: int) -> int = match n == 0 {
    true => 0
    false => {
        let sub = noTco(n - 1 + (0 * intDiv(1, n - 1)))
        5000000000000000000 + sub
    }
}
```
- **Observed:** `withTco=Overflow noTco=DivideByZero`!
- **Why:** `withTco(3)` must evaluate `withTco(2)` → `withTco(1)` → `intDiv(1, 0)` (`DivideByZero`) BEFORE any `+` executes. `tco.rs` eagerly accumulates `5e18 + 5e18` on step 2 and traps with `Overflow` before step 3 ever runs.

#### Repro 4C — Silent miscompilation: drops observable effect `perform`s on later steps
```osprey
effect Trace { log: fn(int) -> Unit }
fn withTco(n: int) -> int ![Arith, Trace, div] = match n == 0 {
    true => 0
    false => 5000000000000000000 + withTco({ perform Trace.log(n); n - 1 })
}
fn noTco(n: int) -> int ![Arith, Trace, div] = match n == 0 {
    true => 0
    false => { let sub = noTco({ perform Trace.log(n); n - 1 }); 5000000000000000000 + sub }
}
```
- **Observed:** `withTco_trace=3,2, noTco_trace=3,2,1,` — `perform Trace.log(1)` is silently dropped!

#### Repro 4D — 100% unbounded heap memory leak in BOTH `--memory=arc` AND `--memory=ownership`
```osprey
fn leakLoop(n: int) -> int = match length(toString(n)) {
    1 => 0
    _ => 1 + leakLoop(n - 1)
}
```
- **Observed LLVM IR (`--memory=arc` AND `--memory=ownership`):** Inside `L0:`, every iteration calls `@osp_alloc(i64 21)`, stores `%r4` into `%arc.s0` (clobbering the prior iteration's heap pointer without releasing it), jumps `br label %L0` with ZERO `@osp_release`/`@osp_ownership_free`, and on `L1:` returns with ZERO release of `%arc.s0`! Only `__abort.exit` ever releases `%arc.s0`.

- **Required fix:** Restrict `tco.rs` `eligible()` to pure, non-allocating, non-faulting (or proven-same-order) scrutinees and arguments (or emit per-iteration ARC frames and require non-effectful/non-div-by-zero steps + match on `disc.ty` instead of hardcoding `i64`), with regression tests for all 4 cases.

---

## OF-05 — P0 MEMORY SAFETY: Live Heap Use-After-Free in BOTH `--memory=arc` AND `--memory=ownership` (borrowing list views & pattern matches over `mut` cells)

- **Files:**
  - `src/toolchain/crates/osprey-codegen/src/arc/views.rs:36-50` (`contains_effect_or_spawn`)
  - `src/toolchain/crates/osprey-codegen/src/pattern/list.rs:91-170` (`can_stack_view`, `bind_list_arm_mode`)
  - `src/toolchain/crates/osprey-codegen/src/pattern/` (borrowing union/record/list match scrutinees loaded from `mut` cells without retaining/owning)
- **Why it is overfitted to tests:**
  1. `arc/views.rs:36` (`contains_effect_or_spawn`) only walks the AST for literal `Expr::Perform`/`Handler`/`Spawn`/`Resume` nodes — it NEVER checks whether an `Expr::Call` (like a 1-line helper `fn doReset() = perform Reset.reset()`) performs an effect that reassigns the `mut` scrutinee! So `can_stack_view` emits a non-owning stack view (`osprey_list_view_into`) pointing into `mut xs`. When `doReset()` reassigns `xs`, `xs` and all its elements are freed while `tail` still points to them.
  2. Under `--memory=ownership`, `pattern/list.rs:157-166` ALWAYS emits non-owning `osprey_list_view` even when `stack_view == false` (so even a direct `perform Reset.reset()` frees `mut xs` under a live `tail` view!).
  3. Across BOTH `--memory=arc` AND `--memory=ownership`, matching a `mut` list (`[head, ..._]`) or `mut` union/record (`Held { text }`) borrows the scrutinee's current pointer without retaining it for the arm's lifetime — so reassigning the `mut` cell in a handler arm frees the backing container and strings while the arm's pattern bindings still hold dangling pointers! (By contrast, `let t = b.text` DOES retain under ARC and IS rejected by ownership.)

### Verified Live Reproducers (Corrupted Freed Heap Output on `target/release/osprey --run`)

#### Repro 5A — `arc/views.rs` helper bypass → `osprey_list_view_into` Heap UAF in ARC & Ownership
```osprey
effect Reset { reset: fn() -> Unit }
fn doReset() -> Unit !Reset = perform Reset.reset()
fn makeStrs(n: int, prefix: string) -> List<string> = match n <= 0 {
    true => []
    false => listAppend(makeStrs(wrapSub(n, 1), prefix), prefix + toString(n))
}
fn triggerUaf() -> string = {
    mut xs = makeStrs(40, "ORIGINAL_")
    handle Reset { reset => { xs = makeStrs(2, "NEW_") } }
    match xs {
        [_, ...tail] => {
            doReset()
            let a = makeStrs(40, "POISON_AAAA_")
            let b = makeStrs(40, "POISON_BBBB_")
            let c = makeStrs(40, "POISON_CCCC_")
            let _ = listLength(a)
            let _ = listLength(b)
            let _ = listLength(c)
            (listGet(tail, 0) ?: "miss") + "|" + (listGet(tail, 20) ?: "miss") + "|" + (listGet(tail, 35) ?: "miss")
        }
        _ => "empty"
    }
}
print("uaf_str=" + triggerUaf())
```
- **Observed (`--memory=gc`):** `uaf_str=ORIGINAL_2|ORIGINAL_22|ORIGINAL_37`
- **Observed (`--memory=arc`):** `uaf_str=po\x02\x01|q\x02\x01|\`u\x02\x01` (**FREED HEAP GARBAGE / UAF!**)
- **Observed (`--memory=ownership`):** `uaf_str=o\x03\x01|\x10r\x03\x01|u\x03\x01` (**FREED HEAP GARBAGE / UAF!**)

#### Repro 5B — Direct `perform` over `mut` list `...tail` → Heap UAF in `--memory=ownership`
Replacing `doReset()` with direct `perform Reset.reset()`:
- **Observed (`--memory=gc` / `--memory=arc`):** `direct_uaf=ORIGINAL_2|ORIGINAL_22|ORIGINAL_37`
- **Observed (`--memory=ownership`):** `direct_uaf=P\t\x08|\x0b\x08|\r\x08` (**FREED HEAP GARBAGE / UAF!**)

#### Repro 5C — `[head, ..._]` AND `Held { text }` union pattern over `mut` cell → Heap UAF in BOTH `--memory=arc` AND `--memory=ownership`
```osprey
type Holder = Held { text: string } | Empty
effect Reset { reset: fn() -> Unit }
fn churn(n: int, prefix: string) -> List<string> = match n <= 0 {
    true => []
    false => listAppend(churn(wrapSub(n, 1), prefix), prefix + toString(n))
}
fn triggerUnionUaf() -> string = {
    mut h = Held { text: "ORIGINAL_" + toString(12345) }
    handle Reset { reset => { h = Empty } }
    match h {
        Held { text } => {
            perform Reset.reset()
            let a = churn(40, "POISON_AAAA_")
            let b = churn(40, "POISON_BBBB_")
            let _ = listLength(a)
            let _ = listLength(b)
            "union=" + text
        }
        Empty => "empty"
    }
}
print(triggerUnionUaf())
```
- **Observed (`--memory=gc`):** `union=ORIGINAL_12345`
- **Observed (`--memory=arc`):** `union=\x02\x01` (**FREED HEAP GARBAGE / UAF!**)
- **Observed (`--memory=ownership`):** `union=\x10&)\x02\x01` (**FREED HEAP GARBAGE / UAF!**)
- Same UAF reproduced on `[head, ..._]` over `mut xs`: GC prints `val=ORIGINAL_1`; ARC prints `val=Ю\x04\x01`; Ownership prints `val=p\t\x07`!

- **Required fix (P0 MEMORY SAFETY):**
  1. Never allow stack views (`can_stack_view`) or unretained borrows over a `mut` cell (or when any callee in the arm has non-empty effects — `views.rs` must consult `function_effects`, not just AST `Expr::Perform`!).
  2. When matching a `mut` cell whose payload is borrowed across an arm that can perform effects (directly or transitively), retain/own the loaded scrutinee (in ARC) or forbid/own-snapshot the borrow (in Ownership) so handler mutation of the cell cannot free the matched value out from under live pattern bindings.

- **Adversarial re-verification of `cff2ee6f6` + `0e376c8c1` (FAILED — STILL LIVE P0 HEAP UAF!):**
  The original bare-cell repros (`match xs`, `f(xs)`) are now fixed, **but projecting a field off a `mut` cell (`mut box = Holder { items: makeStrs(40, "ORIGINAL_") }`) completely bypasses both commits:**
  1. `match box.items { [_, ...tail] => { doReset(); ... (listGet(tail, 0) ?: "miss") + "|" + (listGet(tail, 20) ?: "miss") } }`:
     - GC: `field_uaf=ORIGINAL_2|ORIGINAL_22`
     - ARC: `field_uaf=\t\x07|P\x0c\x07` (**FREED HEAP GARBAGE / UAF!**)
     - Ownership: `field_uaf=0Y|Y` (**FREED HEAP GARBAGE / UAF!**)
  2. `readAfterReset(box.items)`:
     - GC: `arg_field=ORIGINAL_1|ORIGINAL_21`
     - ARC: `arg_field=miss|miss` (**FREED HEAP CORRUPTION / UAF!**)
     - Ownership: `arg_field=miss|miss` (**FREED HEAP CORRUPTION / UAF!**)
  - Root cause: `arc/scrutinee.rs` and `expr/arguments.rs` only check bare `mut` cell identifiers, not field/index projections rooted in a `mut` cell!

---

## OF-06 — CRITICAL: `spawn` and `finally` boundary checks (`validate_handlers.rs`) ignore forwarded closure parameters & container-stored closures → runtime abort (`unhandled effect`), skipped `finally`, and infinite deadlock

- **File:** `src/toolchain/crates/osprey-types/src/effect_rows/validate_handlers.rs:88-112` (`validate_handler_arms`, `Crossing::control_errors`)
- **Overfitted code:**
  ```rust
  if let Some(cleanup) = finally {
      let at = Crossing { context, scope, env };
      let row = at.row(cleanup);
      ...
      errors.extend(at.control_errors(&row, cleanup_pos, finally_message));
  }
  if let Expr::Spawn { body, deadline } = expression {
      let pos = crate::capability_escape::first_position(body);
      let row = at.row(body);
      if row.diverges && deadline.is_none() && !daemon_worker(body) {
          errors.push(TypeError::new(UNTIMED_DIV_SPAWN).with_pos(pos));
      }
      errors.extend(at.control_errors(&row, pos, spawn_message));
  }
  ```
- **Why it is overfitted to tests:** Unlike C callbacks (`callback_boundaries.rs`, which builds a fixed-point summary of parameter-forwarded callbacks and fails closed on `unresolved_dynamic_call`), `validate_handlers.rs` ONLY inspects `row.required` on the raw `spawn` / `finally` body! It completely ignores `row.parameter_uses` (forwarded closure parameters like `runTimed(work)` / `runUntimed(work)` / `withCleanup(work)`) AND `row.unresolved_dynamic_call` (closures fetched from `List<fn() -> int>` or records).
- **What breaks when you move `perform Boom.fail(77)` from a direct expression inside `spawn`/`finally` into a closure argument `work` or a `List<fn() -> int>`:**
  1. Direct `spawn (perform Boom.fail(77))` is properly rejected with `[ERR-FIBER]`.
  2. Wrapping the exact same `spawn work()` in a helper `fn runUntimed(work)` OR `fn runTimed(work)` OR `List<fn() -> int>` **compiles with ZERO errors** and **ABORTS AT RUNTIME with `unhandled effect: Boom.fail` (EXIT=1)**!
  3. Passing `fn() => perform Ask.ask()` (with an aborting `control once` handler `handle Ask { ask => 99 }`) into `spawn(deadline: 1000) work()` **compiles with ZERO errors** and **DEADLOCKS FOREVER** (hung 45s+ on a 1s deadline)!
  4. Wrapping `finally { let _ = work(); print("CLEANUP_AFTER_WORK_NEVER_RAN") }` in `fn withCleanup(work)` **compiles with ZERO errors**, and at runtime **`work()` ABORTS STRAIGHT OUT OF `finally`**, skipping the rest of cleanup (`finally_res=77`), violating `[EFFECTS-FINALLY-TOTAL]`!

### Minimal Reproducers (Verified Live on `target/release/osprey --run`)

#### Repro 6A — Untimed `spawn work()` with `control abort` → runtime `unhandled effect: Boom.fail` (EXIT=1)
```osprey
effect Boom { control abort fail: fn(int) -> never }
fn runUntimed(work: fn() -> int) -> int = {
    let f = spawn work()
    await(f)
}
fn trigger() -> int = {
    handle Boom { fail code => code }
    runUntimed(fn() => perform Boom.fail(77))
}
print("res=" + toString(trigger()))
```
- **Observed:** Compiles cleanly (0 errors); runtime prints `unhandled effect: Boom.fail` and exits with `EXIT=1`.
- Same runtime abort `unhandled effect: Boom.fail` (`EXIT=1`) reproduced for timed `spawn(deadline: 1000) work()` AND for `List<fn() -> int>` (`match listGet(fs, 0) { Success { value: work } => work() ... }`)!

#### Repro 6B — `finally { work() }` with `control abort` → aborts straight out of `finally`, skipping cleanup!
```osprey
effect Boom { control abort fail: fn(int) -> never }
fn withCleanup(work: fn() -> int) -> int = {
    try {
        1
    } finally {
        let _ = work()
        print("CLEANUP_AFTER_WORK_NEVER_RAN")
    } ?: 0
}
fn trigger() -> int = {
    handle Boom { fail code => code }
    withCleanup(fn() => perform Boom.fail(77))
}
print("finally_res=" + toString(trigger()))
```
- **Observed:** Compiles cleanly (0 errors); prints `finally_res=77` — `CLEANUP_AFTER_WORK_NEVER_RAN` is NEVER printed!

#### Repro 6C — `spawn(deadline: 1000) work()` with aborting `control once` → infinite hang past deadline!
```osprey
effect Ask { control ask: fn() -> int }
fn runTask(work: fn() -> int) -> int = {
    let f = spawn(deadline: 1000) work()
    await(f) ?: -1
}
fn trigger() -> int = {
    handle Ask { ask => 99 }
    runTask(fn() => perform Ask.ask())
}
print("once_abort_res=" + toString(trigger()))
```
- **Observed:** Compiles cleanly (0 errors); hangs indefinitely (timed out after 45s on a 1000ms deadline).

- **Required fix:** Apply the same forwarded-parameter boundary fixed-point and fail-closed `unresolved_dynamic_call` rule that `callback_boundaries.rs` uses for C callbacks to BOTH `spawn` (`[ERR-FIBER]`) AND `finally` (`[EFFECTS-FINALLY-TOTAL]`) (and handler arms for `div`/control), so no closure parameter or container-stored closure can smuggle a `control` effect across `spawn` or `finally`!

- **Adversarial re-verification of `c24b80aa0` (FAILED — FORWARDED `div` STILL BYPASSES `finally`, UNTIMED `spawn`, AND HANDLER ARMS!):**
  The control-effect repros (`Boom.fail`, `Ask.ask`) are now properly rejected, **but `validate_handlers.rs:128-132` only calls `at.crossing_errors(&row, pos, place)` and never checks `row.diverges` (nor `Boundary::HandlerArm`):**
  ```osprey
  fn spin(n: int) -> int = spin(wrapAdd(n, 1))
  fn withCleanup(work: fn() -> int) -> int = { try { 1 } finally { let _ = work() } ?: 0 }
  fn runUntimed(work: fn() -> int) -> int = { let f = spawn work(); await(f) }
  fn main() -> int = { let _ = withCleanup(fn() => spin(0)); let _ = runUntimed(fn() => spin(0)); 0 }
  ```
  - **Observed on `c24b80aa0`:** `ok (4 statements)` — infinite `div` loop accepted in `finally` (`[EFFECTS-FINALLY-TOTAL]`) AND untimed `spawn` (`[ERR-DEADLINE]`)!
  - Same bypass reproduced for handler arms: `fn runWithArm(work) = { handle Ping { ping => work() }; perform Ping.ping() }; runWithArm(fn() => spin(0))` → `ok (4 statements)`!

---

## OF-07 — P0 MEMORY SAFETY: ASan-confirmed Heap Buffer Underflow (`raw[-1]`) in `http_chunks_complete` (`http_client_chunks.c:142`)

- **File:** `src/toolchain/compiler/runtime/http_client_chunks.c:137-145` (`next_line`)
- **Overfitted code:**
  ```c
  static const char *next_line(ChunkWalk *w, const char *raw, const char *end) {
    size_t from = w->searched > w->pos ? w->searched : w->pos;
    const char *eol = http_find_crlf(raw + from, end);
    if (!eol) {
      w->searched = (size_t)(end - raw) - 1; // a CR at the end may yet start a CRLF
    }
    return eol;
  }
  ```
- **Why it is overfitted to tests:** Contrast with sibling `http_client_framing.c:321` (`scan->searched = len > 3 ? len - 3 : 0;`), which guards against underflow. `http_client_chunks.c:142` assumes `end > raw` (`len >= 1`) because every test calls `http_chunks_complete` with non-empty data. When `http_chunks_complete(&w, buf, 0, &frame_end)` is called with `len == 0`:
  1. `(size_t)(end - raw) - 1` underflows to `SIZE_MAX` (`18446744073709551615`).
  2. On the next call with non-empty `len` (e.g. `15`), `from = w->searched` (`SIZE_MAX`), so `raw + from` wraps around to **`raw - 1`**, and `http_find_crlf(raw - 1, end)` **reads 1 byte BEFORE the start of the heap allocation (`raw[-1]`)**!
- **Verified Live Repro (`clang -fsanitize=address`):**
  ```c
  ChunkWalk w = {0};
  size_t frame_end = 0;
  char *buf = malloc(16);
  memcpy(buf, "5\r\nhello\r\n0\r\n\r\n", 15);
  http_chunks_complete(&w, buf, 0, &frame_end);  // w.searched = SIZE_MAX
  http_chunks_complete(&w, buf, 15, &frame_end); // READ of size 1 at buf[-1]
  ```
- **Observed (AddressSanitizer):**
  ```
  ERROR: AddressSanitizer: heap-buffer-overflow on address 0x6020000000cf
  READ of size 1 at 0x6020000000cf thread T0
      #0 in http_find_crlf http_client_chunks.c:16
      #1 in next_line http_client_chunks.c:140
      #2 in http_chunks_complete http_client_chunks.c:189
  0x6020000000cf is located 1 bytes before 16-byte region [0x6020000000d0,0x6020000000e0)
  EXIT=134
  ```
  *(Note: `http_frame_complete` passes `len >= header_len > 0` after headers arrive, so this triggers on any direct `http_chunks_complete` caller receiving `len == 0`.)*
- **Required fix:** `w->searched = end > raw ? (size_t)(end - raw) - 1 : 0;` and add a `len == 0` unit test in `http_chunked_tests.c`.

---

## OF-08 — MODERATE: Dart flavor overfitting (`record_patterns.rs:53`, `operators.rs:151,201`)

Three concrete places where Dart lowering matches only the exact literal/monomorphic AST shapes in existing tests and breaks when you bind a variable, negate a literal, or add a type parameter:

1. **Inline record literal only (`dart/record_patterns.rs:53-55`):**
   `lower_value_pattern` only matches `(DartPattern::Record(slots), DartExpr::Record(values))`.
   - **Control (inline):** `switch ((a, b)) { (int x, 0) => x, _ => -1 }` → compiles and prints `42`.
   - **Mutated (bound to variable):** `final pair = (a, b); switch (pair) { (int x, 0) => x, _ => -1 }` → FAILS: `Dart flavor: a typed pattern without a matching declared slot type is not supported yet`.
2. **Positive int literal only in `double == int` (`dart/operators.rs:151`):**
   `let is_int_lit = |e: &DartExpr| matches!(e, DartExpr::Int(_));` ignores negative literals and `int` variables.
   - **Control:** `double x = -1.0; x == 1` → compiles!
   - **Mutated:** `x == -1` and `x == n` (where `int n = -1`) → FAIL: `cannot compare float with int: == needs two operands of one type`.
3. **Non-generic classes only in `operator ==` (`dart/operators.rs:201`):**
   `if overrides && other == name && args.is_empty() && other_args.is_empty()` skips `operator ==` on every generic class.
   - **Control:** `Plain(7) == Plain(7)` → compiles and prints `true`.
   - **Mutated:** `Box<String>(7, "a") == Box<String>(7, "b")` (same `operator ==` comparing `id`) → FAILS: `Box<string> values cannot be compared with ==`.

---

## OF-09 — P0 MEMORY SAFETY / SOUNDNESS ([#546](https://github.com/Nimblesite/osprey/issues/546)): Open numeric literals bypass one-way `any` erasure (#209 resurrection) + `abort_handler` casts `AnyBox*` to `i64` → raw 64-bit heap address disclosure

- **Files:**
  - `src/toolchain/crates/osprey-types/src/unify/erasure.rs:18-24` & `src/toolchain/crates/osprey-types/src/unify.rs:163`
  - `src/toolchain/crates/osprey-codegen/src/effects/abort_handler.rs:230-241` & `src/toolchain/crates/osprey-codegen/src/effects/control.rs:73`
- **Why it is overfitted to tests:**
  1. `unify.rs:158-163` explicitly documents one-way `any` erasure (`#209`: *"it printed a heap address as a decimal integer (#209)"*). Every `#209` test used a concrete typed value (`x: int`), never an **open numeric literal** (`42`, `1.5`, `ctx.is_open_literal(var) == true`). `erasure::check` (`unify/erasure.rs:21`) returns `Ok(())` for ANY `Type::Var(_)`, letting `unify(Var(lit), any)` succeed without rejecting or binding it to `any` — so `Var(lit)` later resolves to `int`/`float` while holding an erased `any` pointer!
  2. In `abort_handler.rs:230-241`, when a valid `-> any` `control abort` handler has `42` (`LType::I64`) on its body/first arm and `toAny("boom")` (`LType::Any`) on a later arm, `initial_answer_shape` chooses `LType::I64` and `coerce_to_answer` runs `ptrtoint i8* %any_box to i64`, silently turning `AnyBox("boom")` into a decimal integer (and leaking it under ARC)!

### Verified Live Reproducers (`target/release/osprey --run`)

#### Repro 9A — `List<int> = [42, toAny("boom")]` leaks raw 64-bit heap address as `int`
```osprey
fn toAny(s: string) -> any = s
fn badList() -> List<int> = [42, toAny("boom")]
print("item=" + toString(listGet(badList(), 1) ?: -1))
```
- **Control (`[toAny("boom"), 42]`):** rejected (`an any value cannot be used as int`).
- **Observed (`[42, toAny("boom")]`):** compiles cleanly (0 errors) → prints **`item=48696022384`**!

#### Repro 9B — `Map<string, int> = {"a": 42, "b": toAny("boom")}` leaks raw 64-bit heap address as `int`
```osprey
fn toAny(s: string) -> any = s
fn badMap() -> Map<string, int> = {"a": 42, "b": toAny("boom")}
print("map_addr=" + toString(mapGet(badMap(), "b") ?: -1))
```
- **Observed:** compiles cleanly (0 errors) → prints **`map_addr=50453566832`**!

#### Repro 9C — `control abort` handler with `42` in `-> int` leaks raw heap address; with `1.5` in `-> float` crashes codegen
```osprey
effect Boom { control abort fail: fn(int) -> never }
fn toAny(s: string) -> any = s
fn leakHeapAddr(doFail: bool) -> int = {
    handle Boom { fail _ => toAny("boom") }
    match doFail { true => perform Boom.fail(1) false => 42 }
}
print("addr=" + toString(leakHeapAddr(true)))
```
- **Control (replacing `42` with `x: int`):** rejected.
- **Observed (`42`):** compiles cleanly (0 errors) → prints **`addr=32086578544`**!
- **Observed (`1.5` in `-> float` or `[1.5, toAny("boom")]`):** passes typechecker (0 errors) → crashes codegen: `cannot read through an erased any: match its structure instead. Fix that code, and report it as a compiler bug if the checker accepted it.`

#### Repro 9D — Valid `-> any` `control abort` handler silently corrupts `toAny("boom")` into `int:<heap_addr>` (GC & ARC)
```osprey
effect Boom { control abort fail: fn(int) -> never }
fn toAny(s: string) -> any = s
fn testJoin(doFail: bool) -> any = {
    handle Boom { fail _ => toAny("boom") }
    match doFail { true => perform Boom.fail(1) false => 42 }
}
fn showAny(v: any) -> string = match v {
    n: int => "int:" + toString(n)
    s: string => "str:" + s
    _ => "other"
}
print(showAny(testJoin(false)) + " | " + showAny(testJoin(true)))
```
- **Control (plain `match` with `42` and `toAny("boom")` in `-> any`):** prints `int:42 | str:boom`.
- **Observed (GC & ARC):** prints **`int:42 | int:30723429792`** (and for 2 abort arms `a => 42, b => toAny("boom")`: **`a=int:42 | b=int:33328092592`**)!

---

## OF-10 — P0 MEMORY SAFETY (`SIGSEGV` `EXIT=139`) ([#547](https://github.com/Nimblesite/osprey/issues/547)): `List<any>`, `Map<K, any>`, & `Channel<any>` store unboxed concrete values → instant segfault on `listAppend`/`listPrepend`/`mapSet`/map literals & heap address disclosure

- **Files:**
  - `src/toolchain/crates/osprey-codegen/src/collections.rs:348-352` (`list_insert`: `listAppend`, `listPrepend`)
  - `src/toolchain/crates/osprey-codegen/src/collections/maps.rs:28-31` (`map_set`) & `maps.rs:205-221` (`gen_map_literal`)
  - `src/toolchain/crates/osprey-codegen/src/listlit.rs:178-198` (`gen_list`)
  - `src/toolchain/crates/osprey-codegen/src/fiber.rs` (`send`/`recv` on `Channel<any>`)
- **Why it is overfitted to tests:** Every existing `List<any>` / `Map<K, any>` test pre-wrapped elements with `toAny(...)` or put an `any` value first. None of the collection insertion/literal emitters check whether the target container holds `any` elements and call `anybox::box_any(cg, val)` before storing!
- **Verified Live Reproducers (`target/release/osprey --run`):**
  1. `let xs: List<any> = [toAny("hi")]; let ys = listAppend(xs, 42); toString(listGet(ys, 1) ?: toAny("err"))` → **`EXIT=139` (`SIGSEGV`)!** (Same `SIGSEGV` for `listAppend(xs, "hello")` AND `listPrepend(xs, 42)`!)
  2. `let m: Map<string, any> = {"x": toAnyInt(1)}; let m2 = mapSet(m, "y", "hello"); toString(mapGet(m2, "y") ?: toAnyInt(-1))` → **`EXIT=139` (`SIGSEGV`)!**
  3. `fn makeMap() -> Map<string, any> = {"a": "hello", "b": toAnyInt(42)}; toString(mapGet(makeMap(), "a") ?: toAnyInt(-1))` → **`EXIT=139` (`SIGSEGV`)!** (Same `SIGSEGV` for `{"a": 42, "b": toAny("hello")}`! And `showAny` silently prints `a=other b=int:42` in BOTH entry orders!)
  4. `List<any>` literal order bug: `[toAnyInt(42), "hello"]` prints `0=int:42 1=str:hello`; `["hello", toAnyInt(42)]` crashes codegen (`cannot read through an erased any`); `[42, toAny("hello")]` prints raw heap address `0=int:42 1=int:51212604784`!
  5. `Channel<any>`: `send(chAny, toAny("hi")); send(chAny, 42); toString(recv(chAny)) + "|" + toString(recv(chAny))` → prints **`chan_mixed=44770219376|42`** (raw 64-bit heap address)!
  6. **Generic union/record constructors instantiated at `any` (`aggregate/construct.rs:30-45`):**
     - `let o: Option<any> = Some { value: 42 }; match o { Some { value } => toString(value), None => "none" }` → **`EXIT=139` (`SIGSEGV`)!**
     - `type GBox<T> = { item: T }; let b1: GBox<any> = GBox { item: 42 }; toString(b1.item)` → **`EXIT=139` (`SIGSEGV`)!** (While non-generic `Wrap { v: any }` works and prints `42`!)

---

## OF-11 — CRITICAL ([#548](https://github.com/Nimblesite/osprey/issues/548)): `op.starts_with("Arith")` misclassifies any user effect starting with `"Arith"` (e.g. `effect Arithmetic`) as sealed `Arith` → runtime abort `unhandled effect: Arithmetic.fail` (`EXIT=1`)

- **Files:**
  - `src/toolchain/crates/osprey-codegen/src/effects/arith_tag.rs:131`
  - `src/toolchain/crates/osprey-codegen/src/effects/local_try.rs:77,88`
- **Overfitted code:** `op.starts_with(osprey_ast::ARITH_EFFECT)` checks `"Arith"` without a trailing `"."`!
- **Verified Live Reproducer (`target/debug/osprey --run`):**
  ```osprey
  effect Arithmetic { control abort fail: fn(int) -> never }
  fn trigger(x: int) -> int !Arithmetic = match x < 0 {
      true => perform Arithmetic.fail(x)
      false => x
  }
  fn run(x: int) -> int = {
      handle Arithmetic { fail code => code }
      trigger(x)
  }
  print("res=" + toString(run(-5)))
  ```
  - **Observed (`effect Arithmetic`):** compiles cleanly (0 errors) → runtime aborts with **`unhandled effect: Arithmetic.fail` (`EXIT=1`)**!
  - **Control (`sed 's/Arithmetic/MyEff/g'` — identical program renamed):** prints **`res=-5` (`EXIT=0`)**!

---

## OF-12 — CRITICAL ([#549](https://github.com/Nimblesite/osprey/issues/549)): Landin's knot tied through a `mut` cell reassigned in a handler arm bypasses `[ERR-DEADLINE]`, `[EFFECTS-FINALLY-TOTAL]`, and `[ERR-FIBER]` → stack exhaustion abort (`EXIT=71`)

- **Files:** `src/toolchain/crates/osprey-types/src/effect_rows/projections.rs`, `termination.rs`, `validate_handlers.rs`, `callback_boundaries.rs`
- **Why it is overfitted to tests:** Every Landin's knot test (`Fix = Roll { u: fn(Fix) -> int }`) tied the knot through a non-positive nominal data type or `any`! When you tie the exact same knot through a **`mut` cell reassigned inside a handler arm**, the effect/termination checker never detects the cycle through `Stmt::Assignment` and considers `f()` total (`![]`)!
- **Verified Live Reproducers (`target/release/osprey`):**
  ```osprey
  effect Step { step: fn() -> int }
  fn tieKnot() -> int = {
      mut f = fn() => 0
      handle Step {
          step => {
              f = fn() => { f() }
              0
          }
      }
      let _ = perform Step.step()
      f()
  }
  fn main() -> int = {
      let f = spawn tieKnot()
      await(f)
  }
  ```
  - **Untimed `spawn tieKnot()`:** typechecks `ok (3 statements)` (0 errors!) → runs and **aborts with `osprey: stack exhausted` (`EXIT=71`)**!
  - **`finally { let _ = f() }`:** typechecks `ok` (0 errors!) → runs and **aborts with `osprey: stack exhausted` (`EXIT=71`)**!
  - **C callback `extern fn takeCb(cb: fn() -> int) -> int ![]` (`takeCb(f)`):** typechecks **`ok (4 statements)`** (0 errors!)!
- **Fix:** a lambda that captures a `mut` cell some assignment gives a lambda now carries `div` (`effect_rows/knots.rs`), so every cycle through a reassigned cell is `div`. The boundary validator also builds a handler body's environment from its arms' writes, as the row analysis does, so a cell an arm sets to divergent code is rejected when handed to C. `div_rejected_in_arms_finally_callbacks` (Default and ML) pins the untimed `spawn`, `finally`, relayed and C callback knots and an accepted `steady` control. `KnotProofs.lean` (`6ee4322aa`) proves the rule in the Osprey kernels.

---

## OF-13 — CRITICAL ([#550](https://github.com/Nimblesite/osprey/issues/550)): Aborting `mapList`/`filterList`/`toList` under `try` or `control abort` leaks 100% of `OspreyListBuilder`, trie nodes, and pushed elements in BOTH `--memory=arc` AND `--memory=ownership`

- **Files:** `src/toolchain/compiler/runtime/list_rebuild.c:23-56`, `src/toolchain/crates/osprey-codegen/src/iter.rs`
- **Why it is overfitted to tests:** `osprey_list_builders_discard()` only runs on coroutine pthread abandonment (`effects_coro.c`). Since `ae_errors` lowered `Arith` (`try`) and `control abort` onto same-thread `OspAbortCtx`/`SwiftError`/`local_try`, nothing frees or unlinks an unsealed `OspreyListBuilder` on abort!
- **Verified Live Reproducers (`OSPREY_ARC_DEBUG=1` & `OSPREY_OWNERSHIP_DEBUG=1`):**
  - 100 iterations of `try mapList(["a","b","c","d","e"], fn(s) => match s == "d" { true => toString(intDiv(1, 0)), false => "HEAVY_" + s + "_" + toString(i) })`:
    - `--memory=arc`: **`[osp-arc] exit: 500 live objects, 35 KiB (+0 immortal)`** (+ 100 `calloc`'d `OspreyListBuilder`s stuck on `g_live_builders`!).
    - `--memory=ownership`: **`[osp-ownership] exit: 500 live objects, 35 KiB (+0 immortal)`**!
  - Same leak on `try toList(map(range(0, 5), ...))` (5 live objects/call), `try filterList(...)` (2 live objects/call), and user `control abort` `handle Boom { stop => 0 }; mapList(...)` (4 live objects/call).
  - **Sibling leak 1 (`iter/sort_by.rs:182-187`):** 100 aborting `try listSortBy([3,1,4,...], fn(a,b) => intDiv(a-b, 0))` calls leak **100 live objects (7 KiB) in ARC** and **200 live objects (14 KiB — BOTH `src` & `dst` scratch buffers!) in Ownership**!
  - **Sibling leak 2 (`iter.rs:195-210` `acc_init`):** 100 aborting `try fold(map(range(0, 5), fn(i) => intDiv(10, 3 - i)), "SEED_" + toString(n), ...)` calls leak **100 live heap strings in BOTH ARC & Ownership** (managed accumulator sits in raw `alloca i64`, never released when `map`/`filter` aborts before `acc_step`)!
- **Safety note:** Do NOT call thread-wide `osprey_list_builders_discard()` on `try`/`control abort` unwind — that would UAF an outer live `mapList` on the same thread! Discard only the aborting loop's own builder via an ARC/unwind-tracked slot.

---

## OF-14 — MODERATE ([#551](https://github.com/Nimblesite/osprey/issues/551)): `structuralEquals` crashes codegen on inline `Map` literals while `let`-bound maps and inline `List` literals work

- **File:** `src/toolchain/crates/osprey-codegen/src/structural_equals/constructed.rs:15-26`
- **Verified Live Reproducers (`target/release/osprey --run`):**
  - `let m1 = {"a": 1, "b": 2}; let m2 = {"b": 2, "a": 1}; structuralEquals(m1, m2)` → prints **`true`** (`EXIT=0`).
  - `structuralEquals([1, 2], [1, 2])` → prints **`true`** (`EXIT=0`).
  - `structuralEquals({"a": 1, "b": 2}, {"b": 2, "a": 1})` → **CODEGEN CRASH (`EXIT=1`):** `Osprey cannot compile this code yet: structuralEquals cannot compare an unresolved type.` (Same for `{"a": 1.0}`!)
- **Fix (`827d0f304`):** `structural_equals/constructed.rs::operand_type` types a map literal from its entries (`Map<string, V>`, keys are strings in both inference and the map builder), so inline maps compare. `structural_equals.test.osp` adds eight inline-literal checks (reordered keys, floats, differing values and keys, literal against pipeline, list values); gc, arc, ownership and wasm32 pass, and the Python flavor's dict literal works too.

---

## OF-15 — HIGH ([#552](https://github.com/Nimblesite/osprey/issues/552)): `Map<string, V>` silently truncates embedded-NUL string keys (`strcmp`) & `emit.rs:169` truncates NUL string literals

- **Files:**
  - `src/toolchain/compiler/runtime/map_runtime_hamt.c:25-37` (`hash_string` loops `while (*s != '\0')`)
  - `src/toolchain/compiler/runtime/map_runtime_hamt.c:55-65` (`osprey_map_keys_equal` calls `strcmp(sa, sb) == 0`)
  - `src/toolchain/crates/osprey-codegen/src/builder/emit.rs:169-180` (`string_constant` emits `"a\0b"` as unowned `.rodata` instead of `OSP_MEM_STRING`)
- **Verified Live Reproducers (`target/release/osprey --run`):**
  1. Using `jsonDecodePython` (which preserves `\u0000` per `[PORT-STRING-NUL-KEYS]`):
     `k1 = "a\0b"` (`length == 3`, `byteAt(2) == 98`), `k2 = "a\0c"` (`length == 3`, `byteAt(2) == 99`), `k3 = "a"`.
     - `k1 == k2` is `false`; `k1 == k3` is `false`; `listContains([k1], k2)` is `false`; `structuralEquals(k1, k2)` is `false`.
     - Yet `let m = mapSet(mapSet(Map(), k1, 1), k2, 2)` prints **`mlen=1 v1=2 v2=2 v3=2`** (`k2` silently overwrote `k1`, and uninserted `"a"` returns `2`!), and `structuralEquals(mapSet(Map(), k1, 1), mapSet(Map(), k2, 1))` prints **`true`**!
  2. String literals: `length("a\0b")` prints `1` (expected `3`), `"a\0b" == "a\0c"` prints `true` (expected `false`) — even though `arc/views.rs:347` excludes `lit.contains('\0')` from rodata.

---

## OF-16 — P0 SHOWSTOPPER ([#553](https://github.com/Nimblesite/osprey/issues/553)): `usefulness::nested` omits `Pattern::List` & `exhaustive.rs` omits `List<T>` → EVERY non-exhaustive top-level `List` match compiles with 0 errors → `SIGTRAP` (`EXIT=133`), NULL `string` `(null)`, & 100% `[ERR-MATCH]` bypass

- **Files:**
  - `src/toolchain/crates/osprey-types/src/pattern/usefulness.rs:84-97` (`nested()` has NO `Pattern::List` arm — returns `false`, so Maranget's `list_space` matrix is NEVER called for top-level list matches!)
  - `src/toolchain/crates/osprey-types/src/pattern/exhaustive.rs:28-56` (`check_exhaustive` omits `List<T>` completely!)
- **Verified Live Reproducers (`target/release/osprey`):**
  1. `fn badStrList(xs: List<string>) -> string = match xs { [] => "empty", [a, b, ..._] => a + ":" + b }` called with `["only_one"]`:
     - Compiles with **0 errors**!
     - Release (GC & ARC): prints **`(null)`** (NULL `string` pointer returned via LLVM `unreachable` UB!).
     - `--debug`: **`EXIT=133` (`SIGTRAP` crash!)**.
     - Even single-arm `match xs { [] => "empty" }` on `["boom"]` compiles with 0 errors and hits **`EXIT=133` (`SIGTRAP`)** under `--debug`!
  2. `fn badNested(xs: List<bool>) -> int = match xs { [] => 0, [true, ..._] => 1, [_, true, ..._] => 2 }` called with `[false]`:
     - Compiles with **0 errors** → prints **`2`** (executes non-matching arm via LLVM `unreachable` UB!).
  3. `fn badResList(xs: List<Result<int, ArithFault>>) -> int = match xs { [] => 0, [Success { value }, ..._] => value }` called with `[try intDiv(1, 0)]`:
     - Compiles with **0 errors** (**100% bypass of `[ERR-MATCH]`** — ZERO `Failure` arm!) → prints **`res=0`**!

---

## OF-17 — P0 SHOWSTOPPER ([#554](https://github.com/Nimblesite/osprey/issues/554)): `usefulness.rs:124` filters out `Space::Any` witness for open-scalar or-patterns (`1 | 2`, `"a" | "b"`) → `SIGTRAP` (`EXIT=133`) & silent wrong arm

- **File:** `src/toolchain/crates/osprey-types/src/pattern/usefulness.rs:122-125`
- **Overfitted code:**
  ```rust
  let witness = self
      .useful_in(&rows, &[Space::Any], erased)
      .filter(|witness| erased || !matches!(witness.first(), Some(Space::Any)));
  ```
- **Why it is overfitted to tests:** Single-literal scalar matches (`match x { 1 => 10 }`) go through `exhaustive.rs::check_exhaustive`'s `open_scalar` check and get rejected. Adding an or-pattern (`match x { 1 | 2 => 10 }`) flips `nested()` to `true`, routing to `check_nested_match`, where line 124 throws away `[Space::Any]`!
- **Verified Live Reproducers (`target/release/osprey`):**
  1. `fn badOrInt(x: int) -> int = match x { 1 | 2 => 10 }` on `x = 99`: compiles with **0 errors** → **`EXIT=133` (`SIGTRAP`)** in `--debug`, prints **`or_int=10`** in release!
  2. `fn badOrStr(s: string) -> string = match s { "a" | "b" => "ok" }` on `s = "nope"`: compiles with **0 errors** → **`EXIT=133` (`SIGTRAP`)** in `--debug`, prints **`or_str=ok`** in release!

---

## OF-18 — CRITICAL ([#555](https://github.com/Nimblesite/osprey/issues/555)): `{ x: n: int }` on an erased `any` row skips runtime type check → prints `typed=int:hello` on `Pt { x: "hello" }` & crashes codegen on `wrapAdd(n, 1)` / `length(s)`

- **Files:**
  - `src/toolchain/crates/osprey-codegen/src/pattern/erased.rs:24-35` (`gen_erased_match` checks ONLY `DescKey::Row` and never tests `Pattern::TypeAnnotated` field sub-patterns!)
  - `src/toolchain/crates/osprey-codegen/src/pattern/structural.rs:140-156` (`bind_row_children` binds `n` directly to raw `LType::Any` child box!)
- **Verified Live Reproducers (`target/release/osprey --run`):**
  1. `type Pt = { x: string }; match toAny(Pt { x: "hello" }) { { x: n: int } => "int:" + toString(n), { x: s: string } => "str:" + s, _ => "other" }` → prints **`typed=int:hello`**!
  2. `{ x: n: int } => wrapAdd(n, 1)` & `{ x: s: string } => length(s)` pass typecheck with 0 errors → crash codegen with `cannot read through an erased any: match its structure instead. Fix that code, and report it as a compiler bug if the checker accepted it.`!

---

## OF-19 — HIGH ([#556](https://github.com/Nimblesite/osprey/issues/556)): UBSan-confirmed signed `int64_t` overflow in `tensor_file.c:283` (`data_start + begin`) on untrusted safetensors input

- **File:** `src/toolchain/compiler/runtime/tensor_file.c:283` (`*span = (OspTensorSpan){data_start + begin, t, (end - begin) / width};`)
- **Verified Live Reproducer (`clang -fsanitize=undefined -fno-sanitize-recover=all`):**
  Safetensors header `{"w":{"dtype":"F32","shape":[1],"data_offsets":[9223372036854775800,9223372036854775804]}}` →
  `tensor_file.c:283:38: runtime error: signed integer overflow: 98 + 9223372036854775800 cannot be represented in type 'int64_t'` (`EXIT=134`)!

---

## OF-20 — HIGH ([#557](https://github.com/Nimblesite/osprey/issues/557)): `@osprey/re` fails 5/5 CPython `re` oracle tests on backreferences & lookbehind captures

- **Files:** `src/osprey/packages/re/src/engine.py:231,239,282`, `src/osprey/packages/re/src/escapes.py:132`
- **Verified Live Diffs vs CPython `re`:**
  1. `fullmatch(r"(a)?\1", "")`: CPython = `False` (`None`); `@osprey/re` = **`some:""`** (`engine.py:231` treats `start < 0` as success instead of `backtrack`!).
  2. `fullmatch(r"(a)\1", "aA", IGNORECASE)`: CPython = `True`; `@osprey/re` = **`none`** (`compare_span` ignores `IGNORECASE`!).
  3. `fullmatch(r"(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)\10", "abcdefghijj")`: CPython = `True`; `@osprey/re` = **`none`** (`escapes.py:132` reads only 1 digit `\1` + `'0'`!).
  4. `fullmatch(r"(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)\10", "abcdefghija0")`: CPython = `False`; `@osprey/re` = **`some:"abcdefghija0"`**!
  5. `search(r"(?<=(a))b", "ab").group(1)`: CPython = `"a"`; `@osprey/re` = **`Failure`** (`engine.py:282` passes `keep = 0` in `lookbehind_run`!).

---

## OF-21 — MODERATE ([#558](https://github.com/Nimblesite/osprey/issues/558)): `@osprey/jinja2` `default(..., boolean=true)` silently ignores keyword argument `boolean=true`

- **File:** `src/osprey/packages/jinja2/src/filters.py:124-132,251,296`
- **Verified Live Repro:**
  - `{{ empty | default('fallback', true) }}` (positional) → `fallback`
  - `{{ empty | default('fallback', boolean=true) }}` (keyword, literally documented in `f_default`'s own docstring `|default(d, boolean=false)`) → **`""`** (silently dropped because `f_default` never receives `kwargs`, and `f_map` passes `[]` instead of `kwargs`!).

---

## OF-22 — HIGH ([#559](https://github.com/Nimblesite/osprey/issues/559)): `websocket_send` races `websocket_close` — TSan-confirmed data race on `ws->is_connected` + heap UAF on `ws->mutex`/`ws->socket_fd`

- **File:** `src/toolchain/compiler/runtime/websocket_client_runtime.c:130-178`
- **Overfitted code:** `websocket_send` drops `runtime_mutex` after the table lookup, then reads `ws->is_connected` (line 139) and locks `ws->mutex` with no lock held, while `websocket_close` sets `is_connected = false` and `free(ws)` under `runtime_mutex` only. The existing tests only ever close from the same fiber that sends.
- **Verified Live Reproducer (`clang -fsanitize=thread`, 2 threads: tight `websocket_send` loop vs `websocket_close` after random delay, real loopback WS):**
  ```
  WARNING: ThreadSanitizer: data race (pid=47326)
    Write of size 1 ... #0 websocket_close websocket_client_runtime.c:160
    Previous read of size 1 ... #0 websocket_send websocket_client_runtime.c:139
    Location is heap block of size 88 ... #1 ws_register websocket_client_runtime.c:78
  SUMMARY: ThreadSanitizer: data race websocket_client_runtime.c:160 in websocket_close
  EXIT=134
  ```

---

## OF-23 — CRITICAL ([#560](https://github.com/Nimblesite/osprey/issues/560)): `select { v = recv(ch) }` crashes codegen when nothing else fixes the channel element type

- **File:** `src/toolchain/crates/osprey-codegen/src/fiber.rs:277` (error site); root cause in `select`-arm typing.
- **Why it is overfitted to tests:** every `select` test calls `send(ch, v)` before `select { a = recv(ch) }`, which fixes `T` from the sent value. A pure-consumer channel (the canonical producer/consumer shape) never works in `select`, while a bare `recv(ch)` on the same channel infers `T` fine and the spec says `T` is inferred from use.
- **Verified Live:** `match Channel(4) { Success { value: ch } => select { v = recv(ch) => ..., timeout(10) => ... } }` typechecks `ok`, then fails with *"this channel's element type did not reach `recv` … report it as a compiler bug if the checker accepted it."* (EXIT=1). Controls: bare `recv(ch)` compiles; `send` first compiles; `let ch: Channel<int>` annotation compiles.
- **Status:** logged only, per the user order to stop opening non-P0 findings during finish mode.

---

## Final regression sweep (23:50 AEDT, HEAD `db7fcb286`, `target/release/osprey` 23:02)

All 22 verified-fixed findings re-run against the current binary with every original reproducer plus adversarial extras (`/tmp/overfit_probes/sweep.sh`, 45 checks): **45/45 pass, 0 regressions.** Covers OF-01…OF-18, OF-20…OF-22 across GC, ARC (`OSPREY_ARC_DEBUG` 0 live objects) and ownership (`OSPREY_OWNERSHIP_DEBUG` 0 live objects), plus the L87 deadline polls (try-wrapped spin, mutual recursion, generic monofn). OF-07 (ASan) and OF-19 (UBSan) were verified at the C level earlier tonight.

**Scoreboard: 23 findings filed as #538–#560. 22 verified fixed and regression-clean. 1 (`OF-08` Dart flavor) deferred by user order as a non-goal on `ae_errors`. 1 (`OF-23` `select`-arm `recv` codegen crash, #560) logged in finish mode without an owner.**
