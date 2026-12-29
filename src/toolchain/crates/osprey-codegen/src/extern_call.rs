//! Runtime/system builtins backed by the prebuilt C archives (file I/O, process
//! management, HTTP client/server, JSON) — the camel-case Osprey name maps to
//! its snake-case C symbol with a fixed parameter signature and a return-wrapping
//! discipline. The archive symbols (`libfiber_runtime.a` / `libhttp_runtime.a`)
//! are the contract: each table entry below must match its C signature exactly.
//! A named function passed as a callback (`spawnProcess` / `spawnArgv` /
//! `httpListen` handler)
//! is lowered to a raw code pointer here in `eval_args`. Implements
//! [BUILTIN-FILE], [BUILTIN-PROCESS], [BUILTIN-HTTP], [BUILTIN-WEBSOCKET],
//! [BUILTIN-JSON], [BUILTIN-TERM]. Database APIs deliberately stay ordinary extern calls
//! [FFI-NO-DB-BUILTINS].

use crate::builder::Codegen;
use crate::error::Result;
use crate::expr::gen_expr;
use crate::llty::{LType, Value};
use crate::result::{make_result_if_err_because, result_from_nullable};
use osprey_ast::{Expr, NamedArgument};

mod table;
use table::{lookup, Ret, Sig};

/// Dispatch a runtime builtin by name, or `None` if `name` is not one.
pub(crate) fn r#gen(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    named: &[NamedArgument],
) -> Result<Option<Value>> {
    let Some(sig) = callback_signature(cg, name, args, named) else {
        return Ok(None);
    };
    let ops = eval_args(cg, name, &sig, args, named)?;
    Ok(Some(emit(cg, &sig, &ops)?))
}

fn is_timed_http_listen(name: &str, named: &[NamedArgument]) -> bool {
    name == "httpListen" && named.iter().any(|arg| arg.name == "deadline")
}

fn callback_signature(
    cg: &Codegen,
    name: &str,
    args: &[Expr],
    named: &[NamedArgument],
) -> Option<Sig> {
    if is_timed_http_listen(name, named) {
        return Some(Sig {
            cname: "http_listen_closure_timed",
            params: &[LType::I64, LType::Ptr, LType::I64],
            ret: Ret::ResultInt(None),
        });
    }
    let mut sig = lookup(name)?;
    let closure = osprey_types::c_callback_slot(name)
        .and_then(|slot| crate::expr::arg_exprs(args, named).get(slot).copied())
        .is_some_and(|expr| closure_callback(cg, expr));
    if let (Some(cname), true) = (closure_bridge(name), closure) {
        sig.cname = cname;
    }
    Some(sig)
}

/// The runtime entry that calls an Osprey function VALUE (a closure cell) for a
/// builtin whose callback slot holds one. A named function keeps the raw
/// code-pointer entry. [BUILTIN-PROCESS-CLOSURE] [BUILTIN-PROCESS-SPAWN-ARGV]
fn closure_bridge(name: &str) -> Option<&'static str> {
    match name {
        "httpListen" => Some("http_listen_closure"),
        "spawnProcess" => Some("spawn_process_with_closure"),
        "spawnArgv" => Some("spawn_argv_with_closure"),
        _ => None,
    }
}

fn closure_callback(cg: &Codegen, expr: &Expr) -> bool {
    match expr {
        Expr::TypeApply { function, .. } => closure_callback(cg, function),
        Expr::Identifier(name) => cg.lookup(name).is_some() || !cg.fn_params.contains_key(name),
        _ => true,
    }
}

/// Evaluate each argument (positional, or named in written order) and coerce it
/// to the builtin's declared parameter type. A bare user-function name in a
/// `Ptr` slot is a C callback (`spawnProcess`/`spawnArgv`/`httpListen` handler)
/// and takes
/// its RAW code pointer — the C runtime calls it through a plain
/// function-pointer cast, so a closure cell would be jumped into as code.
fn eval_args(
    cg: &mut Codegen,
    name: &str,
    sig: &Sig,
    args: &[Expr],
    named: &[NamedArgument],
) -> Result<Vec<String>> {
    let timed_http = is_timed_http_listen(name, named);
    sig.params
        .iter()
        .zip(crate::expr::arg_exprs(args, named))
        .enumerate()
        .map(|(index, (want, e))| {
            let v = if timed_http && index == 1 {
                timed_http_handler(cg, e)?
            } else {
                argument_value(cg, e, *want, name, index)?
            };
            // Flat list literals hold `{ length, data }*`, not `OspreyList*`;
            // runtime builtins expecting `Ptr` read the trie layout.
            let v = if *want == LType::Ptr {
                crate::listlit::to_runtime_list(cg, v)
            } else {
                v
            };
            Ok(crate::cast::coerce_to(cg, v, *want)?.operand)
        })
        .collect()
}

/// Lower any `httpListen(..., deadline: ms)` handler (named function, generic
/// inferred function, or closure) through one uniform timed closure trampoline
/// that absorbs sealed `OSP_ABORT_DEADLINE` ([ERR-FIBER-SERVER-DEADLINE]).
fn timed_http_handler(cg: &mut Codegen, expr: &Expr) -> Result<Value> {
    let v = gen_expr(cg, expr)?;
    if crate::effects::is_wasm(cg) {
        Ok(v)
    } else {
        Ok(crate::effects::wrap_c_closure_cell(
            cg,
            &v,
            "httpListen_timed",
        ))
    }
}

fn argument_value(
    cg: &mut Codegen,
    expr: &Expr,
    want: LType,
    name: &str,
    index: usize,
) -> Result<Value> {
    match expr {
        Expr::TypeApply {
            function, position, ..
        } => crate::expr::with_application(cg, function, *position, |cg| {
            argument_value(cg, function, want, name, index)
        }),
        Expr::Identifier(n)
            if want == LType::Ptr && cg.lookup(n).is_none() && cg.fn_params.contains_key(n) =>
        {
            callback_pointer(cg, n, name, index)
        }
        _ => {
            let v = gen_expr(cg, expr)?;
            if Some(index) == osprey_types::c_callback_slot(name)
                && closure_bridge(name).is_some()
                && closure_callback(cg, expr)
                && !crate::effects::is_wasm(cg)
            {
                Ok(crate::effects::wrap_c_closure_cell(cg, &v, name))
            } else {
                Ok(v)
            }
        }
    }
}

/// The raw code pointer for a callback argument. A handler whose types are
/// INFERRED is generic and has no `@name` symbol of its own, so pointing at one
/// emitted IR that references a body codegen never defined — reported as
/// success, rejected by clang ([`crate::monofn::specialize_callback`]). The
/// builtin's declared parameter type says exactly which instantiation the C
/// side calls, so that one is emitted and pointed at instead.
fn callback_pointer(cg: &mut Codegen, handler: &str, builtin: &str, index: usize) -> Result<Value> {
    let Some(declared) = osprey_types::builtin_callback_type(builtin, index) else {
        return Ok(crate::expr::fn_pointer(cg, handler));
    };
    if let Some(symbol) = crate::monofn::specialize_callback(cg, handler, &declared)? {
        return Ok(crate::expr::mono_fn_pointer(cg, &symbol, &declared));
    }
    let params: Vec<_> = declared
        .0
        .iter()
        .map(|t| crate::builder::ParamSig::of(&cg.prog, t))
        .collect();
    let ret_ty = crate::types::ltype_of(&declared.1);
    let res_inner = crate::types::result_inner(&declared.1);
    let sig: crate::builder::FnSig = (
        params,
        ret_ty,
        res_inner,
        None,
        crate::types::owner_name(&cg.prog, &declared.1),
        Some(declared.1.clone()),
    );
    let (ret, plist) = crate::expr::fn_ptr_parts(cg, handler);
    Ok(crate::closure::c_callback(
        cg,
        handler,
        (&ret, &plist),
        &sig,
    ))
}

/// Emit the C call and wrap its return per the builtin's discipline.
fn emit(cg: &mut Codegen, sig: &Sig, ops: &[String]) -> Result<Value> {
    let params = sig
        .params
        .iter()
        .map(|t| t.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let op_refs: Vec<&str> = ops.iter().map(String::as_str).collect();
    match sig.ret {
        Ret::Unit => {
            cg.call_void(sig.cname, &params, &op_refs);
            Ok(Value::unit())
        }
        Ret::StatusUnit => {
            let _status = cg.call("i64", sig.cname, &params, &op_refs);
            Ok(Value::unit())
        }
        Ret::Int => Ok(Value::new(
            cg.call("i64", sig.cname, &params, &op_refs),
            LType::I64,
        )),
        Ret::Float => Ok(Value::new(
            cg.call("double", sig.cname, &params, &op_refs),
            LType::F64,
        )),
        Ret::Str => {
            // Fresh malloc'd C buffer — the caller owns it [GC-ARC-PERCEUS].
            let v = Value::new(cg.call("i8*", sig.cname, &params, &op_refs), LType::Str);
            crate::arc::own(cg, &v);
            Ok(v)
        }
        Ret::OptionStr => {
            // Fresh C string (or null on EOF): ownership moves directly into
            // `Some` (`Held::Moved`, zero dup, ownership-mode clean).
            let raw = cg.call("i8*", sig.cname, &params, &op_refs);
            crate::aggregate::option_from_nullable_str(cg, &raw)
        }
        Ret::Strs => {
            let raw = cg.call("i8*", sig.cname, &params, &op_refs);
            let v = Value::handle(raw, crate::listlit::STRING_LIST_OWNER);
            crate::arc::own(cg, &v);
            Ok(v)
        }
        Ret::ResultInt(_) | Ret::ResultStatus | Ret::ResultUnit(_) => {
            status_result(cg, sig, &params, &op_refs)
        }
        Ret::ResultStr(err) => {
            clear_io_error(cg);
            let r = cg.call("i8*", sig.cname, &params, &op_refs);
            let reason = take_io_error(cg);
            // Own the raw C buffer; the Result payload store dups its own +1,
            // so this one drops at region end (null on the error path — no-op).
            crate::arc::own(cg, &Value::new(&r, LType::Str));
            result_from_nullable(cg, &r, err, Some(&reason))
        }
        Ret::ResultFloats(err) => {
            let owner = crate::collections::list_owner(Some("double"));
            fallible_handle(cg, sig.cname, &params, &op_refs, &owner, err)
        }
        Ret::ResultInts(err) => {
            let owner = crate::collections::list_owner(None);
            fallible_handle(cg, sig.cname, &params, &op_refs, &owner, err)
        }
        Ret::ResultStrs(err) => {
            let owner = crate::collections::list_owner(Some("i8*"));
            fallible_handle(cg, sig.cname, &params, &op_refs, &owner, err)
        }
    }
}

/// Call for a C status and wrap it: below 0 is a failure, except that a
/// `ResultStatus` fails on `OSP_NO_STATUS` alone.
fn status_result(cg: &mut Codegen, sig: &Sig, params: &str, operands: &[&str]) -> Result<Value> {
    clear_io_error(cg);
    let status = cg.call("i64", sig.cname, params, operands);
    let reason = take_io_error(cg);
    let (failed, fallback) = match sig.ret {
        Ret::ResultStatus => (format!("icmp eq i64 {status}, {}", i64::MIN), None),
        Ret::ResultInt(text) | Ret::ResultUnit(text) => (format!("icmp slt i64 {status}, 0"), text),
        _ => (format!("icmp slt i64 {status}, 0"), None),
    };
    let failed = cg.emit_reg(failed);
    let value = match sig.ret {
        Ret::ResultUnit(_) => Value::unit(),
        _ => Value::new(&status, LType::I64),
    };
    let reason = Some(reason.as_str());
    make_result_if_err_because(cg, value, LType::I64, &failed, fallback, reason)
}

/// Call a runtime producer of a fresh handle tagged `owner` and wrap it:
/// `Success(handle)`, or `Error(reason)` with the message the producer
/// recorded, falling back to `fallback` when it recorded none
/// [BUILTIN-FILE-ERRMSG].
pub(crate) fn fallible_handle(
    cg: &mut Codegen,
    callee: &str,
    params: &str,
    operands: &[&str],
    owner: &str,
    fallback: Option<&str>,
) -> Result<Value> {
    clear_io_error(cg);
    let raw = cg.call("i8*", callee, params, operands);
    let reason = take_io_error(cg);
    let handle = Value::handle(&raw, owner.to_string());
    // Own the fresh handle; the Result payload store dups its own +1, so this
    // one drops at region end (null on the error path — a no-op).
    crate::arc::own(cg, &handle);
    let is_null = cg.emit_reg(format!("icmp eq i8* {raw}, null"));
    make_result_if_err_because(cg, handle, LType::Ptr, &is_null, fallback, Some(&reason))
}

/// Retire any reason the calling thread is holding, so a failure recorded by an
/// EARLIER builtin can never be attributed to this one. Paired with
/// [`take_io_error`] around every call, this is what makes the channel
/// trustworthy rather than merely usually-right. Implements
/// [BUILTIN-FILE-ERRMSG].
pub(crate) fn clear_io_error(cg: &mut Codegen) {
    cg.add_extern("declare void @osp_io_error_clear()");
    cg.emit("call void @osp_io_error_clear()".to_string());
}

/// Take ownership of the reason the call just recorded — `null` when it
/// recorded none, which every consumer treats as "no reason given" and falls
/// back on. Owning is not optional: the channel's own buffer is reused by this
/// thread's next I/O call, but the `Result` built from it can outlive any number
/// of those, so a borrowed pointer would later read as an unrelated failure.
pub(crate) fn take_io_error(cg: &mut Codegen) -> String {
    cg.add_extern("declare i8* @osp_io_error_take()");
    let reason = cg.emit_reg("call i8* @osp_io_error_take()".to_string());
    // The errmsg store dups its own +1, so this one drops at region end
    // (null on the success path — a no-op).
    crate::arc::own(cg, &Value::new(&reason, LType::Str));
    reason
}
#[cfg(test)]
mod tests;
