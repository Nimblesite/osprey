//! Emission of the C-runtime / libc calls that back Osprey's built-ins:
//! `toString` per type, `print`, and the numeric→string conversions. Float
//! formatting is delegated to `osp_float_to_string` (linked from
//! `libfiber_runtime`) so whole-valued floats keep their visible `.0`, exactly
//! as the golden outputs in `src/osprey/tests/regressions` expect.

use crate::builder::Codegen;
use crate::conv::as_i64;
use crate::error::Result;
use crate::llty::{LType, Value};
use osprey_types::numeric::Numeric;

/// Convert a supported value to its `i8*` string form (`toString` /
/// interpolation / `print`). Strings pass through; the rest go through libc
/// `sprintf` or the float runtime. A `Result` formats as `Success(value)` /
/// `Error(message)`. Implements [BUILTIN-TOSTRING].
pub(crate) fn to_string_value(cg: &mut Codegen, v: Value) -> Result<Value> {
    if v.result_inner.is_some() {
        return result_to_string(cg, &v);
    }
    match v.ty {
        LType::Str => Ok(v),
        // A fiber interpolates as its spawn number ([CONCURRENCY-SPAWN-AWAIT]).
        LType::Ptr if v.fiber_elem.is_some() => {
            let id = crate::fiber::fiber_id(cg, &v);
            int_to_string(cg, id)
        }
        LType::Ptr => crate::show::handle(cg, v),
        LType::I1 => Ok(bool_to_string(cg, &v)),
        // Every float width prints through the runtime function that finds the
        // shortest decimal reading back at THAT width [TYPE-NUMERIC-PRINT].
        LType::Num(n) if n.is_float() => Ok(float_to_string(cg, &v)),
        LType::Num(_) => int_to_string(cg, v),
        // An erased value renders through its shape descriptor — never the
        // raw word, which printed heap addresses as integers (finding D,
        // [TYPE-ANY]).
        LType::Any => Ok(crate::anybox::any_to_string(cg, &v)),
    }
}

/// Format a `Result` block as `Success(<value>)` or `Error(<message>)`, branching
/// on its discriminant — the spelling the golden outputs expect. The error
/// payload comes from the errmsg slot (slot 2), which `load_errmsg` already
/// falls back to the bare `"Error"` constant when unset. Implements [ERR-PAYLOAD].
fn result_to_string(cg: &mut Codegen, v: &Value) -> Result<Value> {
    result_string(cg, v, SuccessText::Wrapped)
}

/// [`result_to_string`] minus the `Success(…)` wrapping: a Success renders as
/// its bare payload, an Error as `Error(<message>)`. The assertion operands'
/// rendering — a Success compares as its payload, an Error is a visible
/// mismatch, never a blind payload load. [TESTING-EQUALITY]
pub(crate) fn result_payload_or_error_string(cg: &mut Codegen, v: &Value) -> Result<Value> {
    result_string(cg, v, SuccessText::Payload)
}

/// A Result as bare `Success` (payload never loaded, so any `T`) or
/// `Error(<message>)` [TESTING-BUILTIN-EXPECT-ERROR].
pub(crate) fn result_error_string(cg: &mut Codegen, v: &Value) -> Result<Value> {
    result_string(cg, v, SuccessText::Bare)
}

/// How the Success side of a Result renders.
#[derive(Clone, Copy)]
enum SuccessText {
    Payload,
    Wrapped,
    Bare,
}

fn result_string(cg: &mut Codegen, v: &Value, success: SuccessText) -> Result<Value> {
    let (_sl, el, end) = crate::result::open_result_branch(cg, v);
    let succ = match success {
        SuccessText::Bare => cg.string_constant("Success").operand,
        SuccessText::Payload | SuccessText::Wrapped => {
            let val = crate::result::load_value(cg, v);
            let vs = to_string_value(cg, val)?;
            match success {
                SuccessText::Wrapped => sprintf_wrap(cg, "Success(%s)", &vs.operand),
                _ => vs.operand,
            }
        }
    };
    let sb = cg.snapshot_to(&end);

    cg.start_block(&el);
    // A message-less Error (null errmsg slot) prints just `Error`; any real
    // reason prints `Error(<reason>)`.
    let msg = crate::result::load_error_text(cg, v, false);
    let isnull = cg.emit_reg(format!("icmp eq i8* {}, null", msg.operand));
    let (nl, fl, jl) = cg.diamond(&isnull);
    cg.start_block(&fl);
    let with = sprintf_wrap(cg, "Error(%s)", &msg.operand);
    let fb = cg.cur_block().to_string();
    cg.emit(format!("br label %{jl}"));
    cg.start_block(&nl);
    let bare = cg.string_constant("Error");
    cg.emit(format!("br label %{jl}"));
    cg.start_block(&jl);
    let err = cg.emit_reg(format!(
        "phi i8* [ {with}, %{fb} ], [ {}, %{nl} ]",
        bare.operand
    ));
    let eb = cg.snapshot_to(&end);

    cg.start_block(&end);
    let phi = cg.emit_reg(format!("phi i8* [ {succ}, %{sb} ], [ {err}, %{eb} ]"));
    Ok(Value::new(phi, LType::Str))
}

/// Wrap one string in a single-`%s` template — `Success(%s)`, `Error(%s)` —
/// into a buffer sized for the string that is actually there. [BUILTIN-TOSTRING]
fn sprintf_wrap(cg: &mut Codegen, fmt: &str, arg: &str) -> String {
    format_sized(cg, fmt, &[format!("i8* {arg}")]).operand
}

/// Concatenate already-stringified `i8*` segments with one exact allocation
/// and zero `vsnprintf` format parsing (#510). [STRING-INTERPOLATION]
pub(crate) fn concat_strings(cg: &mut Codegen, parts: &[String]) -> Value {
    match parts {
        [] => cg.string_constant(""),
        [single] => {
            let empty = cg.string_constant("").operand;
            concat_pair(cg, single, &empty)
        }
        [left, right] => concat_pair(cg, left, right),
        many => concat_many(cg, many),
    }
}

fn concat_pair(cg: &mut Codegen, left: &str, right: &str) -> Value {
    let buf = cg.call("i8*", "osp_string_concat", "i8*, i8*", &[left, right]);
    let v = Value::new(buf, LType::Str);
    crate::arc::own(cg, &v);
    v
}

fn concat_many(cg: &mut Codegen, parts: &[String]) -> Value {
    let count = parts.len();
    let arr_ty = format!("[{count} x i8*]");
    let slot = cg.hoist_slot(&arr_ty);
    for (i, part) in parts.iter().enumerate() {
        let cell = cg.emit_reg(format!(
            "getelementptr {arr_ty}, {arr_ty}* {slot}, i64 0, i64 {i}"
        ));
        cg.emit(format!("store i8* {part}, i8** {cell}"));
    }
    let base = cg.emit_reg(format!(
        "getelementptr {arr_ty}, {arr_ty}* {slot}, i64 0, i64 0"
    ));
    let n = count.to_string();
    let buf = cg.call(
        "i8*",
        "osp_string_concat_parts",
        "i64, i8**",
        &[&n, &base],
    );
    let v = Value::new(buf, LType::Str);
    crate::arc::own(cg, &v);
    v
}

/// Build `fmt` — a codegen-built template whose holes are all `%s` — into an
/// exactly-sized heap buffer, in two passes: measure with `osp_format_size`,
/// then fill with `osp_format_into`. `args` are complete LLVM operands
/// (`i8* %r7`). The returned buffer is owned by the current region.
///
/// Measuring goes through `osp_format_size` rather than `snprintf` directly
/// because this IR is target-neutral and `size_t` is not: it is 32-bit on
/// wasm32 and 64-bit natively, so a literal size type here mismatches
/// wasi-libc at wasm-ld time. See `string_runtime.h`. [STRING-INTERPOLATION]
pub(crate) fn format_sized(cg: &mut Codegen, fmt: &str, args: &[String]) -> Value {
    let fmt = cg.string_constant(fmt);
    format_sized_by(cg, &fmt.operand, args)
}

/// [`format_sized`] with the format string chosen at run time.
pub(crate) fn format_sized_by(cg: &mut Codegen, fmt: &str, args: &[String]) -> Value {
    cg.add_extern("declare i64 @osp_format_size(i8*, ...)");
    cg.add_extern("declare void @osp_format_into(i8*, i64, i8*, ...)");
    let extra = args.iter().fold(String::new(), |mut acc, a| {
        acc.push_str(", ");
        acc.push_str(a);
        acc
    });
    let len = cg.emit_reg(format!(
        "call i64 (i8*, ...) @osp_format_size(i8* {fmt}{extra})"
    ));
    let size = cg.emit_reg(format!("add i64 {len}, 1"));
    let buf = cg.heap_alloc(&size);
    cg.emit(format!(
        "call void (i8*, i64, i8*, ...) @osp_format_into(i8* {buf}, i64 {size}, i8* {fmt}{extra})"
    ));
    let v = Value::new(buf, LType::Str);
    crate::arc::own(cg, &v);
    v
}

/// `print(x)` → `puts(toString(x))`; yields Unit. [BUILTIN-PRINT]
pub(crate) fn gen_print(cg: &mut Codegen, v: Value) -> Result<Value> {
    let s = to_string_value(cg, v)?;
    cg.add_extern("declare i32 @puts(i8*)");
    drop(cg.emit_reg(format!("call i32 @puts(i8* {})", s.operand)));
    Ok(Value::unit())
}

/// The widest `%lld` an i64 can produce: `-9223372036854775808` is 20
/// characters, so 21 bytes hold every value with its terminator. Unlike the
/// `%s` templates above, this bound is a property of the type, not of a runtime
/// value, so a fixed block is sound here and saves the measuring pass.
const INT_STRING_BYTES: &str = "21";

fn int_to_string(cg: &mut Codegen, v: Value) -> Result<Value> {
    cg.add_extern("declare i32 @sprintf(i8*, i8*, ...)");
    let i = as_i64(cg, v)?;
    // `%lld` (not `%ld`): Osprey `int` is i64, and on ILP32 targets like wasm32
    // `long` is 32-bit while `long long` is 64-bit everywhere. `%lld` reads the
    // full i64 on every target; on LP64 (native) it is identical to `%ld`.
    let fmt = cg.string_constant("%lld");
    let buf = cg.heap_alloc(INT_STRING_BYTES);
    drop(cg.emit_reg(format!(
        "call i32 (i8*, i8*, ...) @sprintf(i8* {buf}, i8* {}, i64 {})",
        fmt.operand, i.operand
    )));
    let v = Value::new(buf, LType::Str);
    crate::arc::own(cg, &v);
    Ok(v)
}

/// Whole-valued floats keep their visible `.0`; NaN and the infinities keep
/// their spellings. Each width prints the shortest decimal that reads back
/// as the same value at that width [TYPE-NUMERIC-PRINT], so
/// `toFloat32(0.1)` prints `0.1`; a binary16 value travels as its `i16` bits,
/// and its runtime function takes them (`i16` is ABI-sensitive: `zeroext`).
fn float_to_string(cg: &mut Codegen, v: &Value) -> Value {
    let (decl, call) = match v.ty {
        LType::Num(Numeric::FLOAT32) => (
            "declare i8* @osp_float32_to_string(float)",
            format!("call i8* @osp_float32_to_string(float {})", v.operand),
        ),
        LType::Num(Numeric::FLOAT16) => (
            "declare i8* @osp_float16_to_string(i16 zeroext)",
            format!("call i8* @osp_float16_to_string(i16 zeroext {})", v.operand),
        ),
        _ => (
            "declare i8* @osp_float_to_string(double)",
            format!("call i8* @osp_float_to_string(double {})", v.operand),
        ),
    };
    cg.add_extern(decl);
    let out = Value::new(cg.emit_reg(call), LType::Str);
    crate::arc::own(cg, &out);
    out
}

fn bool_to_string(cg: &mut Codegen, v: &Value) -> Value {
    let t = cg.string_constant("true");
    let f = cg.string_constant("false");
    let reg = cg.emit_reg(format!(
        "select i1 {}, i8* {}, i8* {}",
        v.operand, t.operand, f.operand
    ));
    Value::new(reg, LType::Str)
}
