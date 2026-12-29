//! Local-exit lowering for `try e` and `try { body } finally { cleanup }`.
//! When the operand raises `Arith` only through in-function operations, every
//! arithmetic guard branches directly to one local fault block with no handler
//! frame, no coroutine and no runtime lookup [ARITH-CHECKED] [ERR-MODEL-SEVEN].

#[path = "local_try_check.rs"]
mod check;
pub(super) use check::{body_has_outer_control, can_lower_locally};

use crate::arc::FrameKind;
use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value, RESULT_STRUCT};
use osprey_ast::Expr;
use std::ops::Range;

/// One edge reaching a local `try` fault block: a compile-time `ArithKind`
/// constructor name from an inline check, or a runtime `i64` fault tag
/// (`1=Overflow, 2=DivideByZero, 3=RemainderByZero`) from a `SwiftError` or
/// `ArithTag` callee.
#[derive(Clone)]
pub(crate) enum LocalFault {
    Static(&'static str),
    Tag(String),
}

/// Active local-exit `try` region inside the current LLVM function.
pub(crate) struct LocalTryTarget {
    fault_label: String,
    edges: Vec<(String, LocalFault)>,
    /// The first owner slot filled inside, which the fault block releases.
    first_slot: usize,
}

impl LocalTryTarget {
    fn new(fault_label: &str, first_slot: usize) -> Self {
        LocalTryTarget {
            fault_label: fault_label.to_owned(),
            edges: Vec::new(),
            first_slot,
        }
    }
}

/// The first owner slot that the innermost local `try` releases.
pub(crate) fn first_slot_of_try(cg: &Codegen) -> usize {
    cg.local_try.as_ref().map_or(0, |target| target.first_slot)
}

struct FaultExit<'a> {
    label: &'a str,
    edges: &'a [(String, LocalFault)],
    slots: Range<usize>,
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
            local.edges.push((trace_pred, LocalFault::Static(kind)));
        }
        cg.emit(format!("br label %{fault_label}"));
    } else {
        if let Some(local) = cg.local_try.as_mut() {
            local.edges.push((pred, LocalFault::Static(kind)));
        }
        cg.emit(format!(
            "br i1 {bad}, label %{fault_label}, label %{healthy}{prof}"
        ));
    }
    cg.start_block(&healthy);
    Ok(true)
}

/// Branch directly to the active local `try` fault block with a runtime
/// `SwiftError` / `ArithTag` tag (`1..=3`), avoiding `%__ctx` completely.
pub(super) fn try_branch_local_tag(cg: &mut Codegen, tag: &str) -> bool {
    let Some(fault_label) = cg.local_try.as_ref().map(|l| l.fault_label.clone()) else {
        return false;
    };
    if cg.abort_mod.has_timed_spawn {
        let deadline = cg.emit_reg(format!("icmp eq i64 {tag}, 4"));
        super::deadline::branch_to_deadline_abort(cg, &deadline);
    }
    let pred = cg.cur_block().to_owned();
    if let Some(local) = cg.local_try.as_mut() {
        local.edges.push((pred, LocalFault::Tag(tag.to_owned())));
    }
    cg.emit(format!("br label %{fault_label}"));
    true
}

/// Result of evaluating a local `try` body before wrapping or fusing into a match.
pub(crate) struct LocalTryRun {
    pub(crate) value: Value,
    pub(crate) fault_label: String,
    pub(crate) edges: Vec<(String, LocalFault)>,
    /// The owner slots `body` filled: the fault exit releases them.
    pub(crate) slots: Range<usize>,
}

/// Evaluate `body` under a fresh `LocalTryTarget` and inner ARC scope frame.
pub(crate) fn run_local_try_body(cg: &mut Codegen, body: &Expr) -> Result<LocalTryRun> {
    let fault_label = cg.fresh_label();
    crate::arc::push_frame(cg, FrameKind::Scope);
    let first_slot = cg.arc_slot_count;
    let saved = cg
        .local_try
        .replace(LocalTryTarget::new(&fault_label, first_slot));
    let value = crate::expr::gen_body(cg, body);
    let local = cg.local_try.take();
    cg.local_try = saved;
    let value = value?;
    let slots = crate::arc::seal_slots(cg, first_slot);
    let edges = local.map_or_else(Vec::new, |target| target.edges);
    Ok(LocalTryRun {
        value,
        fault_label,
        edges,
        slots,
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
        slots: run.slots,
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
    crate::arc::release_slot_range(cg, exit.slots.clone());
    crate::arc::push_frame(cg, FrameKind::Statement);
    let fault = crate::aggregate::arith_fault_with_kind(cg, kind_operand)?;
    let err = crate::result::make_error(cg, fault)?;
    crate::arc::detach_entry(cg, &err.operand);
    crate::arc::pop_frame(cg);
    Ok(Value::result(err.operand, inner))
}

pub(super) fn merge_fault_kind(cg: &mut Codegen, edges: &[(String, LocalFault)]) -> Result<String> {
    if edges
        .iter()
        .all(|(_, src)| matches!(src, LocalFault::Static(_)))
    {
        return merge_static_fault_kind(cg, edges);
    }
    let tag = merge_dynamic_fault_tag(cg, edges);
    let op = cg.emit_reg(format!("sub i64 {tag}, 1"));
    super::arith_kind_from_tag(cg, &op)
}

fn merge_static_fault_kind(cg: &mut Codegen, edges: &[(String, LocalFault)]) -> Result<String> {
    let Some((_, LocalFault::Static(first))) = edges.first() else {
        return crate::aggregate::arith_kind_singleton(cg, osprey_types::names::ARITH_OVERFLOW);
    };
    if edges
        .iter()
        .all(|(_, src)| matches!(src, LocalFault::Static(k) if k == first))
    {
        return crate::aggregate::arith_kind_singleton(cg, first);
    }
    let mut pairs = Vec::with_capacity(edges.len());
    for (pred, src) in edges {
        let LocalFault::Static(kind) = src else {
            continue;
        };
        let singleton = crate::aggregate::arith_kind_singleton(cg, kind)?;
        pairs.push(format!("[ {singleton}, %{pred} ]"));
    }
    let joined = cg.emit_reg(format!("phi i8* {}", pairs.join(", ")));
    cg.mark_rodata(&joined);
    Ok(joined)
}

fn merge_dynamic_fault_tag(cg: &mut Codegen, edges: &[(String, LocalFault)]) -> String {
    if let [(_, src)] = edges {
        return fault_tag_operand(src);
    }
    let pairs: Vec<String> = edges
        .iter()
        .map(|(pred, src)| format!("[ {}, %{pred} ]", fault_tag_operand(src)))
        .collect();
    cg.emit_reg(format!("phi i64 {}", pairs.join(", ")))
}

fn fault_tag_operand(src: &LocalFault) -> String {
    match src {
        LocalFault::Tag(tag) => tag.clone(),
        LocalFault::Static(kind) if *kind == osprey_types::names::ARITH_DIVIDE_BY_ZERO => {
            String::from("2")
        }
        LocalFault::Static(kind) if *kind == osprey_types::names::ARITH_REMAINDER_BY_ZERO => {
            String::from("3")
        }
        LocalFault::Static(_) => String::from("1"),
    }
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
