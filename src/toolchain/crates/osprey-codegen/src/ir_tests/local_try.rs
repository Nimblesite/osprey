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
    assert!(bad16.contains("fcmp oeq"), "bad16 must guard zero:\n{bad16}");
    assert!(!ok16.contains("fcmp oeq"), "ok16 must elide zero guard:\n{ok16}");
    assert!(bad32.contains("fcmp oeq"), "bad32 must guard zero:\n{bad32}");
    assert!(!ok32.contains("fcmp oeq"), "ok32 must elide zero guard:\n{ok32}");
}
