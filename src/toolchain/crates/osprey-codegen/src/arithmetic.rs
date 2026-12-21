//! Plain arithmetic values with cold fault exits. [ARITH-EFFECT]

use crate::builder::Codegen;
use crate::conv::{as_i64, as_num};
use crate::error::Result;
use crate::llty::{LType, Value};
use osprey_types::numeric::Numeric;

mod math;
mod unary;
pub(crate) mod wasm_mul;
pub(crate) use math::{
    binary_float_function, bit_not, bitwise, float_bits_view, float_to_int,
    is_binary_float_function, is_float_bits_builtin, is_word_builtin,
};
pub(crate) use unary::{float_function, is_float_function};

/// The numeric type a two-operand operation runs at: a sized operand's own
/// type first, else `float` when either operand is a float, else `int`. The
/// checker has proven one type for both, so the other operand is that type
/// too, or a literal still carrying its default spelling
/// ([TYPE-NUMERIC-LITERAL]) that narrows exactly.
pub(crate) fn operand_numeric(left: &Value, right: &Value) -> Numeric {
    let numeric = |v: &Value| {
        if let LType::Num(n) = v.ty {
            Some(n)
        } else {
            None
        }
    };
    let sides = [numeric(left), numeric(right)];
    sides
        .into_iter()
        .flatten()
        .find(|n| n.is_sized())
        .or_else(|| sides.into_iter().flatten().find(|n| n.is_float()))
        .unwrap_or(Numeric::INT)
}

/// Widen a float operand pair to the width their operation computes at:
/// binary16 computes in binary32, every other width is itself
/// ([TYPE-NUMERIC-ARITH-WIDTH]).
pub(crate) fn float_operands(
    cg: &mut Codegen,
    n: Numeric,
    left: Value,
    right: Value,
) -> Result<(Numeric, Value, Value)> {
    let compute = n.float_compute();
    Ok((
        compute,
        as_num(cg, left, compute)?,
        as_num(cg, right, compute)?,
    ))
}

/// [TYPE-NUMERIC-ARITH-WIDTH] One two-operand float arithmetic instruction at
/// `n` — `fadd`/`fsub`/`fmul`/`fdiv`/`frem`. `float16` computes in binary32
/// and rounds the result back once, which for these is the correctly rounded
/// binary16 answer; every other width is its native `inst {n.llvm()}`. A
/// literal operand arrives as its `double` default spelling and narrows
/// exactly through the same `as_num`.
pub(crate) fn float_op(
    cg: &mut Codegen,
    inst: &str,
    n: Numeric,
    left: Value,
    right: Value,
) -> Result<Value> {
    let (compute, l, r) = float_operands(cg, n, left, right)?;
    let reg = cg.emit_reg(format!(
        "{inst} {} {}, {}",
        compute.llvm(),
        l.operand,
        r.operand
    ));
    as_num(cg, Value::new(reg, LType::Num(compute)), n)
}

pub(crate) fn binary(cg: &mut Codegen, stem: &str, left: Value, right: Value) -> Result<Value> {
    let numeric = operand_numeric(&left, &right);
    let (wrapped, bad) = crate::expr::emit_overflow_arith(cg, stem, numeric, left, right)?;
    guard(cg, &bad, "overflow")?;
    Ok(Value::new(cg.emit_reg(wrapped), LType::Num(numeric)))
}

fn guard(cg: &mut Codegen, bad: &str, operation: &str) -> Result<()> {
    if bad == "false" {
        return Ok(());
    }
    if crate::effects::try_branch_local_fault(cg, bad, operation)? {
        return Ok(());
    }
    let healthy = cg.open_cold_guard(bad);
    crate::effects::record_arith_trace_site(cg, operation);
    crate::effects::gen_arithmetic_request(cg, operation)?;
    cg.start_block(&healthy);
    Ok(())
}

/// Implements [FLOAT-IEEE-RESULTS]: ordered zero guard, then strict IEEE IR.
/// The guard and the operation run at the operands' compute type — `float32`
/// natively, `float16` in binary32 — and an integer `/` computes in `double`,
/// as it always has.
fn is_nonzero_int_literal(operand: &str) -> bool {
    operand.parse::<i128>().is_ok_and(|value| value != 0)
}

fn is_not_neg_one_int_literal(operand: &str) -> bool {
    operand.parse::<i128>().is_ok_and(|value| value != -1)
}

fn parse_float_literal(operand: &str) -> Option<f64> {
    if let Some(hex) = operand.strip_prefix("0x") {
        u64::from_str_radix(hex, 16).ok().map(f64::from_bits)
    } else {
        operand.parse::<f64>().ok()
    }
}

fn is_nonzero_float_literal(target: Numeric, operand: &str) -> bool {
    parse_float_literal(operand).is_some_and(|value| target.is_nonzero_float_literal(value))
}

fn float_compute_operand(cg: &mut Codegen, value: Value, target: Numeric) -> Result<Value> {
    let compute = target.float_compute();
    if target == Numeric::FLOAT16 && value.ty != LType::Num(Numeric::FLOAT16) {
        let narrowed = as_num(cg, value, Numeric::FLOAT16)?;
        return as_num(cg, narrowed, compute);
    }
    as_num(cg, value, compute)
}

pub(crate) fn division(cg: &mut Codegen, op: &str, left: Value, right: Value) -> Result<Value> {
    let sized = operand_numeric(&left, &right);
    let n = if sized.is_float() {
        sized
    } else {
        Numeric::FLOAT
    };
    let known_nonzero = is_nonzero_float_literal(n, &right.operand);
    // Round literal operands to `n` before widening to the compute type so a
    // binary16 subnormal that underflows to zero actually trips the zero guard.
    let compute = n.float_compute();
    let r = float_compute_operand(cg, right, n)?;
    let l = float_compute_operand(cg, left, n)?;
    let (inst, fault) = if op == "/" {
        ("fdiv", "divideByZero")
    } else {
        ("frem", "remainderByZero")
    };
    if !known_nonzero {
        let bad = cg.emit_reg(format!("fcmp oeq {} {}, 0.0", compute.llvm(), r.operand));
        guard(cg, &bad, fault)?;
    }
    float_op(cg, inst, n, l, r)
}

/// The zero test and, for a signed type, the minimum-over-minus-one test: the
/// two inputs `sdiv` and `srem` fault on. An unsigned division has only the first.
fn division_guards(
    cg: &mut Codegen,
    n: Numeric,
    left: &Value,
    right: &Value,
) -> (Option<String>, Option<String>) {
    let ty = n.llvm();
    let zero = (!is_nonzero_int_literal(&right.operand))
        .then(|| cg.emit_reg(format!("icmp eq {ty} {}, 0", right.operand)));
    let overflow = (n.is_signed() && !is_not_neg_one_int_literal(&right.operand)).then(|| {
        let minimum = n.range().map_or(0, |(low, _)| low);
        let least = cg.emit_reg(format!("icmp eq {ty} {}, {minimum}", left.operand));
        let negative_one = cg.emit_reg(format!("icmp eq {ty} {}, -1", right.operand));
        cg.emit_reg(format!("and i1 {least}, {negative_one}"))
    });
    (zero, overflow)
}

pub(crate) fn remainder(cg: &mut Codegen, left: Value, right: Value) -> Result<Value> {
    if operand_numeric(&left, &right).is_float() {
        return division(cg, "%", left, right);
    }
    let n = operand_numeric(&left, &right);
    let left = as_num(cg, left, n)?;
    let right = as_num(cg, right, n)?;
    let (zero, overflow) = division_guards(cg, n, &left, &right);
    let ty = n.llvm();
    let divisor = match overflow {
        Some(overflow) => cg.emit_reg(format!(
            "select i1 {overflow}, {ty} 1, {ty} {}",
            right.operand
        )),
        None => right.operand.clone(),
    };
    let instruction = if n.is_signed() { "srem" } else { "urem" };
    if let Some(zero) = zero {
        guard(cg, &zero, "remainderByZero")?;
    }
    Ok(Value::new(
        cg.emit_reg(format!("{instruction} {ty} {}, {divisor}", left.operand)),
        LType::Num(n),
    ))
}

pub(crate) fn int_division(cg: &mut Codegen, left: Value, right: Value) -> Result<Value> {
    let n = operand_numeric(&left, &right);
    let left = as_num(cg, left, n)?;
    let right = as_num(cg, right, n)?;
    let (zero, bad) = division_guards(cg, n, &left, &right);
    let instruction = if n.is_signed() { "sdiv" } else { "udiv" };
    let ty = n.llvm();
    if let Some(zero) = zero {
        guard(cg, &zero, "divideByZero")?;
    }
    if let Some(bad) = bad {
        guard(cg, &bad, "overflow")?;
    }
    let quotient = cg.emit_reg(format!(
        "{instruction} {ty} {}, {}",
        left.operand, right.operand
    ));
    Ok(Value::new(quotient, LType::Num(n)))
}

/// The integer type of a one-operand operation.
fn single_numeric(value: &Value) -> Numeric {
    operand_numeric(value, value)
}

/// The wrapped bits and overflow flag for `0 - value` at `n`'s width.
fn negate_checked(cg: &mut Codegen, n: Numeric, value: Value) -> Result<(String, String)> {
    crate::expr::emit_overflow_arith(cg, "sub", n, Value::new("0", LType::Num(n)), value)
}

pub(crate) fn negation(cg: &mut Codegen, value: Value) -> Result<Value> {
    let n = single_numeric(&value);
    if n.is_float() {
        let x = as_num(cg, value, n)?;
        // A binary16 value is its `i16` bits, so the sign bit flips directly;
        // no NaN canonicalisation at any width [TYPE-NUMERIC-ARITH-WIDTH].
        let reg = if n == Numeric::FLOAT16 {
            cg.emit_reg(format!("xor i16 {}, -32768", x.operand))
        } else {
            cg.emit_reg(format!("fneg {} {}", n.llvm(), x.operand))
        };
        return Ok(Value::new(reg, LType::Num(n)));
    }
    let (wrapped, bad) = negate_checked(cg, n, value)?;
    guard(cg, &bad, "overflow")?;
    Ok(Value::new(cg.emit_reg(wrapped), LType::Num(n)))
}

pub(crate) fn absolute(cg: &mut Codegen, value: Value) -> Result<Value> {
    if single_numeric(&value).is_float() {
        return Ok(float_absolute(cg, &value));
    }
    integer_absolute(cg, value)
}

/// [BUILTIN-ABS] clears the sign of zero and infinity, preserving NaN. A
/// binary16 value is its `i16` bits, so the mask clears the sign bit directly.
fn float_absolute(cg: &mut Codegen, value: &Value) -> Value {
    let n = single_numeric(value);
    if n == Numeric::FLOAT16 {
        let cleared = cg.emit_reg(format!("and i16 {}, 32767", value.operand));
        return Value::new(cleared, LType::Num(n));
    }
    let (ty, bits) = (n.llvm(), n.bits);
    cg.add_extern(format!("declare {ty} @llvm.fabs.f{bits}({ty})"));
    let operand = cg.emit_reg(format!(
        "call {ty} @llvm.fabs.f{bits}({ty} {})",
        value.operand
    ));
    Value::new(operand, LType::Num(n))
}

/// Every unsigned value is its own absolute value; a signed type's minimum is
/// the one input that overflows ([TYPE-NUMERIC-ARITH-WIDTH]).
fn integer_absolute(cg: &mut Codegen, value: Value) -> Result<Value> {
    let n = single_numeric(&value);
    if !n.is_signed() {
        return Ok(value);
    }
    let value = as_num(cg, value, n)?;
    let ty = n.llvm();
    let (negated, bad) = negate_checked(cg, n, value.clone())?;
    guard(cg, &bad, "overflow")?;
    let negated = cg.emit_reg(negated);
    let negative = cg.emit_reg(format!("icmp slt {ty} {}, 0", value.operand));
    let wrapped = cg.emit_reg(format!(
        "select i1 {negative}, {ty} {negated}, {ty} {}",
        value.operand
    ));
    Ok(Value::new(wrapped, LType::Num(n)))
}

/// Total modular or saturating arithmetic at the operands' width.
/// [ARITH-EFFECT-TOTAL-HELPERS]
pub(crate) fn total(cg: &mut Codegen, name: &str, left: Value, right: Value) -> Result<Value> {
    let op = if name.ends_with("Sub") {
        "sub"
    } else if name.ends_with("Mul") {
        "mul"
    } else {
        "add"
    };
    let n = operand_numeric(&left, &right);
    let left = as_num(cg, left, n)?;
    let right = as_num(cg, right, n)?;
    let ty = n.llvm();
    if name.starts_with("wrap") {
        return Ok(Value::new(
            cg.emit_reg(format!("{op} {ty} {}, {}", left.operand, right.operand)),
            LType::Num(n),
        ));
    }
    // Both wasm targets: the direct emitter has no `i128` either [WASM-TARGET-DIRECT].
    let wasm = matches!(cg.c_abi, crate::c_struct::CAbi::Wasm32);
    if wasm && ty == "i64" {
        let saturated = wasm_mul::emit_sat_i64(cg, op, n, left, right)?;
        return Ok(Value::new(saturated, LType::Num(n)));
    }
    // wasm has no `i128`: a narrower operand's sum, difference or product fits `i64` exactly.
    let wide = if wasm { "i64" } else { "i128" };
    let extend = if n.is_signed() { "sext" } else { "zext" };
    let lhs = cg.emit_reg(format!("{extend} {ty} {} to {wide}", left.operand));
    let rhs = cg.emit_reg(format!("{extend} {ty} {} to {wide}", right.operand));
    let exact = cg.emit_reg(format!("{op} {wide} {lhs}, {rhs}"));
    let (minimum, maximum) = n.range().unwrap_or((0, 0));
    // An unsigned 32-bit product can pass `i64::MAX`, so in `i64` it is compared as unsigned.
    let above = if wasm && !n.is_signed() && op != "sub" {
        "ugt"
    } else {
        "sgt"
    };
    let low = cg.emit_reg(format!("icmp slt {wide} {exact}, {minimum}"));
    let high = cg.emit_reg(format!("icmp {above} {wide} {exact}, {maximum}"));
    let floor = cg.emit_reg(format!("select i1 {low}, {wide} {minimum}, {wide} {exact}"));
    let clamped = cg.emit_reg(format!(
        "select i1 {high}, {wide} {maximum}, {wide} {floor}"
    ));
    Ok(Value::new(
        cg.emit_reg(format!("trunc {wide} {clamped} to {ty}")),
        LType::Num(n),
    ))
}

/// The integer type a conversion builtin is named for ([BUILTIN-CONVERT-INT]).
pub(crate) fn integer_conversion_target(name: &str) -> Option<Numeric> {
    Numeric::conversion_target(name).filter(|n| n.is_integer())
}

/// Convert an integer to `to`. Every source fits an `int` word exactly, so the
/// range test runs there; a value outside the target aborts with `Overflow`.
/// Implements [BUILTIN-CONVERT-INT].
pub(crate) fn integer_conversion(cg: &mut Codegen, to: Numeric, value: Value) -> Result<Value> {
    let from = single_numeric(&value);
    if from == to {
        return as_num(cg, value, to);
    }
    let word = as_i64(cg, value)?;
    let (minimum, maximum) = to.range().unwrap_or((0, 0));
    let low = cg.emit_reg(format!("icmp slt i64 {}, {minimum}", word.operand));
    let high = cg.emit_reg(format!("icmp sgt i64 {}, {maximum}", word.operand));
    let bad = cg.emit_reg(format!("or i1 {low}, {high}"));
    guard(cg, &bad, "overflow")?;
    Ok(crate::conv::reinterpret_int(cg, &word, to))
}

/// [BUILTIN-MIN-MAX] `min` or `max` of two values of one numeric type: an
/// integer compares in its own signed or unsigned order, a float follows IEEE
/// 754 `minimum`/`maximum` (NaN wins, -0.0 sits below 0.0). Total.
pub(crate) fn extremum(cg: &mut Codegen, name: &str, left: Value, right: Value) -> Result<Value> {
    let n = operand_numeric(&left, &right);
    let (left, right) = (as_num(cg, left, n)?, as_num(cg, right, n)?);
    let operand = if n == Numeric::FLOAT16 {
        half_extremum(cg, name, &left.operand, &right.operand)
    } else {
        let (ty, intrinsic) = (n.llvm(), extremum_intrinsic(name, n));
        cg.add_extern(format!("declare {ty} @{intrinsic}({ty}, {ty})"));
        cg.emit_reg(format!(
            "call {ty} @{intrinsic}({ty} {}, {ty} {})",
            left.operand, right.operand
        ))
    };
    Ok(Value::new(operand, LType::Num(n)))
}

/// The LLVM intrinsic for `name` at `n`: `llvm.smin.i32`, `llvm.umax.i8`,
/// `llvm.minimum.f64`.
fn extremum_intrinsic(name: &str, n: Numeric) -> String {
    let short = if name == "min" { "min" } else { "max" };
    match (n.is_float(), n.is_signed()) {
        (true, _) => format!("llvm.{short}imum.f{}", n.bits),
        (false, true) => format!("llvm.s{short}.i{}", n.bits),
        (false, false) => format!("llvm.u{short}.i{}", n.bits),
    }
}

/// A binary16 value is its `i16` bits: widen both exactly to binary32, take
/// the extremum there and narrow the chosen operand back unchanged.
fn half_extremum(cg: &mut Codegen, name: &str, left: &str, right: &str) -> String {
    let widen = |cg: &mut Codegen, bits: &str| {
        let half = cg.emit_reg(format!("bitcast i16 {bits} to half"));
        cg.emit_reg(format!("fpext half {half} to float"))
    };
    let (left, right) = (widen(cg, left), widen(cg, right));
    let intrinsic = extremum_intrinsic(name, Numeric::FLOAT32);
    cg.add_extern(format!("declare float @{intrinsic}(float, float)"));
    let wide = cg.emit_reg(format!(
        "call float @{intrinsic}(float {left}, float {right})"
    ));
    let half = cg.emit_reg(format!("fptrunc float {wide} to half"));
    cg.emit_reg(format!("bitcast half {half} to i16"))
}
