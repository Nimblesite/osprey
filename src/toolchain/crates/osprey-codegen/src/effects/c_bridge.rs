//! C-boundary wrappers and closure trampolines for `FnAbortAbi::ArithTag` and
//! `FnAbortAbi::CtxParam` functions [ERR-MODEL-SEVEN] [FFI-CALLBACKS].

use crate::builder::{Codegen, FnSig};
use crate::llty::{LType, Value};

use super::abort_ctx::{callee_symbol, emit_unhandled_die, ABORT_CTX_TY};
use super::arith_tag::{ensure_arith_die_fn, user_fn_abort_abi, wrapped_ret_ty, FnAbortAbi};

const CTX_DIE_FN: &str = "osp.ctx.die";

fn ensure_ctx_die_fn(cg: &mut Codegen) -> &'static str {
    if cg.void_callbacks.insert(CTX_DIE_FN.to_owned()) {
        let saved = cg.enter_nested_fn();
        emit_unhandled_die(cg, "Abort", "cBoundary");
        cg.exit_nested_fn(saved, "void", CTX_DIE_FN, &[]);
        cg.mark_last_function_cold();
    }
    CTX_DIE_FN
}

fn ctx_checked_return(
    ret: &str,
    returns_void: bool,
    call_instr: &str,
    die: &str,
    allow_deadline: bool,
) -> String {
    let ret_line = if returns_void || ret == "void" {
        String::from("  ret void")
    } else {
        format!("  ret {ret} %r")
    };
    let head = format!(
        "{call_instr}\n\
  %__tgt_p = getelementptr {ABORT_CTX_TY}, {ABORT_CTX_TY}* %__ctx.mem, i32 0, i32 0\n\
  %__tgt = load i64, i64* %__tgt_p"
    );
    let check = if allow_deadline {
        format!(
            "  %__is_dl = icmp eq i64 %__tgt, 1\n\
  br i1 %__is_dl, label %expired, label %check_bad\n\
expired:\n\
  store i64 0, i64* %__tgt_p\n\
  ret {ret} null\n\
check_bad:\n\
  %__bad = icmp ne i64 %__tgt, 0\n\
  br i1 %__bad, label %die, label %ok"
        )
    } else {
        String::from("  %__bad = icmp ne i64 %__tgt, 0\n  br i1 %__bad, label %die, label %ok")
    };
    format!(
        "{head}\n{check}\ndie:\n  notail call preserve_mostcc void @{die}()\n  unreachable\nok:\n{ret_line}"
    )
}

fn call_instr_for(ret: &str, target: &str, args: &str) -> String {
    if ret == "void" {
        format!("  call void {target}({args})")
    } else {
        format!("  %r = call {ret} {target}({args})")
    }
}

pub(crate) fn emit_library_wrapper(
    cg: &mut Codegen,
    ret: &str,
    name: &str,
    params: &[(LType, String)],
) {
    let plist = params
        .iter()
        .map(|(ty, n)| format!("{ty} %{n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let abi = user_fn_abort_abi(cg, name);
    if abi == FnAbortAbi::ArithTag {
        let die = ensure_arith_die_fn(cg);
        let pair_ty = wrapped_ret_ty(ret);
        let body = arith_tag_wrapper_body(
            &format!("{name}$osp"),
            ret,
            &pair_ty,
            &plist,
            die,
            ret == "void",
        );
        cg.add_global(format!("define {ret} @{name}({plist}) #0 {{\n{body}\n}}"));
        return;
    }
    if abi == FnAbortAbi::SwiftError {
        let die = ensure_arith_die_fn(cg);
        let body = swift_err_wrapper_body(&format!("{name}$osp"), ret, &plist, die, ret == "void");
        cg.add_global(format!("define {ret} @{name}({plist}) #0 {{\n{body}\n}}"));
        return;
    }
    let mut call_args = vec![String::from("i8* %__ctx")];
    call_args.extend(params.iter().map(|(ty, n)| format!("{ty} %{n}")));
    let call_instr = call_instr_for(ret, &format!("@{name}$osp"), &call_args.join(", "));
    let die = ensure_ctx_die_fn(cg);
    let tail = ctx_checked_return(ret, ret == "void", &call_instr, die, false);
    cg.add_global(format!(
        "define {ret} @{name}({plist}) #0 {{\n\
entry:\n\
  %__ctx.mem = alloca {ABORT_CTX_TY}\n\
  store {ABORT_CTX_TY} zeroinitializer, {ABORT_CTX_TY}* %__ctx.mem\n\
  %__ctx = bitcast {ABORT_CTX_TY}* %__ctx.mem to i8*\n\
{tail}\n\
}}"
    ));
}

fn arith_tag_wrapper_body(
    callee: &str,
    ret: &str,
    pair_ty: &str,
    call_str: &str,
    die: &str,
    returns_void: bool,
) -> String {
    let (head, ret_ok) = if ret == "void" {
        (
            format!("  %tag = call i64 @{callee}({call_str})"),
            String::from("  ret void"),
        )
    } else {
        let ok = if returns_void {
            String::from("  ret void")
        } else {
            format!("  %v = extractvalue {pair_ty} %pair, 0\n  ret {ret} %v")
        };
        (
            format!(
                "  %pair = call {pair_ty} @{callee}({call_str})\n  %tag = extractvalue {pair_ty} %pair, 1"
            ),
            ok,
        )
    };
    format!(
        "entry:\n{head}\n  %bad = icmp ne i64 %tag, 0\n  br i1 %bad, label %die, label %ok\ndie:\n  notail call preserve_mostcc void @{die}(i64 %tag)\n  unreachable\nok:\n{ret_ok}"
    )
}

fn swift_err_wrapper_body(
    callee: &str,
    ret: &str,
    call_str: &str,
    die: &str,
    returns_void: bool,
) -> String {
    let args = if call_str.is_empty() {
        String::from("i8** swifterror %__arith_err")
    } else {
        format!("{call_str}, i8** swifterror %__arith_err")
    };
    let call_instr = call_instr_for(ret, &format!("@{callee}"), &args);
    let ret_ok = if returns_void || ret == "void" {
        String::from("  ret void")
    } else {
        format!("  ret {ret} %r")
    };
    format!(
        "entry:\n  %__arith_err = alloca swifterror i8*\n  store i8* null, i8** %__arith_err\n{call_instr}\n  %e = load i8*, i8** %__arith_err\n  %bad = icmp ne i8* %e, null\n  br i1 %bad, label %die, label %ok\ndie:\n  %tag = ptrtoint i8* %e to i64\n  notail call preserve_mostcc void @{die}(i64 %tag)\n  unreachable\nok:\n{ret_ok}"
    )
}

pub(crate) fn emit_c_entry_thunk(
    cg: &mut Codegen,
    symbol: &str,
    (ret, plist): (&str, &str),
    sig: &FnSig,
    returns_unit: bool,
) -> String {
    let suffix = if returns_unit { "$void" } else { "$c" };
    let name = format!("{symbol}{suffix}");
    if cg.void_callbacks.insert(name.clone()) {
        let abi = user_fn_abort_abi(cg, symbol);
        let callee = callee_symbol(cg, symbol);
        let c_params: Vec<String> = plist
            .split(", ")
            .filter(|p| !p.is_empty())
            .zip(&sig.0)
            .enumerate()
            .map(|(i, (ty, param))| format!("{ty} {}%a{i}", cg.c_scalar_extension(param.ty)))
            .collect();
        let out_ret = if returns_unit { "void" } else { ret };
        if abi == FnAbortAbi::ArithTag {
            let die = ensure_arith_die_fn(cg);
            let pair_ty = wrapped_ret_ty(ret);
            let body = arith_tag_wrapper_body(
                &callee,
                ret,
                &pair_ty,
                &c_params.join(", "),
                die,
                returns_unit,
            );
            cg.add_global(format!(
                "define internal {out_ret} @{name}({}) #0 {{\n{body}\n}}",
                c_params.join(", ")
            ));
            return name;
        }
        if abi == FnAbortAbi::SwiftError {
            let die = ensure_arith_die_fn(cg);
            let body =
                swift_err_wrapper_body(&callee, ret, &c_params.join(", "), die, returns_unit);
            cg.add_global(format!(
                "define internal {out_ret} @{name}({}) #0 {{\n{body}\n}}",
                c_params.join(", ")
            ));
            return name;
        }
        let mut call_args = Vec::new();
        let has_ctx = abi == FnAbortAbi::CtxParam;
        if has_ctx {
            call_args.push(String::from("i8* %__ctx"));
        }
        call_args.extend(c_params.iter().cloned());
        let call_instr = call_instr_for(ret, &format!("@{callee}"), &call_args.join(", "));
        let body = if has_ctx {
            let die = ensure_ctx_die_fn(cg);
            let tail = ctx_checked_return(ret, returns_unit, &call_instr, die, false);
            format!(
                "  %__ctx.mem = alloca {ABORT_CTX_TY}\n\
  store {ABORT_CTX_TY} zeroinitializer, {ABORT_CTX_TY}* %__ctx.mem\n\
  %__ctx = bitcast {ABORT_CTX_TY}* %__ctx.mem to i8*\n\
{tail}"
            )
        } else {
            let ret_line = if returns_unit || ret == "void" {
                String::from("  ret void")
            } else {
                format!("  ret {ret} %r")
            };
            format!("{call_instr}\n{ret_line}")
        };
        cg.add_global(format!(
            "define internal {out_ret} @{name}({}) #0 {{\nentry:\n{body}\n}}",
            c_params.join(", ")
        ));
    }
    name
}

/// Wrap an Osprey closure cell `(ctx, env, args...)` in a 2-word C-callable cell
/// `{ @thunk(wrap, args...), inner }` for C bridges (`http_listen_closure`,
/// `spawn_process_with_closure`, `spawn_argv_with_closure`) that invoke slot 0
/// without `%__ctx`. [BUILTIN-PROCESS-CLOSURE] [BUILTIN-PROCESS-SPAWN-ARGV]
pub(crate) fn wrap_c_closure_cell(cg: &mut Codegen, inner: &Value, builtin: &str) -> Value {
    let (thunk, ret, c_params, inner_ret, call_args, allow_deadline) = match builtin {
        "httpListen" => (
            "__c_closure_httpListen",
            "i8*",
            "i8* %wrap, i8* %a0, i8* %a1, i8* %a2, i8* %a3",
            "i8*",
            "i8* %__ctx, i8* %inner, i8* %a0, i8* %a1, i8* %a2, i8* %a3",
            false,
        ),
        "httpListen_timed" => (
            "__c_closure_httpListen_timed",
            "i8*",
            "i8* %wrap, i8* %a0, i8* %a1, i8* %a2, i8* %a3",
            "i8*",
            "i8* %__ctx, i8* %inner, i8* %a0, i8* %a1, i8* %a2, i8* %a3",
            true,
        ),
        // `spawnProcess` and `spawnArgv` events share this one C shape,
        // `void (i8*, i64, i64, i8*)` [BUILTIN-PROCESS-SPAWN-ARGV]; callers
        // gate on `closure_bridge`, so nothing else reaches here.
        _ => (
            "__c_closure_processEvent",
            "void",
            "i8* %wrap, i64 %a0, i64 %a1, i8* %a2",
            "i64",
            "i8* %__ctx, i8* %inner, i64 %a0, i64 %a1, i8* %a2",
            false,
        ),
    };
    if cg.void_callbacks.insert(thunk.to_owned()) {
        let inner_tys = match builtin {
            "httpListen" | "httpListen_timed" => "i8*, i8*, i8*, i8*, i8*, i8*",
            _ => "i8*, i8*, i64, i64, i8*",
        };
        let die = ensure_ctx_die_fn(cg);
        let mut call_instr = call_instr_for(inner_ret, "%fp", call_args);
        if allow_deadline {
            call_instr.insert_str(0, &super::answer::answers_request(cg));
        }
        let tail = ctx_checked_return(inner_ret, ret == "void", &call_instr, die, allow_deadline);
        cg.add_global(format!(
            "define internal {ret} @{thunk}({c_params}) #0 {{\n\
entry:\n\
  %__ctx.mem = alloca {ABORT_CTX_TY}\n\
  store {ABORT_CTX_TY} zeroinitializer, {ABORT_CTX_TY}* %__ctx.mem\n\
  %__ctx = bitcast {ABORT_CTX_TY}* %__ctx.mem to i8*\n\
  %wp = bitcast i8* %wrap to {{ i8*, i8* }}*\n\
  %ip = getelementptr {{ i8*, i8* }}, {{ i8*, i8* }}* %wp, i32 0, i32 1\n\
  %inner = load i8*, i8** %ip\n\
  %cp = bitcast i8* %inner to {{ i8* }}*\n\
  %fpp = getelementptr {{ i8* }}, {{ i8* }}* %cp, i32 0, i32 0\n\
  %fp8 = load i8*, i8** %fpp\n\
  %fp = bitcast i8* %fp8 to {inner_ret} ({inner_tys})*\n\
{tail}\n\
}}"
        ));
    }
    let ownership = crate::arc::is_ownership_mode();
    let slot1 = if ownership {
        crate::meta::MetaField::PtrOpaque
    } else {
        crate::meta::MetaField::PtrManaged
    };
    let meta = cg.struct_meta(&[crate::meta::MetaField::PtrOpaque, slot1]);
    let cell = cg.malloc_struct("{ i8*, i8* }", meta);
    let fp_ty = match builtin {
        "httpListen" | "httpListen_timed" => "i8* (i8*, i8*, i8*, i8*, i8*)*",
        _ => "void (i8*, i64, i64, i8*)*",
    };
    let s0 = cg.emit_reg(format!(
        "getelementptr {{ i8*, i8* }}, {{ i8*, i8* }}* {cell}, i32 0, i32 0"
    ));
    cg.emit(format!(
        "store i8* bitcast ({fp_ty} @{thunk} to i8*), i8** {s0}"
    ));
    let s1 = cg.emit_reg(format!(
        "getelementptr {{ i8*, i8* }}, {{ i8*, i8* }}* {cell}, i32 0, i32 1"
    ));
    if !ownership {
        crate::arc::store_owned(cg, "i8*", &inner.operand);
    }
    cg.emit(format!("store i8* {}, i8** {s1}", inner.operand));
    let raw = cg.emit_reg(format!("bitcast {{ i8*, i8* }}* {cell} to i8*"));
    let out = Value::new(raw, LType::Ptr);
    crate::arc::own(cg, &out);
    out
}
