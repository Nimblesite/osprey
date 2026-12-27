//! Local-exit `try` lowering tests [ERR-MODEL-SEVEN] [ARITH-CHECKED].
use super::*;

#[test]
fn local_try_emits_direct_branches_with_no_handler_frame_or_coroutine() {
    let ir = module(
        "fn shareTry(total: int, parts: int) = try intDiv(total, parts)\n\
         fn blendTry(a: int, b: int, c: int, d: int) = try (intDiv(a * b + c, d - a) % (b + c))\n\
         fn main() = print(\"${shareTry(10, 3)} ${blendTry(2, 3, 4, 5)}\")\n",
    );
    let share = function_body(&ir, "define internal { i64, i8, i8* }* @shareTry(");
    let blend = function_body(&ir, "define internal { i64, i8, i8* }* @blendTry(");
    for (name, body) in [("shareTry", &share), ("blendTry", &blend)] {
        assert!(
            !body.contains("__osprey_coro_"),
            "{name} must not spawn a coroutine:\n{body}"
        );
        assert!(
            !body.contains("__osprey_handler_"),
            "{name} must not push a handler frame:\n{body}"
        );
        assert!(
            !body.contains("osp.arith.fault."),
            "{name} must branch directly to the local fault block:\n{body}"
        );
        assert!(
            body.contains("phi i8*"),
            "{name} must merge ArithKind singletons at one local fault block:\n{body}"
        );
    }
}

#[test]
fn local_try_finally_inlines_cleanup_without_coroutine_or_handler_frame() {
    let ir = module(
        "fn guarded(a: int, b: int) = try { intDiv(a, b) } finally { print(\"closed\") }\n\
         fn main() = print(\"${guarded(10, 0)}\")\n",
    );
    let body = function_body(&ir, "define internal { i64, i8, i8* }* @guarded(");
    assert!(
        !body.contains("__osprey_coro_") && !body.contains("__osprey_handler_"),
        "local try..finally must emit no coroutine or handler frame:\n{body}"
    );
    assert!(
        !body.contains("__osprey_finalizer_push"),
        "control-free local try..finally must inline cleanup without runtime finalizer push:\n{body}"
    );
}

#[test]
fn narrow_float_literal_divisors_that_underflow_to_zero_emit_zero_guard() {
    let ir = module(
        "fn bad16(x: float16) -> Result<float16, ArithFault> = try (x / 0.0000000001)\n\
         fn ok16(x: float16) -> float16 = x / 0.001\n\
         fn bad32(x: float32) -> Result<float32, ArithFault> = try (x / 0.0000000000000000000000000000000000000000000001)\n\
         fn ok32(x: float32) -> float32 = x / 0.0000000001\n\
         fn main() = print(\"${bad16(1.0)} ${ok16(1.0)} ${bad32(1.0)} ${ok32(1.0)}\")\n",
    );
    let bad16 = function_body(&ir, "define internal { i64, i8, i8* }* @bad16(");
    let ok16 = function_body(&ir, "define internal i16 @ok16(");
    let bad32 = function_body(&ir, "define internal { i64, i8, i8* }* @bad32(");
    let ok32 = function_body(&ir, "define internal float @ok32(");
    assert!(
        bad16.contains("fcmp oeq"),
        "bad16 must guard zero:\n{bad16}"
    );
    assert!(
        !ok16.contains("fcmp oeq"),
        "ok16 must elide zero guard:\n{ok16}"
    );
    assert!(
        bad32.contains("fcmp oeq"),
        "bad32 must guard zero:\n{bad32}"
    );
    assert!(
        !ok32.contains("fcmp oeq"),
        "ok32 must elide zero guard:\n{ok32}"
    );
}

#[test]
fn arith_tag_mutual_tail_call_and_zero_owner_frames() {
    let ir = module(
        "fn isEven(n: int) -> int = if n == 0 { 1 } else { isOdd(n - 1) }\n\
         fn isOdd(n: int) -> int = if n == 0 { 0 } else { isEven(n - 1) }\n\
         fn main() = print(\"${isEven(10)}\")\n",
    );
    let even = function_body(&ir, "define internal { i64, i64 } @isEven(i64 %$p0)");
    let odd = function_body(&ir, "define internal { i64, i64 } @isOdd(i64 %$p0)");
    testkit::contents(
        &even,
        &["tail call { i64, i64 } @isOdd(", "ret { i64, i64 }"],
        &["%__ctx", "@osp.arith.fault", "@__osprey_owner_frame_push"],
    );
    testkit::contents(
        &odd,
        &["tail call { i64, i64 } @isEven(", "ret { i64, i64 }"],
        &["%__ctx", "@osp.arith.fault", "@__osprey_owner_frame_push"],
    );
}

#[test]
fn wasm_mutual_tail_returns_leave_pending_aborts_for_the_parent() {
    let src = "effect Stop { control abort stop: fn(int) -> never }\n\
               fn isEven(n: int) -> int ! Stop = if n == 0 { 1 } else if n < 0 { perform Stop.stop(-1) } else { isOdd(n - 1) }\n\
               fn isOdd(n: int) -> int ! Stop = if n == 0 { 0 } else { isEven(n - 1) }\n\
               fn parent(n: int) -> int = {\n\
                   handle Stop {\n\
                       stop code => code\n\
                   }\n\
                   isEven(n)\n\
               }\n\
               fn main() = print(\"${parent(10)}\")\n";
    let ir = compile_wasm_program(&parsed(src, Flavor::Default)).expect("wasm codegen");
    for (caller, callee) in [("isEven", "isOdd"), ("isOdd", "isEven")] {
        let body = function_body(&ir, &format!("define internal i64 @{caller}(i64 %$p0)"));
        let call_site = format!(" = tail call i64 @{callee}(");
        let mut lines = body.lines().map(str::trim);
        let forwarded = lines.find_map(|line| line.split_once(&call_site).map(|(value, _)| value));
        assert!(
            forwarded
                .is_some_and(|value| lines.next() == Some(format!("ret i64 {value}").as_str())),
            "{caller} must return {callee}'s result directly:\n{body}"
        );
    }
    let body = function_body(&ir, "@parent(i64 %$p0)");
    shows(
        &body,
        &["call i64 @isEven(", "@__osprey_abort_ctx", "icmp ne i64"],
    );
}

#[test]
fn wasm_arith_tag_returns_multivalue_and_avoids_multi3() {
    let src = "effect Stop { control abort stop: fn(int) -> never }\n\
               fn fib(n: int) -> int = if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\n\
               fn scaled(a: int, b: int) -> int = a * b + satMul(a, b)\n\
               fn bridged(x: int) -> int = {\n\
                   handle Stop { stop code => code }\n\
                   intDiv(10, x)\n\
               }\n\
               fn main() = print(\"${fib(10) + scaled(3, 4)} ${try bridged(0)}\")\n";
    let ir = compile_wasm_program(&parsed(src, Flavor::Default)).expect("wasm codegen");
    let fib = function_body(&ir, "define internal { i64, i64 } @fib(i64 %$p0)");
    testkit::contents(
        &fib,
        &["call { i64, i64 } @fib(", "ret { i64, i64 }"],
        &["@__osprey_abort_target", "@__osprey_abort_ctx"],
    );
    let scaled = function_body(
        &ir,
        "define internal { i64, i64 } @scaled(i64 %$p0, i64 %$p1)",
    );
    runs_checked(&ir, &scaled, "mulSignedByParts.i64", "mul i64 ");
    testkit::contents(&ir, &[], &["@llvm.smul.with.overflow.i64", "mul i128"]);
    let wide = function_body(&ir, "define internal { i64, i64 } @__multi3(");
    shows(&wide, &["call { i64, i64 } @osp.WideMath.mulWide.i64("]);
    let native = compile_program(&parsed(src, Flavor::Default)).expect("native codegen");
    testkit::contents(&native, &[], &["@__multi3", "osp.WideMath"]);
    let tag_fn = function_body(
        &ir,
        "define internal preserve_mostcc void @osp.arith.fault.tag(i64 %tag)",
    );
    testkit::contents(&tag_fn, &["@__osprey_abort_ctx"], &["%__ctx"]);
    let bridged = function_body(&ir, "define internal { i64, i64 } @bridged(i64 %$p0)");
    shows(
        &bridged,
        &["store i64 0, i64 addrspace(1)* @__osprey_abort_target"],
    );
}

#[test]
fn fused_match_try_and_elvis_allocate_no_result() {
    let ir = module(
        "fn incMatch(a: int) -> int = match try (a + 1) {\n\
             Success { value } => value\n\
             Error { message: _ } => 0\n\
         }\n\
         fn incElvis(a: int) -> int = try (a + 1) ?: -1\n\
         fn main() = print(\"${incMatch(4)} ${incElvis(4)}\")\n",
    );
    for hdr in [
        "define internal i64 @incMatch(i64 %$p0)",
        "define internal i64 @incElvis(i64 %$p0)",
    ] {
        let body = function_body(&ir, hdr);
        runs_checked(&ir, &body, "addSigned.i64", "@llvm.sadd.with.overflow.i64(");
        testkit::contents(
            &body,
            &[],
            &[
                "@osp_alloc",
                "@osp_any_box",
                "__osprey_coro_",
                "__osprey_handler_",
            ],
        );
    }
}

#[test]
fn user_control_abort_and_wasm32_use_evidence_passing_with_no_coroutines() {
    let src = "effect Fail { control abort fail: fn(int) -> never }\n\
               effect Log { note: fn(int) -> Unit }\n\
               fn boom(x: int) -> int !Fail = if x == 0 { perform Fail.fail(7) } else { x }\n\
               fn run(x: int) -> int = {\n\
                   handle Fail {\n\
                       fail code => code\n\
                       finally => print(\"done\")\n\
                   }\n\
                   handle Log {\n\
                       note n => print(\"${n}\")\n\
                       finally => print(\"log\")\n\
                   }\n\
                   boom(x)\n\
               }\n\
               fn main() = print(\"${run(0)}\")\n";
    let native = module(src);
    let run = function_body(&native, "define internal i64 @run(i64 %$p0)");
    testkit::contents(
        &run,
        &["@boom(i8* %__ctx", "switch i64"],
        &["__osprey_coro_", "__osprey_finalizer_push"],
    );
    let wasm = compile_wasm_program(&parsed(src, Flavor::Default)).expect("wasm codegen");
    shows(
        &wasm,
        &["@__osprey_abort_ctx", "define internal i64 @boom(i64 %$p0)"],
    );
    assert!(
        !wasm.contains("__osprey_coro_"),
        "wasm must not emit coroutines:\n{wasm}"
    );
}

#[test]
fn local_try_shadowing_through_match_and_pipe_stays_sound() {
    let ir = module(
        "fn helper(x: int) -> int = x + 1\n\
         fn viaPipe(x: int) = try (x |> helper)\n\
         fn shadowed(x: int) = try (match x { helper => helper + 1 })\n\
         fn main() = print(\"${viaPipe(1)} ${shadowed(2)}\")\n",
    );
    let pipe = function_body(&ir, "define internal { i64, i8, i8* }* @viaPipe(");
    shows(&pipe, &["@helper("]);
    let shad = function_body(&ir, "define internal { i64, i8, i8* }* @shadowed(");
    runs_checked(&ir, &shad, "addSigned.i64", "@llvm.sadd.with.overflow.i64(");
    testkit::contents(&shad, &[], &["@osp.arith.fault"]);
}

#[test]
fn fused_cross_call_try_allocates_no_result() {
    let ir = module(
        "fn bump(x: int) -> int = x + 1\n\
         fn safeBump(x: int) -> int = try bump(x) ?: -1\n\
         fn main() = print(\"${safeBump(4)}\")\n",
    );
    let body = function_body(&ir, "define internal i64 @safeBump(i64 %$p0)");
    testkit::contents(
        &body,
        &["call i64 @bump(i64 %$p0, i8** swifterror %__local_arith_err)"],
        &["@osp_alloc", "@osp_any_box", "__osprey_coro_"],
    );
}

#[test]
fn fused_match_try_finally_allocates_no_result() {
    let ir = module(
        "fn noop(x: int) -> int = wrapAdd(x, 1)\n\
         fn localFused(a: int, b: int) -> int = match (try { a + b } finally { let _ = noop(a) }) {\n\
             Success { value } => value\n\
             Error { message: _ } => -1\n\
         }\n\
         fn bump(x: int) -> int = x + 1\n\
         fn crossFused(x: int) -> int = match (try { bump(x) } finally { let _ = noop(x) }) {\n\
             Success { value } => value\n\
             Error { message: _ } => -1\n\
         }\n\
         fn main() = print(\"${localFused(1, 2)} ${crossFused(3)}\")\n",
    );
    for header in [
        "define internal i64 @localFused(i64 %$p0, i64 %$p1)",
        "define internal i64 @crossFused(i64 %$p0)",
    ] {
        let body = function_body(&ir, header);
        testkit::contents(
            &body,
            &["@noop("],
            &["@osp_alloc", "@osp_any_box", "__osprey_coro_"],
        );
    }
}

#[test]
fn arith_trace_and_debug_record_raise_site_out_of_band_without_changing_release() {
    let src = "fn divFail(a: int, b: int) = try intDiv(a, b)\n\
               fn addFail(a: int, b: int) = try (a + b)\n\
               fn chk(a: int, b: int) = checkedAdd(a, b)\n\
               fn main() = print(\"${divFail(1, 0)} ${addFail(1, 2)} ${chk(1, 2)}\")\n";
    let prog = parsed(src, Flavor::Default);
    let release = compile_program(&prog).expect("release");
    assert!(!release.contains("@__osprey_last_arith_site"));
    assert!(!release.contains("@__osprey_arith_last_site"));

    let traced = compile_program_arith_trace(&prog, "trace.osp".to_owned()).expect("arith-trace");
    testkit::contents(
        &traced,
        &[
            "@__osprey_last_arith_site = linkonce_odr thread_local global i8* null",
            "define linkonce_odr i8* @__osprey_arith_last_site()",
            "store i8* ",
            "i8** @__osprey_last_arith_site",
            "trace.osp:",
            "divideByZero",
            "overflow",
        ],
        &["!DICompileUnit"],
    );

    let debug = compile_program_debug(&prog, tmp_source("debug.osp")).expect("debug");
    shows(
        &debug,
        &[
            "@__osprey_last_arith_site = linkonce_odr thread_local global i8* null",
            "define linkonce_odr i8* @__osprey_arith_last_site()",
            "debug.osp:",
        ],
    );

    let wasm = compile_wasm_program_arith_trace(&prog, "wasm.osp".to_owned()).expect("wasm trace");
    shows(
        &wasm,
        &[
            "@__osprey_last_arith_site = linkonce_odr global i8* null",
            "define linkonce_odr i8* @__osprey_arith_last_site()",
            "wasm.osp:",
        ],
    );
    assert!(!wasm.contains("thread_local global"));
}

#[test]
fn type_annotated_any_payloads_do_not_bypass_descriptor_checks_in_fused_or_flat_matches() {
    // OF-01: `match listGet/mapGet/try` and flat union/record matches over
    // erased `any` must check the runtime descriptor and unbox `n: int` / `s: string`.
    let src = "fn toAny(x: string) -> any = x\n\
               fn toAnyInt(x: int) -> any = x\n\
               fn checkList(xs: List<any>, idx: int) -> int = match listGet(xs, idx) {\n\
                   Success { value: n: int } => wrapAdd(n, 1)\n\
                   Success { value: s: string } => length(s)\n\
                   Success { value: _ } => -1\n\
                   Error { message: _ } => -2\n\
               }\n\
               fn checkMap(m: Map<string, any>, k: string) -> int = match mapGet(m, k) {\n\
                   Success { value: n: int } => wrapAdd(n, 1)\n\
                   Success { value: s: string } => length(s)\n\
                   Success { value: _ } => -1\n\
                   Error { message: _ } => -2\n\
               }\n\
               fn checkTry(flag: bool) -> int = match try {\n\
                   if flag { toAnyInt(41) } else { toAny(\"hello\") }\n\
               } {\n\
                   Success { value: n: int } => wrapAdd(n, 1)\n\
                   Success { value: s: string } => length(s)\n\
                   Success { value: _ } => -1\n\
                   Error { message: _ } => -2\n\
               }\n\
               fn checkOption(opt: Option<any>) -> int = match opt {\n\
                   Some { value: n: int } => wrapAdd(n, 1)\n\
                   Some { value: s: string } => length(s)\n\
                   Some { value: _ } => -1\n\
                   None => -2\n\
               }\n\
               fn main() = {\n\
                   let xs: List<any> = [toAny(\"hello\"), toAnyInt(41)]\n\
                   let m: Map<string, any> = mapSet(Map(), \"a\", toAny(\"hello\"))\n\
                   print(\"${checkList(xs, 0)} ${checkList(xs, 1)} ${checkMap(m, \"a\")} ${checkTry(false)} ${checkOption(Some { value: toAny(\"hello\") })}\")\n\
               }\n";
    let ir = module(src);
    for fn_sig in [
        "define internal i64 @checkList(",
        "define internal i64 @checkMap(",
        "define internal i64 @checkTry(",
        "define internal i64 @checkOption(",
    ] {
        let body = function_body(&ir, fn_sig);
        shows(&body, &["@osp.any.desc.int", "@osp.any.desc.string"]);
    }
}

#[test]
fn user_effect_named_arithmetic_uses_ctx_param_and_never_collides_with_arith() {
    // OF-11 (#548): `effect Arithmetic` shares the "Arith" prefix with the sealed
    // `Arith` effect and must still receive `OspAbortCtx` (`i8* %__ctx`) and count
    // as outer control across `try`, never `SwiftError` or local `Arith`.
    let src = "effect Arithmetic { control abort fail: fn(int) -> never }\n\
               fn trigger(code: int) -> int ![Arithmetic] = perform Arithmetic.fail(code)\n\
               fn wrapped(code: int) -> int ![Arithmetic] = match try trigger(code) {\n\
                   Success { value } => value\n\
                   Error { message: _ } => -1\n\
               }\n\
               fn main() = {\n\
                   handle Arithmetic {\n\
                       fail code => code\n\
                   }\n\
                   print(\"${wrapped(42)}\")\n\
               }\n";
    let ir = module(src);
    assert!(
        ir.contains("define internal i64 @trigger(i8* %__ctx, i64"),
        "user effect `Arithmetic` must use CtxParam ABI, not SwiftError:\n{ir}"
    );
    assert!(
        ir.contains("define internal i64 @wrapped(i8* %__ctx, i64"),
        "`try` wrapping `Arithmetic` must propagate outer control via CtxParam:\n{ir}"
    );
}

#[test]
fn let_bound_try_and_checked_add_fuse_while_escaping_result_allocates() {
    let ir = module(
        "fn letTry(a: int) -> int = {\n\
             let r = try (a + 1)\n\
             match r {\n\
                 Success { value } => value\n\
                 Error { message: _ } => 0\n\
             }\n\
         }\n\
         fn letChecked(a: int) -> int = {\n\
             let r = checkedAdd(a, 1)\n\
             let out = match r {\n\
                 Success { value } => value\n\
                 Error { message: _ } => -1\n\
             }\n\
             out\n\
         }\n\
         fn escaping(a: int) -> int = {\n\
             let r = try (a + 1)\n\
             let out = match r {\n\
                 Success { value } => value\n\
                 Error { message: _ } => 0\n\
             }\n\
             print(\"${r}\")\n\
             out\n\
         }\n\
         fn main() = print(\"${letTry(1)} ${letChecked(2)} ${escaping(3)}\")\n",
    );
    for hdr in [
        "define internal i64 @letTry(i64 %$p0)",
        "define internal i64 @letChecked(i64 %$p0)",
    ] {
        let body = function_body(&ir, hdr);
        assert!(
            !body.contains("@osp_alloc_tagged("),
            "{hdr} must fuse without allocating Result:\n{body}"
        );
    }
    let esc = function_body(&ir, "define internal i64 @escaping(i64 %$p0)");
    assert!(
        esc.contains("@osp_alloc_tagged("),
        "escaping let-bound try Result must still materialize:\n{esc}"
    );
}

#[test]
fn interprocedural_try_catches_swift_error_locally_and_swift_error_tail_calls_forward() {
    let ir = module(
        "fn inc(x: int) -> int = x + 1\n\
         fn relay(x: int) -> int = inc(x + 1)\n\
         fn loopStep(a: int) -> int = match try inc(a) {\n\
             Success { value } => value\n\
             Error { message: _ } => 0\n\
         }\n\
         fn main() = print(\"${loopStep(4)} ${try relay(5)}\")\n",
    );
    let step = function_body(&ir, "define internal i64 @loopStep(i64 %$p0)");
    testkit::contents(
        &step,
        &["alloca swifterror i8*", "call i64 @inc("],
        &["%__ctx", "@osp.arith.fault.tag", "@osp_alloc_tagged("],
    );
    let relay = function_body(
        &ir,
        "define internal i64 @relay(i64 %$p0, i8** swifterror %__arith_err)",
    );
    shows(
        &relay,
        &[
            "tail call i64 @inc(",
            "i8** swifterror %__arith_err",
            "ret i64",
        ],
    );
}
