//! Checked-add accumulator tail-call optimization (TRMC for non-negative `i64`
//! sums). Converts linear recursion like `1 + collatz(next)` or
//! `add(1, collatz(next))` into a register loop with exact checked-overflow
//! semantics: for non-negative summands `a, b, c >= 0`, `a + (b + c)` overflows
//! `i64` iff `(a + b) + c` does, so left-associating into `%tco.acc` preserves
//! both the value and every `Arith.overflow` trap.

pub(crate) mod accumulator;
mod arith;
mod fast_span;
mod position;
pub(crate) mod remainder;
mod scan;
mod self_loop;
pub(crate) use arith::{record_arith_summary, unwrap_block, ArithSummaries};
pub(crate) use position::TailPosition;
pub(crate) use self_loop::{
    try_emit_self_tail_jump, try_lower_self_tco, SelfTcoInput, SelfTcoOutcome, TailState,
};

use crate::builder::{Codegen, ParamSig};
use crate::error::Result;
use crate::expr::gen_expr;
use crate::llty::{LType, Value};
use arith::{
    guard_nonneg, is_arith_only_effects, is_int_type, is_pure_nonneg, is_pure_overflow_only,
};
use osprey_ast::{Expr, MatchArm, Parameter, Pattern};
use std::collections::BTreeSet;

fn is_i64_ltype(ty: LType) -> bool {
    ty == LType::I64
}

fn references_name(expr: &Expr, name: &str) -> bool {
    let mut idents = BTreeSet::new();
    osprey_ast::freevars::free_idents(expr, &mut idents);
    idents.contains(name)
}

fn as_self_call<'a>(expr: &'a Expr, name: &str, arity: usize) -> Option<&'a [Expr]> {
    let Expr::Call {
        function,
        arguments,
        named_arguments,
    } = unwrap_block(expr)
    else {
        return None;
    };
    if !named_arguments.is_empty() || arguments.len() != arity {
        return None;
    }
    matches!(unwrap_block(function), Expr::Identifier(f) if f == name)
        .then_some(arguments.as_slice())
}

fn split_checked_add_self<'a>(
    cg: &Codegen,
    expr: &'a Expr,
    name: &str,
    arity: usize,
) -> Option<(&'a Expr, &'a [Expr])> {
    let (lhs, rhs) = match unwrap_block(expr) {
        Expr::Binary {
            op, left, right, ..
        } if op == "+" => (left.as_ref(), right.as_ref()),
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } if named_arguments.is_empty() => {
            let (Expr::Identifier(callee), [first, second]) =
                (unwrap_block(function), arguments.as_slice())
            else {
                return None;
            };
            if !cg.arith_summaries.add_wrappers.contains(callee) {
                return None;
            }
            (first, second)
        }
        _ => return None,
    };
    if let Some(args) = as_self_call(rhs, name, arity) {
        return Some((lhs, args));
    }
    if let Some(args) = as_self_call(lhs, name, arity) {
        return Some((rhs, args));
    }
    None
}

fn supported_pattern(pat: &Pattern) -> bool {
    match pat {
        Pattern::Wildcard => true,
        Pattern::Literal(lit) => matches!(lit.as_ref(), Expr::Integer(_) | Expr::Bool(_)),
        _ => false,
    }
}

struct Analysis<'a> {
    has_accum: bool,
    int_params: BTreeSet<String>,
    unproven_base_params: BTreeSet<String>,
    rec_calls: Vec<(BTreeSet<String>, &'a [Expr])>,
}

pub(super) fn arm_bool_value(
    pat: &Pattern,
    seen_true: &mut bool,
    seen_false: &mut bool,
) -> Option<bool> {
    match pat {
        Pattern::Literal(lit) => match lit.as_ref() {
            Expr::Bool(true) => {
                *seen_true = true;
                Some(true)
            }
            Expr::Bool(false) => {
                *seen_false = true;
                Some(false)
            }
            _ => None,
        },
        Pattern::Wildcard if *seen_true && !*seen_false => Some(false),
        Pattern::Wildcard if *seen_false && !*seen_true => Some(true),
        _ => None,
    }
}

fn analyze_expr<'a>(
    cg: &Codegen,
    expr: &'a Expr,
    name: &str,
    parameters: &[Parameter],
    nonneg: &BTreeSet<String>,
    state: &mut Analysis<'a>,
) -> bool {
    let expr = unwrap_block(expr);
    if let Expr::Match { value, arms } = expr {
        return analyze_match(cg, value, arms, name, parameters, nonneg, state);
    }
    if let Some((k_expr, args)) = split_checked_add_self(cg, expr, name, parameters.len()) {
        if !is_pure_nonneg(k_expr, nonneg, &cg.arith_summaries)
            || references_name(k_expr, name)
            || !args.iter().all(|a| {
                !references_name(a, name)
                    && is_pure_overflow_only(a, &state.int_params, &cg.arith_summaries)
            })
        {
            return false;
        }
        state.has_accum = true;
        state.rec_calls.push((nonneg.clone(), args));
        return true;
    }
    if let Some(args) = as_self_call(expr, name, parameters.len()) {
        if !args.iter().all(|a| {
            !references_name(a, name)
                && is_pure_overflow_only(a, &state.int_params, &cg.arith_summaries)
        }) {
            return false;
        }
        state.rec_calls.push((nonneg.clone(), args));
        return true;
    }
    analyze_base(cg, expr, name, parameters, nonneg, state)
}

fn analyze_match<'a>(
    cg: &Codegen,
    value: &Expr,
    arms: &'a [MatchArm],
    name: &str,
    parameters: &[Parameter],
    nonneg: &BTreeSet<String>,
    state: &mut Analysis<'a>,
) -> bool {
    if references_name(value, name)
        || arms.is_empty()
        || !is_pure_overflow_only(value, &state.int_params, &cg.arith_summaries)
    {
        return false;
    }
    let guard = guard_nonneg(value);
    let (mut seen_true, mut seen_false) = (false, false);
    for arm in arms {
        if !supported_pattern(&arm.pattern) {
            return false;
        }
        let arm_bool = arm_bool_value(&arm.pattern, &mut seen_true, &mut seen_false);
        let mut arm_nonneg = nonneg.clone();
        if let (Some((param, on_true)), Some(branch)) = (guard, arm_bool)
            && branch == on_true
            && state.int_params.contains(param)
        {
            let _ = arm_nonneg.insert(param.to_owned());
        }
        if !analyze_expr(cg, &arm.body, name, parameters, &arm_nonneg, state) {
            return false;
        }
    }
    true
}

fn analyze_base(
    cg: &Codegen,
    expr: &Expr,
    name: &str,
    parameters: &[Parameter],
    nonneg: &BTreeSet<String>,
    state: &mut Analysis<'_>,
) -> bool {
    if references_name(expr, name) {
        return false;
    }
    if is_pure_nonneg(expr, nonneg, &cg.arith_summaries) {
        return true;
    }
    if let Expr::Identifier(id) = expr
        && parameters.iter().any(|p| p.name == *id)
    {
        let _ = state.unproven_base_params.insert(id.clone());
        return true;
    }
    false
}

/// Every base parameter not known non-negative on entry must be guarded `>= 0`
/// before every recursive call AND remain `>= 0` across every recursive step,
/// so negative inputs hit the base arm on iteration 0 (`0 + base == base`) and
/// positive inputs stay non-negative on every iteration.
fn unproven_bases_safe(cg: &Codegen, parameters: &[Parameter], state: &Analysis<'_>) -> bool {
    state.unproven_base_params.iter().all(|param| {
        let Some(idx) = parameters.iter().position(|p| p.name == *param) else {
            return false;
        };
        state.rec_calls.iter().all(|(active_nonneg, args)| {
            active_nonneg.contains(param)
                && args
                    .get(idx)
                    .is_some_and(|arg| is_pure_nonneg(arg, active_nonneg, &cg.arith_summaries))
        })
    })
}

fn eligible(
    cg: &Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    param_sig: &[(ParamSig, Option<String>)],
) -> bool {
    if parameters.is_empty()
        || cg.value_discarded
        || !cg.cell_vars.is_empty()
        || cg.abort_mod.arith_trace_file.is_some()
        || !is_arith_only_effects(cg, name, true)
    {
        return false;
    }
    if !cg.prog.return_type(name).is_some_and(is_int_type) {
        return false;
    }
    let all_i64 = param_sig
        .iter()
        .all(|(pty, _)| is_i64_ltype(pty.ty) && pty.result_inner.is_none() && pty.fiber.is_none());
    if !all_i64 {
        return false;
    }
    let mut state = Analysis {
        has_accum: false,
        int_params: parameters.iter().map(|p| p.name.clone()).collect(),
        unproven_base_params: BTreeSet::new(),
        rec_calls: Vec::new(),
    };
    let nonneg = BTreeSet::new();
    analyze_expr(cg, body, name, parameters, &nonneg, &mut state)
        && state.has_accum
        && unproven_bases_safe(cg, parameters, &state)
}

struct LoopCtx<'a> {
    name: &'a str,
    arity: usize,
    loop_label: String,
    loop_frame_depth: usize,
    acc_slot: String,
    param_slots: Vec<String>,
}

fn emit_step(
    cg: &mut Codegen,
    ctx: &LoopCtx<'_>,
    k_expr: Option<&Expr>,
    args: &[Expr],
) -> Result<()> {
    let mut vals = Vec::with_capacity(args.len());
    for a in args {
        vals.push(gen_expr(cg, a)?);
    }
    if let Some(k_expr) = k_expr {
        let k_val = gen_expr(cg, k_expr)?;
        let acc = Value::new(
            cg.emit_reg(format!("load i64, i64* {}", ctx.acc_slot)),
            LType::I64,
        );
        let next = crate::arithmetic::binary(cg, "add", acc, k_val)?;
        cg.emit(format!("store i64 {}, i64* {}", next.operand, ctx.acc_slot));
    }
    for (slot, v) in ctx.param_slots.iter().zip(vals) {
        cg.emit(format!("store i64 {}, i64* {slot}", v.operand));
    }
    crate::arc::release_frames_from(cg, ctx.loop_frame_depth);
    cg.emit(format!("br label %{}", ctx.loop_label));
    Ok(())
}

fn emit_base(cg: &mut Codegen, ctx: &LoopCtx<'_>, expr: &Expr) -> Result<()> {
    let acc = Value::new(
        cg.emit_reg(format!("load i64, i64* {}", ctx.acc_slot)),
        LType::I64,
    );
    let res = if matches!(unwrap_block(expr), Expr::Integer(0)) {
        acc
    } else {
        let base = gen_expr(cg, expr)?;
        crate::arithmetic::binary(cg, "add", acc, base)?
    };
    crate::arc::release_frames_from(cg, ctx.loop_frame_depth);
    crate::effects::emit_fn_return(cg, "i64", &res.operand);
    Ok(())
}

fn emit_match(cg: &mut Codegen, ctx: &LoopCtx<'_>, value: &Expr, arms: &[MatchArm]) -> Result<()> {
    let disc = gen_expr(cg, value)?;
    for (idx, arm) in arms.iter().enumerate() {
        let is_last = idx + 1 == arms.len();
        match &arm.pattern {
            Pattern::Wildcard => {
                emit_tco_expr(cg, ctx, &arm.body)?;
                return Ok(());
            }
            Pattern::Literal(lit) => {
                let (ty, rhs) = match lit.as_ref() {
                    Expr::Integer(n) if matches!(disc.ty, LType::Num(num) if !num.is_float()) => {
                        (disc.ty.as_str(), n.to_string())
                    }
                    Expr::Bool(b) if disc.ty == LType::I1 => {
                        ("i1", if *b { "1" } else { "0" }.to_string())
                    }
                    _ => return Err(unsupported_arm()),
                };
                let cmp = cg.emit_reg(format!("icmp eq {ty} {}, {rhs}", disc.operand));
                let hit = cg.fresh_label();
                let miss = cg.fresh_label();
                cg.emit(format!("br i1 {cmp}, label %{hit}, label %{miss}"));
                cg.start_block(&hit);
                emit_tco_expr(cg, ctx, &arm.body)?;
                cg.start_block(&miss);
                if is_last {
                    cg.emit("unreachable");
                }
            }
            _ => return Err(unsupported_arm()),
        }
    }
    Ok(())
}

/// A match arm `supported_pattern` should have refused reached the loop emitter.
fn unsupported_arm() -> crate::error::CodegenError {
    crate::error::CodegenError::unsupported(
        "tail-call loop: match arm pattern outside supported_pattern",
    )
}

fn emit_tco_expr(cg: &mut Codegen, ctx: &LoopCtx<'_>, expr: &Expr) -> Result<()> {
    let expr = unwrap_block(expr);
    if let Expr::Match { value, arms } = expr {
        return emit_match(cg, ctx, value, arms);
    }
    if let Some((k_expr, args)) = split_checked_add_self(cg, expr, ctx.name, ctx.arity) {
        return emit_step(cg, ctx, Some(k_expr), args);
    }
    if let Some(args) = as_self_call(expr, ctx.name, ctx.arity) {
        return emit_step(cg, ctx, None, args);
    }
    emit_base(cg, ctx, expr)
}

/// Emit `name` as a checked-add accumulator loop when eligible; returns `true`
/// if emitted (caller must not emit the normal body or `finish_function`).
pub(crate) fn try_emit_checked_add_tco(
    cg: &mut Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    param_sig: &[(ParamSig, Option<String>)],
    llvm_params: &[(LType, String)],
) -> Result<bool> {
    if !eligible(cg, name, parameters, body, param_sig) {
        return Ok(false);
    }
    let acc_slot = cg.emit_reg("alloca i64");
    cg.emit(format!("store i64 0, i64* {acc_slot}"));
    let mut param_slots = Vec::with_capacity(parameters.len());
    for (_, reg) in llvm_params {
        let slot = cg.emit_reg("alloca i64");
        cg.emit(format!("store i64 %{reg}, i64* {slot}"));
        param_slots.push(slot);
    }
    let loop_label = cg.fresh_label();
    cg.emit(format!("br label %{loop_label}"));
    cg.start_block(&loop_label);
    crate::arc::push_frame(cg, crate::arc::FrameKind::Scope);
    let loop_frame_depth = cg.arc.frame_depth();
    for (p, slot) in parameters.iter().zip(&param_slots) {
        let loaded = cg.emit_reg(format!("load i64, i64* {slot}"));
        cg.bind(p.name.clone(), Value::new(loaded, LType::I64));
    }
    if crate::effects::fn_needs_deadline_poll(cg, name) {
        crate::effects::emit_deadline_poll(cg);
    }
    let ctx = LoopCtx {
        name,
        arity: parameters.len(),
        loop_label,
        loop_frame_depth,
        acc_slot,
        param_slots,
    };
    emit_tco_expr(cg, &ctx, body)?;
    crate::arc::leave_scope_preserving(cg, None, true);
    let emit_name = crate::effects::callee_symbol(cg, name);
    cg.finish_function("i64", &emit_name, llvm_params);
    if emit_name != name {
        crate::effects::emit_library_wrapper(cg, "i64", name, llvm_params);
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
