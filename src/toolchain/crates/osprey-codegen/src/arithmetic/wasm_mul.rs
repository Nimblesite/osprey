//! Pure-`i64` overflow-checked and saturating 64-bit multiplication for LLVM
//! `wasm32` [WASM-TARGET-RUNTIME].
//!
//! Enabling WebAssembly multi-value returns (`-mmultivalue -target-abi
//! experimental-mv`) lets sealed-`Arith` functions return `{ T, i64 }` on the
//! Wasm value stack, while `wasi-libc` / `wasm_builtins_runtime.o` keep the
//! standard non-multivalue `sret` `__multi3` ABI. Passing the wrapped product
//! to a `noinline` cold slow-path helper prevents LLVM's InstCombine/DAGCombiner
//! from folding the overflow check back into `llvm.{s,u}mul.with.overflow.i64`
//! (`@__multi3`), while keeping the 32-bit fast path fully inlined at `-O2`.

use crate::builder::Codegen;

const SMUL_HELPER: &str = "osp.wasm.smul.ovf";
const UMUL_HELPER: &str = "osp.wasm.umul.ovf";

// Fast path: a, b in [-2^31, 2^31-1] => a*b in [-2^62+2^31, 2^62] subset i64.
// Slow path (noinline cold): b==0 -> ok; (MIN, -1) -> ovf; else sdiv(prod, b) != a
// is UB-free and exact because |a*b - prod| = k*2^64 >= 2^64 > |b| for k != 0.
const SMUL_IR: &str = "\
define internal i1 @osp.wasm.smul.slow(i64 %a, i64 %b, i64 %prod) noinline cold #0 {
entry:
  %bz = icmp eq i64 %b, 0
  br i1 %bz, label %ok, label %nonzero
nonzero:
  %amin = icmp eq i64 %a, -9223372036854775808
  %bm1 = icmp eq i64 %b, -1
  %min_m1 = and i1 %amin, %bm1
  br i1 %min_m1, label %ovf, label %divcheck
divcheck:
  %q = sdiv i64 %prod, %b
  %bad = icmp ne i64 %q, %a
  ret i1 %bad
ovf:
  ret i1 true
ok:
  ret i1 false
}
define internal { i64, i1 } @osp.wasm.smul.ovf(i64 %a, i64 %b) alwaysinline #0 {
entry:
  %prod = mul i64 %a, %b
  %ua = add i64 %a, 2147483648
  %ub = add i64 %b, 2147483648
  %fa = icmp ult i64 %ua, 4294967296
  %fb = icmp ult i64 %ub, 4294967296
  %fast = and i1 %fa, %fb
  br i1 %fast, label %ok, label %slow
slow:
  %bad = call i1 @osp.wasm.smul.slow(i64 %a, i64 %b, i64 %prod)
  %r1 = insertvalue { i64, i1 } undef, i64 %prod, 0
  %r2 = insertvalue { i64, i1 } %r1, i1 %bad, 1
  ret { i64, i1 } %r2
ok:
  %r0 = insertvalue { i64, i1 } { i64 undef, i1 false }, i64 %prod, 0
  ret { i64, i1 } %r0
}";

const UMUL_IR: &str = "\
define internal i1 @osp.wasm.umul.slow(i64 %a, i64 %b, i64 %prod) noinline cold #0 {
entry:
  %bz = icmp eq i64 %b, 0
  br i1 %bz, label %ok, label %divcheck
divcheck:
  %q = udiv i64 %prod, %b
  %bad = icmp ne i64 %q, %a
  ret i1 %bad
ok:
  ret i1 false
}
define internal { i64, i1 } @osp.wasm.umul.ovf(i64 %a, i64 %b) alwaysinline #0 {
entry:
  %prod = mul i64 %a, %b
  %fa = icmp ult i64 %a, 4294967296
  %fb = icmp ult i64 %b, 4294967296
  %fast = and i1 %fa, %fb
  br i1 %fast, label %ok, label %slow
slow:
  %bad = call i1 @osp.wasm.umul.slow(i64 %a, i64 %b, i64 %prod)
  %r1 = insertvalue { i64, i1 } undef, i64 %prod, 0
  %r2 = insertvalue { i64, i1 } %r1, i1 %bad, 1
  ret { i64, i1 } %r2
ok:
  %r0 = insertvalue { i64, i1 } { i64 undef, i1 false }, i64 %prod, 0
  ret { i64, i1 } %r0
}";

/// Emit a pure-`i64` overflow-checked multiply on LLVM `wasm32`, returning
/// `(wrapped_extract_expr, overflow_flag_reg)` in the exact shape
/// [`crate::expr::operators::emit_overflow_arith`] expects.
pub(crate) fn emit_mul_ovf(
    cg: &mut Codegen,
    signed: bool,
    lhs: &str,
    rhs: &str,
) -> (String, String) {
    let helper = if signed { SMUL_HELPER } else { UMUL_HELPER };
    if cg.abort_mod.take_wasm_mul(signed) {
        cg.add_global(if signed { SMUL_IR } else { UMUL_IR });
    }
    let pair = "{ i64, i1 }";
    let result = cg.emit_reg(format!("call {pair} @{helper}(i64 {lhs}, i64 {rhs})"));
    let bad = cg.emit_reg(format!("extractvalue {pair} {result}, 1"));
    (format!("extractvalue {pair} {result}, 0"), bad)
}

/// Emit a pure-`i64` saturating 64-bit multiply on LLVM `wasm32` without
/// `mul i128` / `@__multi3`.
pub(crate) fn emit_sat_mul(cg: &mut Codegen, signed: bool, lhs: &str, rhs: &str) -> String {
    let (wrapped, ovf) = emit_mul_ovf(cg, signed, lhs, rhs);
    let prod = cg.emit_reg(wrapped);
    if !signed {
        return cg.emit_reg(format!("select i1 {ovf}, i64 -1, i64 {prod}"));
    }
    let sign_xor = cg.emit_reg(format!("xor i64 {lhs}, {rhs}"));
    let neg = cg.emit_reg(format!("icmp slt i64 {sign_xor}, 0"));
    let limit = cg.emit_reg(format!(
        "select i1 {neg}, i64 -9223372036854775808, i64 9223372036854775807"
    ));
    cg.emit_reg(format!("select i1 {ovf}, i64 {limit}, i64 {prod}"))
}
