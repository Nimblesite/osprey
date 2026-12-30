//! General self-tail-call loop lowering (#507).
//!
//! Converts any self-tail-recursive function (any parameter/return types,
//! including managed lists/strings/records/Results) into an explicit loop
//! inside the function with per-iteration ARC frames and invariant-parameter
//! elision, so tail recursion executes in O(1) native stack under GC, ARC,
//! ownership, debug (`-O0`), and wasm32. [GC-ARC-PERCEUS]

use super::scan::{callee_ident, match_call_args, scan_self_tail};
use super::unwrap_block;
use crate::builder::{Codegen, ParamSig};
use crate::error::Result;
use crate::expr::gen_expr;
use crate::llty::{LType, Value};
use osprey_ast::{Expr, NamedArgument, Parameter};

/// Active self-tail-loop state attached to [`Codegen`] while lowering a
/// self-tail-recursive function body.
#[derive(Default)]
pub(crate) struct TailState {
    pub(crate) active: Option<SelfTailLoop>,
    pub(crate) position: bool,
    pub(crate) arm_position: bool,
    pub(crate) jumped: bool,
    pub(crate) owned_inserts: super::accumulator::OwnedInserts,
    pub(crate) append_fold: Option<super::accumulator::AppendFold>,
    pub(crate) deferred_cursors: Vec<super::accumulator::write_cursor::WriteCursor>,
    pub(crate) fast_span: Option<super::fast_span::ActiveFastSpan>,
}

impl TailState {
    pub(crate) fn is_append_fold_acc(&self, operand: &str) -> bool {
        self.append_fold
            .as_ref()
            .is_some_and(|af| af.acc_operand.as_deref() == Some(operand))
    }

    pub(crate) fn fast_read(&self, list_operand: &str, index: &str) -> Option<(String, String)> {
        let span = self.fast_span.as_ref().filter(|s| s.idx_operand == index)?;
        span.reads
            .iter()
            .find(|r| r.list_operand == list_operand)
            .map(|r| (r.slots.clone(), r.from.clone()))
    }

    pub(crate) fn fast_write_slots(&self, owner_slot: &str) -> Option<String> {
        let span = self.fast_span.as_ref()?;
        span.writes
            .iter()
            .find(|w| w.owner_slot == owner_slot)
            .map(|w| w.slots.clone())
    }
}

/// Scalar write-cursor candidate eligible for bounded reservation in `fast_pre`.
#[derive(Clone)]
pub(super) struct WriteCandidate {
    pub(super) acc_slot: String,
    pub(super) made: String,
    pub(super) cur: super::accumulator::write_cursor::WriteCursor,
}

/// Prepared self-TCO state shared between standard and fast-span lowering.
pub(super) struct PreparedSelfTco {
    pub(super) name: String,
    pub(super) param_names: Vec<String>,
    pub(super) varying: Vec<VaryingParam>,
    pub(super) invariants: Vec<(usize, String)>,
    pub(super) wasm_remainder: Option<String>,
    pub(super) write_candidates: Vec<WriteCandidate>,
    pub(super) non_tail_self_ref: bool,
}

/// Result of attempting self-tail-call lowering for a function body.
pub(crate) enum SelfTcoOutcome<R> {
    NotTco,
    Standard,
    FastSpan(Option<R>),
}

/// One varying parameter slot allocated in the function entry block.
#[derive(Clone)]
pub(crate) struct VaryingParam {
    pub(crate) index: usize,
    pub(crate) name: String,
    pub(crate) slot: String,
    pub(crate) sig: ParamSig,
    pub(crate) owner: Option<String>,
    pub(crate) inferred_type: Option<osprey_types::Type>,
    pub(crate) managed: bool,
    /// Parameter is a non-escaping borrower updated only with itself or a
    /// stack-allocated list view over itself: needs no retain/release in the loop.
    pub(crate) borrowed_view: bool,
}

/// Metadata for the currently lowered self-tail loop.
#[derive(Clone)]
pub(crate) struct SelfTailLoop {
    pub(crate) name: String,
    pub(crate) param_names: Vec<String>,
    pub(crate) loop_label: String,
    pub(crate) loop_frame_depth: usize,
    pub(crate) varying: Vec<VaryingParam>,
    pub(crate) invariants: Vec<(usize, String)>,
    pub(crate) wasm_remainder: Option<String>,
    pub(crate) non_tail_self_ref: bool,
}

impl SelfTailLoop {
    /// Whether `name` is a borrowed-view varying parameter of this loop.
    pub(crate) fn is_borrowed_view(&self, name: &str) -> bool {
        self.varying
            .iter()
            .any(|vp| vp.borrowed_view && vp.name == name)
    }
}

/// Inputs to self-tail-call lowering for a function body.
pub(crate) struct SelfTcoInput<'a> {
    pub(crate) name: &'a str,
    pub(crate) parameters: &'a [Parameter],
    pub(crate) body: &'a Expr,
    pub(crate) param_sig: &'a [(ParamSig, Option<String>)],
    pub(crate) llvm_params: &'a [(LType, String)],
}

/// Prepare self-tail-call lowering, emitting a counted flat-span fast loop +
/// slow fallback when eligible or opening a standard self-tail loop otherwise.
pub(crate) fn try_lower_self_tco<R>(
    cg: &mut Codegen,
    input: &SelfTcoInput<'_>,
    mut lower_expr: impl FnMut(&mut Codegen, &Expr) -> Result<Value>,
    mut emit_exit: impl FnMut(&mut Codegen, Value) -> Result<R>,
) -> Result<SelfTcoOutcome<R>> {
    let Some(prep) = prepare_self_tco(cg, input) else {
        return Ok(SelfTcoOutcome::NotTco);
    };
    if let Some(plan) = super::fast_span::plan(
        cg,
        &prep,
        input.parameters,
        input.body,
        input.param_sig,
        input.llvm_params,
    ) {
        let ret = super::fast_span::emit(
            cg,
            &prep,
            &plan,
            input.body,
            &mut lower_expr,
            &mut emit_exit,
        )?;
        return Ok(SelfTcoOutcome::FastSpan(ret));
    }
    drop(enter_loop_header(cg, prep));
    Ok(SelfTcoOutcome::Standard)
}

fn prepare_self_tco(cg: &mut Codegen, input: &SelfTcoInput<'_>) -> Option<PreparedSelfTco> {
    let SelfTcoInput {
        name,
        parameters,
        body,
        param_sig,
        llvm_params,
    } = *input;
    if parameters.is_empty() || !cg.cell_vars.is_empty() || matches!(body, Expr::Lambda { .. }) {
        return None;
    }
    let param_names: Vec<String> = parameters.iter().map(|p| p.name.clone()).collect();
    let super::scan::SelfTailScan {
        varying: mut is_varying,
        view_only,
        non_tail_self_ref,
    } = scan_self_tail(cg, name, &param_names, body)?;
    move_derived(cg, name, param_sig, &param_names, body, &mut is_varying);
    if takes_list_literal(param_sig, &is_varying) {
        return None;
    }
    let borrowed_views: Vec<bool> = param_sig
        .iter()
        .zip(&is_varying)
        .zip(&view_only)
        .enumerate()
        .map(|(i, (((pty, _), &varies), &only_view))| {
            varies
                && only_view
                && pty.ty.is_managed_ptr()
                && !crate::arc::owns_parameter(cg, name, i)
                && crate::arc::is_non_escaping_param(cg, name, i)
        })
        .collect();
    if !ownership_allows_varying(cg, name, param_sig, &is_varying, &borrowed_views) {
        return None;
    }
    let invariants = record_invariants(cg, parameters, &is_varying)?;
    let wasm_remainder = super::remainder::prepare(cg, name, &param_names, body);
    let varying = allocate_varying_slots(
        cg,
        parameters,
        param_sig,
        llvm_params,
        &is_varying,
        &borrowed_views,
    );
    let mut write_candidates = Vec::new();
    for slot in varying.iter().filter(|vp| vp.managed && !vp.borrowed_view) {
        if let Some((made, cur)) =
            super::accumulator::own_parameter(cg, name, parameters, slot.index, body)
            && super::fast_span::is_scalar_list_slot(slot)
        {
            write_candidates.push(WriteCandidate {
                acc_slot: slot.slot.clone(),
                made,
                cur,
            });
        }
    }
    Some(PreparedSelfTco {
        name: name.to_owned(),
        param_names,
        varying,
        invariants,
        wasm_remainder,
        write_candidates,
        non_tail_self_ref,
    })
}

/// Move an owned parameter that every round passes on as it is, when a later
/// round makes a new version of it [GC-ARC-PERCEUS]: see
/// [`crate::arc::only_derived_from`].
fn move_derived(
    cg: &Codegen,
    name: &str,
    param_sig: &[(ParamSig, Option<String>)],
    param_names: &[String],
    body: &Expr,
    is_varying: &mut [bool],
) {
    for (index, varies) in is_varying.iter_mut().enumerate() {
        let managed = param_sig
            .get(index)
            .is_some_and(|(sig, _)| sig.ty.is_managed_ptr());
        *varies = *varies
            || managed
                && crate::arc::owns_parameter(cg, name, index)
                && param_names
                    .get(index)
                    .is_some_and(|param| crate::arc::only_derived_from(body, param));
    }
}

fn record_invariants(
    cg: &Codegen,
    parameters: &[Parameter],
    is_varying: &[bool],
) -> Option<Vec<(usize, String)>> {
    let mut invariants = Vec::new();
    for (i, (p, &varies)) in parameters.iter().zip(is_varying).enumerate() {
        if !varies {
            invariants.push((i, cg.lookup(&p.name)?.operand));
        }
    }
    Some(invariants)
}

/// An instantiation whose varying parameter is a flat list literal cannot loop:
/// the tail call passes a runtime list, which selects the list instantiation.
fn takes_list_literal(param_sig: &[(ParamSig, Option<String>)], is_varying: &[bool]) -> bool {
    param_sig
        .iter()
        .zip(is_varying)
        .any(|((_, owner), &varies)| varies && crate::listlit::is_lit_owner(owner.as_deref()))
}

fn ownership_allows_varying(
    cg: &Codegen,
    name: &str,
    param_sig: &[(ParamSig, Option<String>)],
    is_varying: &[bool],
    borrowed_views: &[bool],
) -> bool {
    if !cg.ownership.on {
        return true;
    }
    param_sig
        .iter()
        .zip(is_varying)
        .zip(borrowed_views)
        .enumerate()
        .all(|(i, (((pty, _), &varies), &borrowed_view))| {
            !varies
                || !pty.ty.is_managed_ptr()
                || borrowed_view
                || crate::arc::owns_parameter(cg, name, i)
        })
}

fn enter_loop_header(cg: &mut Codegen, prep: PreparedSelfTco) -> SelfTailLoop {
    let loop_label = cg.fresh_label();
    cg.emit(format!("br label %{loop_label}"));
    cg.enter_loop(&loop_label);
    cg.start_block(&loop_label);
    crate::arc::push_frame(cg, crate::arc::FrameKind::Scope);
    let loop_frame_depth = cg.arc.frame_depth();
    drop(load_varying_params(cg, &prep.varying));
    if crate::effects::fn_needs_deadline_poll(cg, &prep.name) {
        crate::effects::emit_deadline_poll(cg);
    }
    let state = SelfTailLoop {
        name: prep.name,
        param_names: prep.param_names,
        loop_label,
        loop_frame_depth,
        varying: prep.varying,
        invariants: prep.invariants,
        wasm_remainder: prep.wasm_remainder,
        non_tail_self_ref: prep.non_tail_self_ref,
    };
    cg.tail = TailState {
        active: Some(state.clone()),
        position: true,
        arm_position: false,
        jumped: false,
        owned_inserts: std::mem::take(&mut cg.tail.owned_inserts),
        append_fold: None,
        deferred_cursors: std::mem::take(&mut cg.tail.deferred_cursors),
        fast_span: None,
    };
    state
}

fn allocate_varying_slots(
    cg: &mut Codegen,
    parameters: &[Parameter],
    param_sig: &[(ParamSig, Option<String>)],
    llvm_params: &[(LType, String)],
    is_varying: &[bool],
    borrowed_views: &[bool],
) -> Vec<VaryingParam> {
    parameters
        .iter()
        .zip(param_sig)
        .zip(llvm_params)
        .zip(is_varying.iter().zip(borrowed_views))
        .enumerate()
        .filter(|(_, (_, (varies, _)))| **varies)
        .map(
            |(i, (((p, (pty, owner)), (_, reg)), (_, &borrowed_view)))| {
                make_varying_slot(cg, i, p, pty, owner.as_ref(), reg, borrowed_view)
            },
        )
        .collect()
}

fn make_varying_slot(
    cg: &mut Codegen,
    index: usize,
    p: &Parameter,
    pty: &ParamSig,
    owner: Option<&String>,
    reg: &str,
    borrowed_view: bool,
) -> VaryingParam {
    let managed = pty.ty.is_managed_ptr();
    let ty_str = pty.ty.as_str();
    let slot = cg.hoist_slot(ty_str);
    let incoming = format!("%{reg}");
    if managed && !borrowed_view {
        cg.emit(format!("store {ty_str} null, {ty_str}* {slot}"));
        cg.abort.tco_owned_slots.push(slot.clone());
        if !crate::arc::take_parameter_entry(cg, &p.name) {
            crate::arc::retain_operand(cg, &incoming);
        }
    }
    cg.emit(format!("store {ty_str} {incoming}, {ty_str}* {slot}"));
    let inferred_type = pty.inferred_type.clone().or_else(|| {
        cg.prog
            .param_types(&cg.ownership.function)
            .and_then(|types| types.get(index))
            .cloned()
    });
    VaryingParam {
        index,
        name: p.name.clone(),
        slot,
        sig: pty.clone(),
        owner: owner.cloned(),
        inferred_type,
        managed,
        borrowed_view,
    }
}

pub(super) fn load_varying_params(
    cg: &mut Codegen,
    varying: &[VaryingParam],
) -> Vec<(usize, String, Value)> {
    let mut loaded_vals = Vec::with_capacity(varying.len());
    for vp in varying {
        let ty_str = vp.sig.ty.as_str();
        let loaded = cg.emit_reg(format!("load {ty_str}, {ty_str}* {}", vp.slot));
        if vp.managed && !vp.borrowed_view {
            cg.emit(format!("store {ty_str} null, {ty_str}* {}", vp.slot));
        }
        let mut val = crate::cast::incoming_param(cg, loaded, vp.sig.clone(), vp.owner.clone());
        val.inferred_type.clone_from(&vp.inferred_type);
        if vp.managed && !vp.borrowed_view {
            crate::arc::own_named_in_current_frame(cg, &vp.name, &val);
        }
        cg.bind(vp.name.clone(), val.clone());
        loaded_vals.push((vp.index, vp.name.clone(), val));
    }
    loaded_vals
}

/// If `function(arguments, named_arguments)` is a tail-position self-call of
/// the active [`SelfTailLoop`], lower it to slot updates + iteration ARC drop
/// + `br label %tco.loop` and return `Ok(true)`.
pub(crate) fn try_emit_self_tail_jump(
    cg: &mut Codegen,
    function: &Expr,
    arguments: &[Expr],
    named_arguments: &[NamedArgument],
) -> Result<bool> {
    let Some(state) = cg.tail.active.clone() else {
        return Ok(false);
    };
    if callee_ident(function) != Some(state.name.as_str()) || cg.is_local_binding(&state.name) {
        return Ok(false);
    }
    let Some(ordered) = match_call_args(&state.param_names, arguments, named_arguments) else {
        return Ok(false);
    };
    if !invariants_preserved(cg, &state, &ordered) {
        return Ok(false);
    }
    let Some(next_vals) = eval_next_varying(cg, &state, &ordered)? else {
        return Ok(false);
    };
    store_and_loop(cg, &state, next_vals);
    Ok(true)
}

fn invariants_preserved(cg: &Codegen, state: &SelfTailLoop, ordered: &[&Expr]) -> bool {
    state.invariants.iter().all(|(i, orig_operand)| {
        let Some(param) = state.param_names.get(*i) else {
            return false;
        };
        ordered.get(*i).is_some_and(|arg| {
            matches!(unwrap_block(arg), Expr::Identifier(id) if id == param)
                && !cg.cell_slots.contains_key(param)
                && cg
                    .lookup(param)
                    .is_some_and(|val| val.operand == *orig_operand)
        })
    })
}

fn eval_next_varying<'a>(
    cg: &mut Codegen,
    state: &'a SelfTailLoop,
    ordered: &[&Expr],
) -> Result<Option<Vec<(&'a VaryingParam, Value)>>> {
    let mut next_vals = Vec::with_capacity(state.varying.len());
    for vp in &state.varying {
        let Some(&arg_expr) = ordered.get(vp.index) else {
            return Ok(None);
        };
        let raw = gen_expr(cg, arg_expr)?;
        let escaped = crate::listlit::escaping(cg, raw);
        let raw_op = escaped.operand.clone();
        let coerced = crate::cast::coerce_param(cg, escaped, &vp.sig)?;
        crate::arc::same_value(cg, &coerced.operand, &raw_op);
        next_vals.push((vp, coerced));
    }
    for (vp, coerced) in &next_vals {
        if vp.managed && !vp.borrowed_view {
            crate::arc::transfer_loop_owner_or_retain(cg, coerced, state.loop_frame_depth);
        }
    }
    Ok(Some(next_vals))
}

fn store_and_loop(cg: &mut Codegen, state: &SelfTailLoop, next_vals: Vec<(&VaryingParam, Value)>) {
    for (vp, val) in next_vals {
        let ty_str = vp.sig.ty.as_str();
        cg.emit(format!(
            "store {ty_str} {}, {ty_str}* {}",
            val.operand, vp.slot
        ));
    }
    crate::arc::release_frames_from(cg, state.loop_frame_depth);
    cg.emit(format!("br label %{}", state.loop_label));
    cg.tail.jumped = true;
}
