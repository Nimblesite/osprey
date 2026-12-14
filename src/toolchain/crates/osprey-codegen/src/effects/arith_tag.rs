//! Register-returned arithmetic abort ABI (`{ T, i64 }`) and cold branch hints
//! for functions whose only effect is sealed `Arith` [MULTI-COST-ABORT].
//!
//! Returning `(value, tag)` in registers avoids passing `%__ctx`, eliminates
//! post-call memory loads, constant-folds checks after inlined arithmetic
//! helpers, and preserves sibling tail calls (`mutual`, `ackermann`, `gcdsum`).

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};

use super::abort_ctx::{
    abort_exit_label, abort_target_address, ctx_ptr, ctx_struct_ptr, emit_unhandled_die, field_ptr,
    is_wasm, zero_operand,
};

const FAULT_TAG_FN: &str = "osp.arith.fault.tag";
const ARITH_DIE_FN: &str = "osp.arith.die";

/// Calling convention a user or monomorphized function uses for abort propagation.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FnAbortAbi {
    /// Pure function (`![]`), `main`, extern, or pure wasm32: plain `<ret> @f(args)`.
    #[default]
    None,
    /// Sealed-`Arith` `{ <ret>, i64 }` ABI (native mutual recursion + LLVM wasm32).
    ArithTag,
    /// Non-mutually-recursive native sealed-`Arith`: trailing `i8** swifterror` slot.
    SwiftError,
    /// User `control abort`, value effects, or unresolved callbacks/instances (`i8* %__ctx`).
    CtxParam,
    /// wasm32 non-Arith-only abort via `@__osprey_abort_ctx` / `@__osprey_abort_target`.
    WasmGlobal,
}

/// Record top-level functions in a mutual-recursion cycle (`f -> g -> ... -> f`, `g != f`).
pub(crate) fn record_mutual_recursion(cg: &mut Codegen, program: &osprey_ast::Program) {
    let mut edges: HashMap<&str, BTreeSet<String>> = HashMap::new();
    for stmt in &program.statements {
        if let osprey_ast::Stmt::Function { name, body, .. } = stmt {
            let mut refs = BTreeSet::new();
            osprey_ast::freevars::free_idents(body, &mut refs);
            drop(edges.insert(name.as_str(), refs));
        }
    }
    for &start in edges.keys() {
        if in_mutual_cycle(start, &edges) {
            let _ = cg.abort_mod.mutually_recursive.insert(start.to_owned());
        }
    }
}

fn in_mutual_cycle(start: &str, edges: &HashMap<&str, BTreeSet<String>>) -> bool {
    let mut visited = HashSet::new();
    let mut stack: Vec<&str> = edges[start]
        .iter()
        .map(String::as_str)
        .filter(|&n| n != start && edges.contains_key(n))
        .collect();
    while let Some(node) = stack.pop() {
        if visited.insert(node)
            && let Some(nexts) = edges.get(node)
        {
            if nexts.contains(start) {
                return true;
            }
            stack.extend(
                nexts
                    .iter()
                    .map(String::as_str)
                    .filter(|n| edges.contains_key(n)),
            );
        }
    }
    false
}

pub(crate) fn user_fn_abort_abi(cg: &Codegen, name: &str) -> FnAbortAbi {
    if name == "main" || !cg.fn_params.contains_key(name) || cg.extern_params.contains_key(name) {
        return FnAbortAbi::None;
    }
    abi_for_target(cg, name)
}

pub(crate) fn monofn_abort_abi(cg: &Codegen, source_name: &str, is_callback: bool) -> FnAbortAbi {
    if is_callback {
        FnAbortAbi::None
    } else {
        abi_for_target(cg, source_name)
    }
}

fn abi_for_target(cg: &Codegen, name: &str) -> FnAbortAbi {
    let abi = effects_abort_abi(cg, name, cg.prog.function_effects.get(name));
    if !is_wasm(cg) || abi == FnAbortAbi::None {
        return abi;
    }
    let web_entry = name == "osprey_web_dispatch"
        || name.ends_with("_19x6f73707265795f7765625f6469737061746368");
    if cg.abort_mod.wasm_abort_target_global
        && !web_entry
        && matches!(abi, FnAbortAbi::ArithTag | FnAbortAbi::SwiftError)
    {
        FnAbortAbi::ArithTag
    } else {
        FnAbortAbi::WasmGlobal
    }
}

/// True when a recorded effect-row operation belongs to the sealed `Arith`
/// effect (`"Arith"` or `"Arith.<op>"`), never a distinct user effect whose
/// name merely shares the `"Arith"` prefix (e.g. `effect Arithmetic`).
pub(crate) fn is_arith_operation(op: &str) -> bool {
    op == osprey_ast::ARITH_EFFECT
        || op
            .strip_prefix(osprey_ast::ARITH_EFFECT)
            .is_some_and(|rest| rest.starts_with('.'))
}

fn effects_abort_abi(
    cg: &Codegen,
    name: &str,
    req: Option<&osprey_types::EffectRequirements>,
) -> FnAbortAbi {
    let Some(r) = req else {
        return FnAbortAbi::CtxParam;
    };
    if r.unresolved_callbacks || r.unresolved_instances {
        return FnAbortAbi::CtxParam;
    }
    let mut has_arith = false;
    for op in &r.operations {
        if op == "div" {
            if cg.abort_mod.has_timed_spawn {
                return FnAbortAbi::CtxParam;
            }
            continue;
        }
        if is_arith_operation(op) {
            has_arith = true;
        } else {
            return FnAbortAbi::CtxParam;
        }
    }
    if cg.abort_mod.has_timed_spawn && cg.abort_mod.blocking_fns.contains(name) {
        return FnAbortAbi::CtxParam;
    }
    if !has_arith {
        return FnAbortAbi::None;
    }
    if cg.abort_mod.mutually_recursive.contains(name) {
        FnAbortAbi::ArithTag
    } else {
        FnAbortAbi::SwiftError
    }
}

pub(crate) fn wrapped_ret_ty(ret: &str) -> String {
    if ret == "void" {
        "i64".into()
    } else {
        format!("{{ {ret}, i64 }}")
    }
}

pub(crate) fn arith_tag_code(operation: &str) -> Result<i64> {
    match operation {
        "overflow" => Ok(1),
        "divideByZero" => Ok(2),
        "remainderByZero" => Ok(3),
        _ => Err(CodegenError::invalid("unknown arithmetic fault")),
    }
}

/// Emit a function return, wrapping in `{ ret, i64 0 }` when the enclosing
/// function uses [`FnAbortAbi::ArithTag`].
pub(crate) fn emit_fn_return(cg: &mut Codegen, ret_ty: &str, operand: &str) {
    if cg.abort.abi == FnAbortAbi::ArithTag {
        if ret_ty == "void" {
            cg.emit("ret i64 0");
            return;
        }
        let pair_ty = wrapped_ret_ty(ret_ty);
        let reg = cg.emit_reg(format!(
            "insertvalue {pair_ty} {{ {ret_ty} undef, i64 0 }}, {ret_ty} {operand}, 0"
        ));
        cg.emit(format!("ret {pair_ty} {reg}"));
    } else if ret_ty == "void" {
        cg.emit("ret void");
    } else {
        cg.emit(format!("ret {ret_ty} {operand}"));
    }
}

pub(crate) fn emit_arith_tag_exit_block(cg: &mut Codegen, ret: &str) {
    cg.start_block("__abort.exit");
    let edges = std::mem::take(&mut cg.abort.arith_exit_edges);
    let tag = merge_arith_tag(cg, &edges);
    if cg.arc_slot_count > 0 {
        crate::arc::release_slot_range(cg, 0, cg.arc_slot_count);
    }
    let tco_slots = std::mem::take(&mut cg.abort.tco_owned_slots);
    crate::arc::release_named_slots(cg, &tco_slots);
    if ret == "void" {
        cg.emit(format!("ret i64 {tag}"));
        return;
    }
    let (zero, pair_ty) = (zero_operand(ret), wrapped_ret_ty(ret));
    let out = cg.emit_reg(format!(
        "insertvalue {pair_ty} {{ {ret} {zero}, i64 undef }}, i64 {tag}, 1"
    ));
    cg.emit(format!("ret {pair_ty} {out}"));
}

fn merge_arith_tag(cg: &mut Codegen, edges: &[(String, String)]) -> String {
    let Some((_, first)) = edges.first() else {
        return String::from("1");
    };
    if edges.iter().all(|(_, tag)| tag == first) {
        return first.clone();
    }
    let pairs: Vec<String> = edges
        .iter()
        .map(|(pred, tag)| format!("[ {tag}, %{pred} ]"))
        .collect();
    cg.emit_reg(format!("phi i64 {}", pairs.join(", ")))
}

fn can_direct_tail_call(cg: &Codegen, want: FnAbortAbi, ret_ty: &str, is_tail: bool) -> bool {
    is_tail
        && cg.abort.abi == want
        && cg.abort.regions.is_empty()
        && cg.local_try.is_none()
        && cg.arc_slot_count == 0
        && cg.abort.tco_owned_slots.is_empty()
        && cg.cell_vars.is_empty()
        && cg.abort.ret_ty.as_deref() == Some(ret_ty)
}

/// Tail-return through the same abort context. The parent still reads the
/// pending abort target, and this frame has no catch or cleanup to run.
pub(crate) fn try_ctx_tail_call(
    cg: &mut Codegen,
    abi: FnAbortAbi,
    callee: &str,
    ret_ty: &str,
    typed_args: &str,
    is_tail: bool,
) -> bool {
    if !can_direct_tail_call(cg, abi, ret_ty, is_tail) {
        return false;
    }
    emit_tail_call_return(cg, callee, ret_ty, typed_args);
    true
}

fn emit_tail_call_return(cg: &mut Codegen, callee: &str, ret_ty: &str, typed_args: &str) {
    if ret_ty == "void" {
        cg.emit(format!("tail call void @{callee}({typed_args})"));
        cg.emit("ret void");
    } else {
        let reg = cg.emit_reg(format!("tail call {ret_ty} @{callee}({typed_args})"));
        cg.emit(format!("ret {ret_ty} {reg}"));
    }
    cg.tail.jumped = true;
}

/// Call an [`FnAbortAbi::ArithTag`] or [`FnAbortAbi::SwiftError`] callee.
/// Returns `None` when a direct tail return was emitted.
pub(crate) fn call_arith_abi_callee(
    cg: &mut Codegen,
    abi: FnAbortAbi,
    callee: &str,
    ret_ty: &str,
    typed_args: &str,
    is_tail: bool,
) -> Option<String> {
    if abi == FnAbortAbi::SwiftError {
        call_swift_err_callee(cg, callee, ret_ty, typed_args, is_tail)
    } else {
        call_arith_tag_callee(cg, callee, ret_ty, typed_args, is_tail)
    }
}

fn swift_err_args(typed_args: &str, err_ptr: &str) -> String {
    if typed_args.is_empty() {
        format!("i8** swifterror {err_ptr}")
    } else {
        format!("{typed_args}, i8** swifterror {err_ptr}")
    }
}

fn call_swift_err_callee(
    cg: &mut Codegen,
    callee: &str,
    ret_ty: &str,
    typed_args: &str,
    is_tail: bool,
) -> Option<String> {
    if can_direct_tail_call(cg, FnAbortAbi::SwiftError, ret_ty, is_tail) {
        let full_args = swift_err_args(typed_args, "%__arith_err");
        emit_tail_call_return(cg, callee, ret_ty, &full_args);
        return None;
    }
    let use_param = cg.abort.abi == FnAbortAbi::SwiftError
        && cg.abort.regions.is_empty()
        && cg.local_try.is_none();
    let err_ptr = if use_param {
        "%__arith_err"
    } else {
        cg.abort.has_local_swift_err = true;
        "%__local_arith_err"
    };
    let full_args = swift_err_args(typed_args, err_ptr);
    let result = if ret_ty == "void" {
        cg.emit(format!("call void @{callee}({full_args})"));
        String::new()
    } else {
        cg.emit_reg(format!("call {ret_ty} @{callee}({full_args})"))
    };
    let loaded = cg.emit_reg(format!("load i8*, i8** {err_ptr}"));
    let bad = cg.emit_reg(format!("icmp ne i8* {loaded}, null"));
    let prof = cg.cold_branch_suffix();
    let ok = cg.fresh_label();
    if use_param {
        cg.abort.used_abort_exit = true;
        cg.emit(format!(
            "br i1 {bad}, label %__abort.exit, label %{ok}{prof}"
        ));
    } else {
        let fault = cg.fresh_label();
        cg.emit(format!("br i1 {bad}, label %{fault}, label %{ok}{prof}"));
        cg.start_block(&fault);
        cg.emit("store i8* null, i8** %__local_arith_err");
        let tag = cg.emit_reg(format!("ptrtoint i8* {loaded} to i64"));
        dispatch_arith_fault_tag(cg, &tag);
    }
    cg.start_block(&ok);
    Some(result)
}

fn dispatch_arith_fault_tag(cg: &mut Codegen, tag: &str) {
    if super::local_try::try_branch_local_tag(cg, tag) {
        return;
    }
    if cg.abort.abi == FnAbortAbi::ArithTag && cg.abort.regions.is_empty() && cg.local_try.is_none()
    {
        let pred = cg.cur_block().to_owned();
        cg.abort.arith_exit_edges.push((pred, tag.to_owned()));
        cg.abort.used_abort_exit = true;
        cg.emit("br label %__abort.exit");
    } else {
        emit_arith_fault_by_tag(cg, tag);
    }
}

/// Call an [`FnAbortAbi::ArithTag`] callee, forwarding faults by register tag or
/// bridging into `%__ctx` when called from a `CtxParam`/handler/`main` caller.
/// Returns `None` when a direct sibling tail return was emitted.
fn call_arith_tag_callee(
    cg: &mut Codegen,
    callee: &str,
    ret_ty: &str,
    typed_args: &str,
    is_tail: bool,
) -> Option<String> {
    let pair_ty = wrapped_ret_ty(ret_ty);
    if can_direct_tail_call(cg, FnAbortAbi::ArithTag, ret_ty, is_tail) {
        emit_tail_call_return(cg, callee, &pair_ty, typed_args);
        return None;
    }
    let pair = cg.emit_reg(format!("call {pair_ty} @{callee}({typed_args})"));
    let tag = if ret_ty == "void" {
        pair.clone()
    } else {
        cg.emit_reg(format!("extractvalue {pair_ty} {pair}, 1"))
    };
    let bad = cg.emit_reg(format!("icmp ne i64 {tag}, 0"));
    let prof = cg.cold_branch_suffix();
    let ok = cg.fresh_label();
    if cg.abort.abi == FnAbortAbi::ArithTag && cg.abort.regions.is_empty() && cg.local_try.is_none()
    {
        cg.abort
            .arith_exit_edges
            .push((cg.cur_block().to_owned(), tag));
        cg.abort.used_abort_exit = true;
        cg.emit(format!(
            "br i1 {bad}, label %__abort.exit, label %{ok}{prof}"
        ));
    } else {
        let fault = cg.fresh_label();
        cg.emit(format!("br i1 {bad}, label %{fault}, label %{ok}{prof}"));
        cg.start_block(&fault);
        if super::local_try::try_branch_local_tag(cg, &tag) {
        } else if cg.abort.abi == FnAbortAbi::SwiftError
            && cg.abort.regions.is_empty()
            && cg.local_try.is_none()
        {
            let err_p = cg.emit_reg(format!("inttoptr i64 {tag} to i8*"));
            cg.emit(format!("store i8* {err_p}, i8** %__arith_err"));
            cg.abort.used_abort_exit = true;
            cg.emit("br label %__abort.exit");
        } else {
            emit_arith_fault_by_tag(cg, &tag);
        }
    }
    cg.start_block(&ok);
    let out = if ret_ty == "void" {
        String::new()
    } else {
        cg.emit_reg(format!("extractvalue {pair_ty} {pair}, 0"))
    };
    if cg.abort_mod.wasm_abort_target_global {
        cg.abort.wasm_clear_at = Some(cg.emission_position());
    }
    Some(out)
}

fn emit_arith_fault_by_tag(cg: &mut Codegen, tag: &str) {
    ensure_arith_fault_tag_fn(cg);
    let args = if is_wasm(cg) {
        format!("i64 {tag}")
    } else {
        format!("i8* {}, i64 {tag}", ctx_ptr(cg))
    };
    cg.emit(format!(
        "notail call preserve_mostcc void @{FAULT_TAG_FN}({args})"
    ));
    let exit = abort_exit_label(cg);
    cg.emit(format!("br label %{exit}"));
}

pub(crate) fn ensure_arith_die_fn(cg: &mut Codegen) -> &'static str {
    if !cg.abort_mod.take_once(super::abort_ctx::MOD_ARITH_DIE) {
        return ARITH_DIE_FN;
    }
    let saved = cg.enter_nested_fn();
    let (ovf, div, rem, dl) = (
        cg.fresh_label(),
        cg.fresh_label(),
        cg.fresh_label(),
        cg.fresh_label(),
    );
    cg.emit(format!(
        "switch i64 %tag, label %{rem} [ i64 1, label %{ovf} i64 2, label %{div} i64 4, label %{dl} ]"
    ));
    for (lbl, eff, op) in [
        (&ovf, osprey_ast::ARITH_EFFECT, "overflow"),
        (&div, osprey_ast::ARITH_EFFECT, "divideByZero"),
        (&rem, osprey_ast::ARITH_EFFECT, "remainderByZero"),
        (&dl, "Fiber", "deadlineExceeded"),
    ] {
        cg.start_block(lbl);
        emit_unhandled_die(cg, eff, op);
    }
    cg.exit_nested_fn(saved, "void", ARITH_DIE_FN, &[(LType::I64, "tag".into())]);
    cg.mark_last_function_cold();
    ARITH_DIE_FN
}

fn ensure_arith_fault_tag_fn(cg: &mut Codegen) {
    if !cg.abort_mod.take_once(super::abort_ctx::MOD_FAULT_TAG) {
        return;
    }
    let (die, saved) = (ensure_arith_die_fn(cg), cg.enter_nested_fn());
    cg.abort.set_param(!is_wasm(cg));
    let ctx_p = ctx_struct_ptr(cg);
    let is_dl = cg.emit_reg("icmp eq i64 %tag, 4");
    let arith_lbl = cg.open_guard(&is_dl);
    let dl_tgt_p = abort_target_address(cg, Some(&ctx_p));
    let deadline = super::abort_ctx::ABORT_DEADLINE;
    cg.emit(format!("store i64 {deadline}, {dl_tgt_p}\n  ret void"));
    cg.start_block(&arith_lbl);
    let arith_p = field_ptr(cg, &ctx_p, 2);
    let arith_tgt = cg.emit_reg(format!("load i64, i64* {arith_p}"));
    let unhandled = cg.emit_reg(format!("icmp eq i64 {arith_tgt}, 0"));
    let raise_lbl = cg.open_guard(&unhandled);
    cg.emit(format!(
        "notail call preserve_mostcc void @{die}(i64 %tag)\n  unreachable"
    ));
    cg.start_block(&raise_lbl);
    let op = cg.emit_reg("sub i64 %tag, 1");
    let (tgt_p, op_p) = (
        abort_target_address(cg, Some(&ctx_p)),
        field_ptr(cg, &ctx_p, 3),
    );
    cg.emit(format!(
        "store i64 {arith_tgt}, {tgt_p}\n  store i64 {op}, i64* {op_p}\n  ret void"
    ));
    cg.exit_nested_fn(saved, "void", FAULT_TAG_FN, &[(LType::I64, "tag".into())]);
    cg.mark_last_function_cold();
}

pub(crate) fn declared_user_ret_spelling(cg: &Codegen, name: &str) -> String {
    cg.fn_ret_result_inner(name).map_or_else(
        || cg.fn_ret_spelling(name),
        |i| Value::result(String::new(), i).llvm_ty(),
    )
}
