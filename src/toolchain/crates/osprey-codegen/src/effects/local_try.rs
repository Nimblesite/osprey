//! Local-exit lowering for `try e` and `try { body } finally { cleanup }`.
//! When the operand raises `Arith` only through in-function operations, every
//! arithmetic guard branches directly to one local fault block with no handler
//! frame, no coroutine and no runtime lookup [ARITH-CHECKED] [ERR-MODEL-SEVEN].

use crate::arc::FrameKind;
use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value, RESULT_STRUCT};
use osprey_ast::{AstNode, Expr, Stmt};

/// Active local-exit `try` region inside the current LLVM function.
pub(crate) struct LocalTryTarget {
    fault_label: String,
    edges: Vec<(String, &'static str)>,
}

struct FaultExit<'a> {
    label: &'a str,
    edges: &'a [(String, &'static str)],
    slot_start: usize,
    slot_end: usize,
}

/// Map a sealed `Arith` operation name to its `ArithKind` constructor name.
pub(crate) fn arith_kind_name(operation: &str) -> Result<&'static str> {
    match operation {
        "overflow" => Ok(osprey_types::names::ARITH_OVERFLOW),
        "divideByZero" => Ok(osprey_types::names::ARITH_DIVIDE_BY_ZERO),
        "remainderByZero" => Ok(osprey_types::names::ARITH_REMAINDER_BY_ZERO),
        _ => Err(CodegenError::invalid("unknown arithmetic fault")),
    }
}

/// Branch directly to the active local `try` fault block when inside one.
pub(crate) fn try_branch_local_fault(cg: &mut Codegen, bad: &str, operation: &str) -> Result<bool> {
    if cg.local_try.is_none() {
        return Ok(false);
    }
    let kind = arith_kind_name(operation)?;
    let pred = cg.cur_block().to_owned();
    let Some(fault_label) = cg.local_try.as_ref().map(|l| l.fault_label.clone()) else {
        return Ok(false);
    };
    let tracing = cg.abort_mod.arith_trace_file.is_some();
    let healthy = cg.fresh_label();
    let prof = cg.cold_branch_suffix();
    if tracing {
        let trace_bb = cg.fresh_label();
        cg.emit(format!(
            "br i1 {bad}, label %{trace_bb}, label %{healthy}{prof}"
        ));
        cg.start_block(&trace_bb);
        super::record_arith_trace_site(cg, operation);
        let trace_pred = cg.cur_block().to_owned();
        if let Some(local) = cg.local_try.as_mut() {
            local.edges.push((trace_pred, kind));
        }
        cg.emit(format!("br label %{fault_label}"));
    } else {
        if let Some(local) = cg.local_try.as_mut() {
            local.edges.push((pred, kind));
        }
        cg.emit(format!(
            "br i1 {bad}, label %{fault_label}, label %{healthy}{prof}"
        ));
    }
    cg.start_block(&healthy);
    Ok(true)
}

/// Whether `body` can transfer control to an enclosing handler outside `try`
/// or block/diverge (so an outer or deadline abort could bypass `try`).
pub(super) fn body_has_outer_control(cg: &Codegen, body: &Expr) -> bool {
    let mut shadowed = std::collections::HashSet::new();
    expr_reaches(cg, body, false, &mut shadowed, |req| {
        req.operations
            .iter()
            .any(|op| !op.starts_with(osprey_ast::ARITH_EFFECT))
    })
}

/// Whether a sealed `Arith` handler can lower with direct local exits.
pub(super) fn can_lower_locally(cg: &Codegen, effect: &str, body: &Expr, instance: &str) -> bool {
    let mut shadowed = std::collections::HashSet::new();
    effect == osprey_ast::ARITH_EFFECT
        && instance == super::scope::DEFAULT_INSTANCE
        && !expr_reaches(cg, body, true, &mut shadowed, |req| {
            req.operations
                .iter()
                .any(|op| op.starts_with(osprey_ast::ARITH_EFFECT))
        })
}

/// Result of evaluating a local `try` body before wrapping or fusing into a match.
pub(crate) struct LocalTryRun {
    pub(crate) value: Value,
    pub(crate) fault_label: String,
    pub(crate) edges: Vec<(String, &'static str)>,
    pub(crate) slot_start: usize,
    pub(crate) slot_end: usize,
}

/// Evaluate `body` under a fresh `LocalTryTarget` and inner ARC scope frame.
pub(crate) fn run_local_try_body(cg: &mut Codegen, body: &Expr) -> Result<LocalTryRun> {
    let fault_label = cg.fresh_label();
    crate::arc::push_frame(cg, FrameKind::Scope);
    let slot_start = cg.arc_slot_count;
    let saved = cg.local_try.replace(LocalTryTarget {
        fault_label: fault_label.clone(),
        edges: Vec::new(),
    });
    let value = crate::expr::gen_body(cg, body);
    let local = cg.local_try.take();
    cg.local_try = saved;
    let value = value?;
    let slot_end = cg.arc_slot_count;
    let edges = local.map_or_else(Vec::new, |target| target.edges);
    Ok(LocalTryRun {
        value,
        fault_label,
        edges,
        slot_start,
        slot_end,
    })
}

/// Lower `try { body }` directly in the enclosing function with one fault block.
pub(super) fn gen_local_try(
    cg: &mut Codegen,
    body: &Expr,
    site_ops: &osprey_types::HandlerSite,
) -> Result<Value> {
    let outer_mark = crate::arc::frame_mark(cg);
    crate::arc::open_conditional(cg, outer_mark);
    let run = run_local_try_body(cg, body)?;
    let exit = FaultExit {
        label: &run.fault_label,
        edges: &run.edges,
        slot_start: run.slot_start,
        slot_end: run.slot_end,
    };
    finish_local_try(cg, run.value, site_ops, &exit)
}

fn finish_local_try(
    cg: &mut Codegen,
    value: Value,
    site_ops: &osprey_types::HandlerSite,
    exit: &FaultExit<'_>,
) -> Result<Value> {
    let inner = resolved_inner(&value, site_ops);
    if value.is_never() {
        return finish_never_body(cg, site_ops, inner, exit);
    }
    let value = crate::listlit::escaping(cg, value);
    let ok = crate::result::make_ok(cg, value, inner)?;
    crate::arc::detach_entry(cg, &ok.operand);
    crate::arc::pop_frame(cg);
    if exit.edges.is_empty() {
        return Ok(finish_total_body(cg, ok, site_ops));
    }
    join_ok_and_fault(cg, ok, site_ops, inner, exit)
}

fn finish_total_body(
    cg: &mut Codegen,
    mut ok: Value,
    site_ops: &osprey_types::HandlerSite,
) -> Value {
    crate::arc::close_conditional(cg);
    attach_answer_type(&mut ok, site_ops);
    crate::arc::own(cg, &ok);
    ok
}

fn finish_never_body(
    cg: &mut Codegen,
    site_ops: &osprey_types::HandlerSite,
    inner: LType,
    exit: &FaultExit<'_>,
) -> Result<Value> {
    crate::arc::pop_frame(cg);
    if exit.edges.is_empty() {
        crate::arc::close_conditional(cg);
        cg.emit("unreachable");
        let dead = cg.fresh_label();
        cg.start_block(&dead);
        return Ok(Value::never());
    }
    cg.emit("unreachable");
    cg.start_block(exit.label);
    let mut err = emit_fault_result(cg, exit, inner)?;
    crate::arc::close_conditional(cg);
    attach_answer_type(&mut err, site_ops);
    crate::arc::own(cg, &err);
    Ok(err)
}

fn join_ok_and_fault(
    cg: &mut Codegen,
    ok: Value,
    site_ops: &osprey_types::HandlerSite,
    inner: LType,
    exit: &FaultExit<'_>,
) -> Result<Value> {
    let done = cg.fresh_label();
    let from_ok = cg.snapshot_to(&done);
    cg.start_block(exit.label);
    let err = emit_fault_result(cg, exit, inner)?;
    let from_err = cg.snapshot_to(&done);
    cg.start_block(&done);
    crate::arc::close_conditional(cg);
    let joined = cg.emit_reg(format!(
        "phi {RESULT_STRUCT}* [ {}, %{from_ok} ], [ {}, %{from_err} ]",
        ok.operand, err.operand
    ));
    let mut out = Value::result(joined, inner).with_payload_owner(ok.payload_owner);
    out.result_payload_type = ok.result_payload_type;
    attach_answer_type(&mut out, site_ops);
    crate::arc::own(cg, &out);
    Ok(out)
}

fn emit_fault_result(cg: &mut Codegen, exit: &FaultExit<'_>, inner: LType) -> Result<Value> {
    let kind_operand = merge_fault_kind(cg, exit.edges)?;
    crate::arc::release_slot_range(cg, exit.slot_start, exit.slot_end);
    crate::arc::push_frame(cg, FrameKind::Statement);
    let fault = crate::aggregate::arith_fault_with_kind(cg, kind_operand)?;
    let err = crate::result::make_error(cg, fault)?;
    crate::arc::detach_entry(cg, &err.operand);
    crate::arc::pop_frame(cg);
    Ok(Value::result(err.operand, inner))
}

pub(super) fn merge_fault_kind(
    cg: &mut Codegen,
    edges: &[(String, &'static str)],
) -> Result<String> {
    let Some((_, first)) = edges.first() else {
        return crate::aggregate::arith_kind_singleton(cg, osprey_types::names::ARITH_OVERFLOW);
    };
    if edges.iter().all(|(_, kind)| kind == first) {
        return crate::aggregate::arith_kind_singleton(cg, first);
    }
    let mut pairs = Vec::with_capacity(edges.len());
    for (pred, kind) in edges {
        let singleton = crate::aggregate::arith_kind_singleton(cg, kind)?;
        pairs.push(format!("[ {singleton}, %{pred} ]"));
    }
    let joined = cg.emit_reg(format!("phi i8* {}", pairs.join(", ")));
    cg.mark_rodata(&joined);
    Ok(joined)
}

pub(super) fn resolved_inner(value: &Value, site_ops: &osprey_types::HandlerSite) -> LType {
    if value.result_inner.is_some() {
        return LType::Ptr;
    }
    if !value.is_never() {
        return value.ty;
    }
    site_ops
        .answer
        .as_ref()
        .and_then(crate::types::result_inner)
        .unwrap_or(LType::I64)
}

pub(super) fn attach_answer_type(value: &mut Value, site_ops: &osprey_types::HandlerSite) {
    if let Some(checked) = site_ops
        .answer
        .as_ref()
        .filter(|ty| ty.is_named(osprey_types::names::RESULT))
    {
        value.inferred_type = Some(checked.clone());
    }
}

fn expr_reaches(
    cg: &Codegen,
    expr: &Expr,
    local_arith_mode: bool,
    shadowed: &mut std::collections::HashSet<String>,
    needs_effect: fn(&osprey_types::EffectRequirements) -> bool,
) -> bool {
    match expr {
        Expr::Lambda { .. } => false,
        Expr::Block {
            statements, value, ..
        } => {
            let mut inner = shadowed.clone();
            for stmt in statements {
                if stmt_reaches(cg, stmt, local_arith_mode, &mut inner, needs_effect) {
                    return true;
                }
            }
            value
                .as_deref()
                .is_some_and(|v| expr_reaches(cg, v, local_arith_mode, &mut inner, needs_effect))
        }
        Expr::Spawn { deadline, .. } => deadline.as_deref().is_some_and(|budget| {
            expr_reaches(cg, budget, local_arith_mode, shadowed, needs_effect)
        }),
        Expr::Handler {
            effect,
            return_clause,
            finally,
            ..
        } if local_arith_mode
            && osprey_ast::effect_name::base(effect) == osprey_ast::ARITH_EFFECT =>
        {
            return_clause.as_deref().is_some_and(|clause| {
                expr_reaches(cg, clause, local_arith_mode, shadowed, needs_effect)
            }) || finally.as_deref().is_some_and(|clause| {
                expr_reaches(cg, clause, local_arith_mode, shadowed, needs_effect)
            })
        }
        Expr::Handler { .. } if local_arith_mode => true,
        Expr::Await(_) | Expr::Send { .. } | Expr::Recv(_) | Expr::Select { .. }
            if !local_arith_mode =>
        {
            true
        }
        Expr::Perform { .. } | Expr::MethodCall { .. } | Expr::Resume(_) => true,
        Expr::Mask { effect, body, .. } => {
            (local_arith_mode && osprey_ast::effect_name::base(effect) == osprey_ast::ARITH_EFFECT)
                || expr_reaches(cg, body, local_arith_mode, shadowed, needs_effect)
        }
        Expr::Pipe { left, right } => {
            expr_reaches(cg, left, local_arith_mode, shadowed, needs_effect)
                || expr_reaches(cg, right, local_arith_mode, shadowed, needs_effect)
                || (!matches!(right.as_ref(), Expr::Call { .. })
                    && call_reaches(cg, right, shadowed, needs_effect))
        }
        Expr::Match { value, arms } => {
            expr_reaches(cg, value, local_arith_mode, shadowed, needs_effect)
                || arms.iter().any(|arm| {
                    let mut inner = shadowed.clone();
                    inner.extend(osprey_ast::freevars::pattern_bindings(&arm.pattern));
                    expr_reaches(cg, &arm.body, local_arith_mode, &mut inner, needs_effect)
                })
        }
        Expr::Call {
            function,
            arguments,
            named_arguments,
            ..
        } => {
            call_reaches(cg, function, shadowed, needs_effect)
                || arguments
                    .iter()
                    .any(|arg| expr_reaches(cg, arg, local_arith_mode, shadowed, needs_effect))
                || named_arguments.iter().any(|arg| {
                    expr_reaches(cg, &arg.value, local_arith_mode, shadowed, needs_effect)
                })
        }
        _ => child_exprs_match(expr, |child| {
            expr_reaches(cg, child, local_arith_mode, shadowed, needs_effect)
        }),
    }
}

fn stmt_reaches(
    cg: &Codegen,
    stmt: &Stmt,
    local_arith_mode: bool,
    shadowed: &mut std::collections::HashSet<String>,
    needs_effect: fn(&osprey_types::EffectRequirements) -> bool,
) -> bool {
    match stmt {
        Stmt::Let { name, value, .. } => {
            let bad = expr_reaches(cg, value, local_arith_mode, shadowed, needs_effect);
            let _ = shadowed.insert(name.clone());
            bad
        }
        Stmt::Assignment { value, .. } | Stmt::Expr { value, .. } => {
            expr_reaches(cg, value, local_arith_mode, shadowed, needs_effect)
        }
        Stmt::Function { name, .. } => {
            let _ = shadowed.insert(name.clone());
            false
        }
        _ => false,
    }
}

fn unwrap_callee(mut expr: &Expr) -> &Expr {
    loop {
        match expr {
            Expr::Block {
                statements,
                value: Some(inner),
                ..
            } if statements.is_empty() => expr = inner,
            Expr::TypeApply { function, .. } => expr = function,
            _ => return expr,
        }
    }
}

fn call_reaches(
    cg: &Codegen,
    function: &Expr,
    shadowed: &std::collections::HashSet<String>,
    needs_effect: fn(&osprey_types::EffectRequirements) -> bool,
) -> bool {
    let Expr::Identifier(name) = unwrap_callee(function) else {
        return true;
    };
    if shadowed.contains(name) || cg.lookup(name).is_some() {
        return true;
    }
    if cg.prog.ctors.contains_key(name) || is_unshadowed_pure_builtin(cg, name) {
        return false;
    }
    !cg.prog.function_effects.get(name).is_some_and(|req| {
        !req.unresolved_callbacks && !req.unresolved_instances && !needs_effect(req)
    })
}

fn is_unshadowed_pure_builtin(cg: &Codegen, name: &str) -> bool {
    is_inline_or_pure_builtin(name)
        && !cg.fn_params.contains_key(name)
        && !cg.fn_defs.contains_key(name)
        && cg.lookup(name).is_none()
}

fn child_exprs_match(expr: &Expr, mut check: impl FnMut(&Expr) -> bool) -> bool {
    let mut found = false;
    AstNode::Expression(expr).for_each_child(|child| {
        if found {
            return;
        }
        found = match child {
            AstNode::Expression(sub) => check(sub),
            AstNode::Statement(stmt) => stmt_matches(stmt, &mut check),
        };
    });
    found
}

fn stmt_matches(stmt: &Stmt, check: &mut impl FnMut(&Expr) -> bool) -> bool {
    match stmt {
        Stmt::Let { value, .. } | Stmt::Assignment { value, .. } | Stmt::Expr { value, .. } => {
            check(value)
        }
        _ => false,
    }
}

fn is_inline_or_pure_builtin(name: &str) -> bool {
    matches!(
        name,
        "intDiv"
            | "abs"
            | "wrapAdd"
            | "wrapSub"
            | "wrapMul"
            | "satAdd"
            | "satSub"
            | "satMul"
            | "checkedAdd"
            | "checkedSub"
            | "checkedMul"
            | "toInt"
            | "toInt8"
            | "toInt16"
            | "toInt32"
            | "toUint8"
            | "toUint16"
            | "toUint32"
            | "toFloat"
            | "toFloat32"
            | "toFloat16"
            | "floatToInt"
            | "floatBits"
            | "floatFromBits"
            | "float32Bits"
            | "float32FromBits"
            | "float16Bits"
            | "float16FromBits"
            | "bitAnd"
            | "bitOr"
            | "bitXor"
            | "bitNot"
            | "shiftLeft"
            | "shiftRight"
            | "shiftRightLogical"
            | "min"
            | "max"
            | "sqrt"
            | "pow"
            | "floor"
            | "ceil"
            | "round"
            | "sin"
            | "cos"
            | "tan"
            | "exp"
            | "ln"
            | "tanh"
            | "print"
            | "toString"
            | "length"
            | "listLength"
            | "listGet"
            | "mapGet"
            | "structuralEquals"
            | "expect"
            | "expectTrue"
            | "expectError"
            | "check"
            | "checkAll"
    )
}
