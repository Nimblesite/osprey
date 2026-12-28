//! String builtins (`length`/`contains`/`substring`/`parseInt`/`join`/…) — thin
//! wrappers over the C string runtime declared in `runtime/string_runtime.h`
//! and linked from `libfiber_runtime`, whose symbols fix each builtin's
//! signature. Total operations return their bare value; fallible ones return
//! the uniform `{ value, i8 }*` Result block. Implements
//! [BUILTIN-STRING-INSPECTION], [BUILTIN-STRING-SEARCH], [BUILTIN-STRING-CURSOR],
//! [BUILTIN-STRING-SUBSTRINGS], [BUILTIN-STRING-LIST], [BUILTIN-STRING-TRANSFORM],
//! [BUILTIN-STRING-PARSING], [BUILTIN-STRING-JOIN],
//! [BUILTIN-STRING-TOUPPERCASE], [BUILTIN-STRING-TRIMSTART], and
//! [BUILTIN-STRING-TRIMEND]. Dispatch entries implement
//! [BUILTIN-STRING-CONTAINS], [BUILTIN-STRING-STARTSWITH],
//! [BUILTIN-STRING-ENDSWITH], [BUILTIN-STRING-INDEXOF],
//! [BUILTIN-STRING-BYTELENGTH], [BUILTIN-STRING-BYTEAT],
//! [BUILTIN-STRING-CODEPOINTAT], [BUILTIN-STRING-CODEPOINTWIDTH],
//! [BUILTIN-STRING-FROMCODEPOINT], [BUILTIN-STRING-SUBSTRING],
//! [BUILTIN-STRING-TAKE], [BUILTIN-STRING-DROP],
//! [BUILTIN-STRING-TOLOWERCASE], [BUILTIN-STRING-TRIM],
//! [BUILTIN-STRING-REPLACE], [BUILTIN-STRING-REPEAT],
//! [BUILTIN-STRING-REVERSE], [BUILTIN-STRING-PADSTART],
//! [BUILTIN-STRING-PADEND], [BUILTIN-STRING-PARSEINT], and
//! [BUILTIN-STRING-PARSEFLOAT].

use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::expr::gen_expr;
use crate::llty::{LType, Value};
use crate::pattern::{REPLACE_EMPTY, SUBSTRING_RANGE};
use crate::result::{make_result, make_result_if_err, result_from_nullable};
use osprey_ast::{Expr, NamedArgument};

/// Dispatch a string builtin by name, or `None` if `name` is not one.
pub(crate) fn r#gen(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    named: &[NamedArgument],
) -> Result<Option<Value>> {
    let v = match name {
        "contains" => contains(cg, args, named)?,
        "startsWith" => starts_with(cg, args, named)?,
        "endsWith" => bool_from_i64(
            cg,
            "osp_string_ends_with",
            &[(0, LType::Str), (1, LType::Str)],
            args,
            named,
        )?,
        "toUpperCase" => unary_str(cg, "osp_string_to_upper", args, named)?,
        "toLowerCase" => unary_str(cg, "osp_string_to_lower", args, named)?,
        "trim" => unary_str(cg, "osp_string_trim", args, named)?,
        "trimStart" => unary_str(cg, "osp_string_trim_start", args, named)?,
        "trimEnd" => unary_str(cg, "osp_string_trim_end", args, named)?,
        "reverse" => unary_str(cg, "osp_string_reverse", args, named)?,
        "take" => str_int_str(cg, "osp_string_take", args, named)?,
        "drop" => str_int_str(cg, "osp_string_drop", args, named)?,
        "indexOf" => index_of(cg, args, named)?,
        "substring" => substring(cg, args, named)?,
        "replace" => nullable_str(
            cg,
            "osp_string_replace",
            &[LType::Str, LType::Str, LType::Str],
            REPLACE_EMPTY,
            args,
            named,
        )?,
        "repeat" => nullable_str(
            cg,
            "osp_string_repeat",
            &[LType::Str, LType::I64],
            "repeat: count must not be negative",
            args,
            named,
        )?,
        "padStart" => nullable_str(
            cg,
            "osp_string_pad_start",
            &[LType::Str, LType::I64, LType::Str],
            "padStart: fill must not be empty",
            args,
            named,
        )?,
        "padEnd" => nullable_str(
            cg,
            "osp_string_pad_end",
            &[LType::Str, LType::I64, LType::Str],
            "padEnd: fill must not be empty",
            args,
            named,
        )?,
        "parseInt" => parse_strict(
            cg,
            "osp_parse_int_strict",
            LType::I64,
            "parseInt: invalid integer",
            args,
            named,
        )?,
        "parseFloat" => parse_strict(
            cg,
            "osp_parse_float_strict",
            LType::F64,
            "parseFloat: invalid number",
            args,
            named,
        )?,
        "join" => join(cg, args, named)?,
        "lines" => string_list(cg, "osp_string_lines", args)?,
        "words" => string_list(cg, "osp_string_words", args)?,
        "split" => split(cg, args)?,
        // O(1) byte / codepoint cursor (BUILTIN-STRING-CURSOR).
        "byteLength" => unary_i64(cg, "osp_string_byte_length", args, named)?,
        "byteAt" => cursor_int(cg, "osp_string_byte_at", &[LType::Str, LType::I64], args)?,
        "codePointAt" => cursor_int(
            cg,
            "osp_string_codepoint_at",
            &[LType::Str, LType::I64],
            args,
        )?,
        "codePointWidth" => cursor_int(cg, "osp_string_codepoint_width", &[LType::I64], args)?,
        "fromCodePoint" => from_codepoint(cg, args)?,
        _ => return Ok(None),
    };
    Ok(Some(v))
}

/// `length`/`isEmpty` on a **string** receiver the receiver-directed dispatcher
/// ([`crate::collections::gen_receiver_directed`]) has already lowered. The
/// receiver arrives as a value rather than an expression because these names are
/// shared with `List<T>`/`Map<K, V>`: lowering the argument again per candidate
/// would duplicate its side effects. Implements [BUILTIN-STRING-LENGTH],
/// [BUILTIN-STRING-ISEMPTY].
pub(crate) fn gen_size(cg: &mut Codegen, name: &str, recv: Value) -> Result<Value> {
    let s = crate::cast::coerce_to(cg, recv, LType::Str)?;
    if name == "length" {
        // `osp_strlen` (not libc `strlen`) returns `i64` on every target; libc
        // `strlen` returns `size_t`, 32-bit on wasm32, breaking the IR's width.
        return Ok(Value::new(
            cg.call("i64", "osp_strlen", "i8*", &[&s.operand]),
            LType::I64,
        ));
    }
    let raw = cg.call("i64", "osp_string_is_empty", "i8*", &[&s.operand]);
    let r = cg.emit_reg(format!("icmp ne i64 {raw}, 0"));
    Ok(Value::new(r, LType::I1))
}

/// The `i`-th positional argument, evaluated and coerced to `want`.
fn arg(cg: &mut Codegen, args: &[Expr], i: usize, want: LType) -> Result<Value> {
    let e = args
        .get(i)
        .ok_or_else(|| CodegenError::invalid("string builtin: missing argument"))?;
    let v = gen_expr(cg, e)?;
    crate::cast::coerce_to(cg, v, want)
}

/// Evaluate the listed `(index, LType)` arguments, returning their operands and
/// the matching LLVM parameter-type list — the shared front half of the runtime
/// calls whose arity varies (`startsWith`, `replace`, `padStart`, …).
fn typed_args(
    cg: &mut Codegen,
    sig: &[(usize, LType)],
    args: &[Expr],
) -> Result<(Vec<String>, String)> {
    let mut ops = Vec::with_capacity(sig.len());
    let mut params = Vec::with_capacity(sig.len());
    for (i, ty) in sig {
        ops.push(arg(cg, args, *i, *ty)?.operand);
        params.push(ty.to_string());
    }
    Ok((ops, params.join(", ")))
}

/// `f(s: string) -> int`.
fn unary_i64(
    cg: &mut Codegen,
    cname: &str,
    args: &[Expr],
    _named: &[NamedArgument],
) -> Result<Value> {
    let s = arg(cg, args, 0, LType::Str)?;
    Ok(Value::new(
        cg.call("i64", cname, "i8*", &[&s.operand]),
        LType::I64,
    ))
}

/// `f(s: string) -> string`.
fn unary_str(
    cg: &mut Codegen,
    cname: &str,
    args: &[Expr],
    _named: &[NamedArgument],
) -> Result<Value> {
    let s = arg(cg, args, 0, LType::Str)?;
    let v = Value::new(cg.call("i8*", cname, "i8*", &[&s.operand]), LType::Str);
    // The C string runtime mints fresh malloc'd outputs (+1) — never aliases
    // its inputs — so the caller owns every return [GC-ARC-PERCEUS].
    crate::arc::own(cg, &v);
    Ok(v)
}

/// `f(s: string, n: int) -> string`.
fn str_int_str(
    cg: &mut Codegen,
    cname: &str,
    args: &[Expr],
    _named: &[NamedArgument],
) -> Result<Value> {
    let s = arg(cg, args, 0, LType::Str)?;
    let n = arg(cg, args, 1, LType::I64)?;
    let r = cg.call("i8*", cname, "i8*, i64", &[&s.operand, &n.operand]);
    let v = Value::new(r, LType::Str);
    crate::arc::own(cg, &v);
    Ok(v)
}

/// Call `cname` with the already-lowered operand registers `ops` under the
/// parameter spelling `params`, returning the result register.
fn call_ops(cg: &mut Codegen, ret: &str, cname: &str, params: &str, ops: &[String]) -> String {
    let op_refs: Vec<&str> = ops.iter().map(String::as_str).collect();
    cg.call(ret, cname, params, &op_refs)
}

/// A runtime `char*` that is NULL on failure, owned here (+1) and wrapped into
/// `Result<string, _>` with `errmsg` as the Error reason.
fn owned_nullable_str(cg: &mut Codegen, ptr: &str, errmsg: &str) -> Result<Value> {
    // The raw +1 return is owned here; the Result block dups its own copy.
    crate::arc::own(cg, &Value::new(ptr, LType::Str));
    result_from_nullable(cg, ptr, Some(errmsg), None)
}

/// A runtime predicate returning `i64` truthiness, narrowed to `i1`. `sig` lists
/// each argument index and the LLVM type it travels as.
fn bool_from_i64(
    cg: &mut Codegen,
    cname: &str,
    sig: &[(usize, LType)],
    args: &[Expr],
    _named: &[NamedArgument],
) -> Result<Value> {
    let (ops, params) = typed_args(cg, sig, args)?;
    let raw = call_ops(cg, "i64", cname, &params, &ops);
    let r = cg.emit_reg(format!("icmp ne i64 {raw}, 0"));
    Ok(Value::new(r, LType::I1))
}

/// Call a runtime entry taking two strings, evaluated once from left to right.
fn call_two_strings(cg: &mut Codegen, args: &[Expr], result: &str, name: &str) -> Result<String> {
    let first = arg(cg, args, 0, LType::Str)?;
    let second = arg(cg, args, 1, LType::Str)?;
    Ok(cg.call(result, name, "i8*, i8*", &[&first.operand, &second.operand]))
}

/// Single non-NUL byte literal, if `expr` is one (peeling empty blocks).
fn single_non_nul_byte(expr: &Expr) -> Option<u8> {
    let Expr::Str(lit) = crate::tco::unwrap_block(expr) else {
        return None;
    };
    let [byte] = lit.as_bytes() else {
        return None;
    };
    (*byte != 0).then_some(*byte)
}

/// `startsWith(s, prefix) -> bool`: inline 1-byte non-NUL literals (`s != null && s[0] == c`)
/// and empty literals (`s != null`) to avoid C calls and `osp_strlen` on hot scans.
fn starts_with(cg: &mut Codegen, args: &[Expr], named: &[NamedArgument]) -> Result<Value> {
    if let Some(prefix_expr) = args.get(1) {
        if let Expr::Str(lit) = crate::tco::unwrap_block(prefix_expr)
            && lit.is_empty()
        {
            let s = arg(cg, args, 0, LType::Str)?;
            let r = cg.emit_reg(format!("icmp ne i8* {}, null", s.operand));
            return Ok(Value::new(r, LType::I1));
        }
        if let Some(byte) = single_non_nul_byte(prefix_expr) {
            return starts_with_byte(cg, args, byte);
        }
    }
    bool_from_i64(
        cg,
        "osp_string_starts_with",
        &[(0, LType::Str), (1, LType::Str)],
        args,
        named,
    )
}

fn starts_with_byte(cg: &mut Codegen, args: &[Expr], byte: u8) -> Result<Value> {
    let s = arg(cg, args, 0, LType::Str)?;
    let is_null = cg.emit_reg(format!("icmp eq i8* {}, null", s.operand));
    let (null_bb, load_bb, done_bb) = cg.diamond(&is_null);
    cg.start_block(&null_bb);
    cg.emit(format!("br label %{done_bb}"));
    cg.start_block(&load_bb);
    let ch = cg.emit_reg(format!("load i8, i8* {}", s.operand));
    let eq = cg.emit_reg(format!("icmp eq i8 {ch}, {byte}"));
    cg.emit(format!("br label %{done_bb}"));
    cg.start_block(&done_bb);
    let r = cg.emit_reg(format!(
        "phi i1 [ false, %{null_bb} ], [ {eq}, %{load_bb} ]"
    ));
    Ok(Value::new(r, LType::I1))
}

/// Search `args[0]` for `args[1]`, specializing 1-byte non-NUL literals to
/// `osp_string_index_of_byte` (one `strchr`/`memchr`, skipping `osp_strlen`).
fn find_index(cg: &mut Codegen, args: &[Expr]) -> Result<String> {
    if let Some(byte) = args.get(1).and_then(single_non_nul_byte) {
        let s = arg(cg, args, 0, LType::Str)?;
        return Ok(cg.call(
            "i64",
            "osp_string_index_of_byte",
            "i8*, i32",
            &[&s.operand, &byte.to_string()],
        ));
    }
    call_two_strings(cg, args, "i64", "osp_string_index_of")
}

/// `contains(s, needle) -> bool` uses the same complete byte spans as `indexOf`.
fn contains(cg: &mut Codegen, args: &[Expr], _named: &[NamedArgument]) -> Result<Value> {
    let index = find_index(cg, args)?;
    let r = cg.emit_reg(format!("icmp sge i64 {index}, 0"));
    Ok(Value::new(r, LType::I1))
}

/// `indexOf(s, needle) -> Result<int, _>` (`-1` ⇒ Error).
fn index_of(cg: &mut Codegen, args: &[Expr], _named: &[NamedArgument]) -> Result<Value> {
    let idx = find_index(cg, args)?;
    let iserr = cg.emit_reg(format!("icmp slt i64 {idx}, 0"));
    let val = cg.emit_reg(format!("select i1 {iserr}, i64 0, i64 {idx}"));
    make_result_if_err(
        cg,
        Value::new(val, LType::I64),
        LType::I64,
        &iserr,
        Some("indexOf: substring not found"),
    )
}

/// `substring(s, start, end) -> Result<string, _>` (NULL ⇒ Error).
fn substring(cg: &mut Codegen, args: &[Expr], _named: &[NamedArgument]) -> Result<Value> {
    let types = [LType::Str, LType::I64, LType::I64];
    let ptr = nullable_text_call(cg, "osp_string_substring", &types, args)?;
    owned_nullable_str(cg, &ptr, SUBSTRING_RANGE)
}

/// `s[i]` — byte `i` of `s` as a one-byte string, [BUILTIN-STRING-SUBSTRING]'s
/// `substring(s, i, i + 1)`: `Result<string, string>`, Error outside the string.
pub(crate) fn byte_string_at(cg: &mut Codegen, s: &Value, index: &Value) -> Result<Value> {
    let end = cg.emit_reg(format!("add i64 {}, 1", index.operand));
    let ptr = cg.call(
        "i8*",
        "osp_string_substring",
        "i8*, i64, i64",
        &[&s.operand, &index.operand, &end],
    );
    owned_nullable_str(cg, &ptr, "string index out of range")
}

/// A fallible string transform returning a runtime `char*` that is NULL on
/// failure, wrapped into `Result<string, _>` with `errmsg` as the Error reason.
/// `argtys` lists each argument's LLVM type in order.
fn nullable_str(
    cg: &mut Codegen,
    cname: &str,
    argtys: &[LType],
    errmsg: &str,
    args: &[Expr],
    _named: &[NamedArgument],
) -> Result<Value> {
    let ptr = nullable_text_call(cg, cname, argtys, args)?;
    owned_nullable_str(cg, &ptr, errmsg)
}

/// Call a runtime entry that returns an owned string, or null for its error.
pub(crate) fn nullable_text_call(
    cg: &mut Codegen,
    cname: &str,
    argtys: &[LType],
    args: &[Expr],
) -> Result<String> {
    let (ops, params) = typed_args_for_types(cg, argtys, args)?;
    Ok(call_ops(cg, "i8*", cname, &params, &ops))
}

/// `parseInt`/`parseFloat`: strict parse writing through an out-slot, returning
/// `0` on success. `inner` is the parsed value's LLVM type.
fn parse_strict(
    cg: &mut Codegen,
    cname: &str,
    inner: LType,
    errmsg: &str,
    args: &[Expr],
    _named: &[NamedArgument],
) -> Result<Value> {
    let s = arg(cg, args, 0, LType::Str)?;
    let slot = cg.hoist_slot(&inner.to_string());
    let zero = crate::llty::zero_literal(inner);
    cg.emit(format!("store {inner} {zero}, {inner}* {slot}"));
    let rc = cg.call(
        "i64",
        cname,
        &format!("i8*, {inner}*"),
        &[&s.operand, &slot],
    );
    let parsed = cg.emit_reg(format!("load {inner}, {inner}* {slot}"));
    let iserr = cg.emit_reg(format!("icmp ne i64 {rc}, 0"));
    make_result_if_err(cg, Value::new(parsed, inner), inner, &iserr, Some(errmsg))
}

/// `lines`/`words`: split a string into a `List<string>`. The C `osp_string_list`
/// shares its leading `i64 length` with the runtime list, so list builtins read
/// it directly; tag the handle as a list.
fn string_list(cg: &mut Codegen, cname: &str, args: &[Expr]) -> Result<Value> {
    let s = arg(cg, args, 0, LType::Str)?;
    let r = cg.call("i8*", cname, "i8*", &[&s.operand]);
    let v = Value::handle(r, crate::listlit::STRING_LIST_OWNER);
    crate::arc::own(cg, &v);
    Ok(v)
}

/// `split(s, sep) -> Result<List<string>, _>` (NULL ⇒ Error, e.g. empty sep).
fn split(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let ptr = call_two_strings(cg, args, "i8*", "osp_string_split")?;
    crate::arc::own(cg, &Value::new(&ptr, LType::Ptr));
    let iserr = cg.emit_reg(format!("icmp eq i8* {ptr}, null"));
    make_result_if_err(
        cg,
        Value::handle(ptr, crate::listlit::STRING_LIST_OWNER),
        LType::Ptr,
        &iserr,
        Some("split: separator must not be empty"),
    )
}

/// A fallible cursor builtin returning `Result<int, _>` (BUILTIN-STRING-CURSOR):
/// the C function writes its `i64` result through an out-slot and returns NULL on
/// success or a static `i8*` error message, which lands directly in the Result's
/// errmsg slot. `argtys` lists the leading argument types before the out-slot.
fn cursor_int(cg: &mut Codegen, cname: &str, argtys: &[LType], args: &[Expr]) -> Result<Value> {
    let (mut ops, params) = typed_args_for_types(cg, argtys, args)?;
    let slot = cg.hoist_slot("i64");
    cg.emit(format!("store i64 0, i64* {slot}"));
    ops.push(slot.clone());
    let full_params = format!("{params}, i64*");
    let emsg = call_ops(cg, "i8*", cname, &full_params, &ops);
    let parsed = cg.emit_reg(format!("load i64, i64* {slot}"));
    let is_err = cg.emit_reg(format!("icmp ne i8* {emsg}, null"));
    let disc = cg.emit_reg(format!("select i1 {is_err}, i8 1, i8 0"));
    make_result(cg, Value::new(parsed, LType::I64), LType::I64, &disc, &emsg)
}

/// Lower positional arguments according to their declared LLVM types.
fn typed_args_for_types(
    cg: &mut Codegen,
    argtys: &[LType],
    args: &[Expr],
) -> Result<(Vec<String>, String)> {
    let signature: Vec<_> = argtys
        .iter()
        .enumerate()
        .map(|(index, ty)| (index, *ty))
        .collect();
    typed_args(cg, &signature, args)
}

/// `fromCodePoint(cp: int) -> Result<string, _>`
/// ([BUILTIN-STRING-FROMCODEPOINT]) — the C encoder returns NULL for U+0000 or
/// a non-scalar because the runtime's NUL-terminated string ABI cannot
/// represent an embedded NUL; NULL becomes Error.
fn from_codepoint(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let cp = arg(cg, args, 0, LType::I64)?;
    let ptr = cg.call("i8*", "osp_string_from_codepoint", "i64", &[&cp.operand]);
    owned_nullable_str(cg, &ptr, "fromCodePoint: invalid code point")
}

/// `join(list: List<string>, separator: string) -> string`. The list takes the
/// runtime layout first, so a flat literal, an unbound `lines()` result, a
/// `let`-bound one and a `listAppend`/`toList`/`fold` result all join through
/// one C entry point; the flat-only `osp_string_join` read a runtime list's
/// header as `{ length, items }` and segfaulted [BUILTIN-STRING-JOIN].
fn join(cg: &mut Codegen, args: &[Expr], _named: &[NamedArgument]) -> Result<Value> {
    let list = gen_expr(cg, crate::iter::nth(args, 0)?)?;
    let list = crate::listlit::to_runtime_list(cg, list);
    let list = crate::cast::coerce_to(cg, list, LType::Ptr)?;
    let sep = arg(cg, args, 1, LType::Str)?;
    let r = cg.call(
        "i8*",
        "osp_string_join_list",
        "i8*, i8*",
        &[&list.operand, &sep.operand],
    );
    let v = Value::new(r, LType::Str);
    crate::arc::own(cg, &v);
    Ok(v)
}
