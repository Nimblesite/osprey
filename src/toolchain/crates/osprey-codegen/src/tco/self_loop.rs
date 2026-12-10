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
}

/// Prepare a general self-tail loop if `body` contains at least one self-tail
/// call and every varying managed parameter satisfies ownership constraints.
pub(crate) fn begin_self_tco(
    cg: &mut Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    param_sig: &[(ParamSig, Option<String>)],
    llvm_params: &[(LType, String)],
) -> Option<SelfTailLoop> {
    if parameters.is_empty() || !cg.cell_vars.is_empty() || matches!(body, Expr::Lambda { .. }) {
        return None;
    }
    let param_names: Vec<String> = parameters.iter().map(|p| p.name.clone()).collect();
    let is_varying = scan_self_tail(cg, name, &param_names, body)?;
    if takes_list_literal(param_sig, &is_varying) {
        return None;
    }
    if !ownership_allows_varying(cg, name, param_sig, &is_varying) {
        return None;
    }
    let invariants = record_invariants(cg, parameters, &is_varying)?;
    let varying = allocate_varying_slots(cg, parameters, param_sig, llvm_params, &is_varying);
    Some(enter_loop_header(
        cg,
        name,
        param_names,
        varying,
        invariants,
    ))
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
) -> bool {
    if !cg.ownership.on {
        return true;
    }
    param_sig
        .iter()
        .zip(is_varying)
        .enumerate()
        .all(|(i, ((pty, _), &varies))| {
            !varies || !pty.ty.is_managed_ptr() || crate::arc::owns_parameter(cg, name, i)
        })
}

fn enter_loop_header(
    cg: &mut Codegen,
    name: &str,
    param_names: Vec<String>,
    varying: Vec<VaryingParam>,
    invariants: Vec<(usize, String)>,
) -> SelfTailLoop {
    let loop_label = cg.fresh_label();
    cg.emit(format!("br label %{loop_label}"));
    cg.start_block(&loop_label);
    crate::arc::push_frame(cg, crate::arc::FrameKind::Scope);
    let loop_frame_depth = cg.arc.frame_depth();
    load_varying_params(cg, &varying);
    let state = SelfTailLoop {
        name: name.to_owned(),
        param_names,
        loop_label,
        loop_frame_depth,
        varying,
        invariants,
    };
    cg.tail = TailState {
        active: Some(state.clone()),
        position: true,
        arm_position: false,
        jumped: false,
    };
    state
}

fn allocate_varying_slots(
    cg: &mut Codegen,
    parameters: &[Parameter],
    param_sig: &[(ParamSig, Option<String>)],
    llvm_params: &[(LType, String)],
    is_varying: &[bool],
) -> Vec<VaryingParam> {
    parameters
        .iter()
        .zip(param_sig)
        .zip(llvm_params)
        .zip(is_varying)
        .enumerate()
        .filter(|(_, (_, varies))| **varies)
        .map(|(i, (((p, (pty, owner)), (_, reg)), _))| {
            make_varying_slot(cg, i, p, pty, owner.as_ref(), reg)
        })
        .collect()
}

fn make_varying_slot(
    cg: &mut Codegen,
    index: usize,
    p: &Parameter,
    pty: &ParamSig,
    owner: Option<&String>,
    reg: &str,
) -> VaryingParam {
    let managed = pty.ty.is_managed_ptr();
    let ty_str = pty.ty.as_str();
    let slot = cg.hoist_slot(ty_str);
    let incoming = format!("%{reg}");
    if managed && !crate::arc::take_parameter_entry(cg, &p.name) {
        crate::arc::retain_operand(cg, &incoming);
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
    }
}

fn load_varying_params(cg: &mut Codegen, varying: &[VaryingParam]) {
    for vp in varying {
        let ty_str = vp.sig.ty.as_str();
        let loaded = cg.emit_reg(format!("load {ty_str}, {ty_str}* {}", vp.slot));
        if vp.managed {
            cg.emit(format!("store {ty_str} null, {ty_str}* {}", vp.slot));
        }
        let mut val = crate::cast::incoming_param(cg, loaded, vp.sig.clone(), vp.owner.clone());
        val.inferred_type.clone_from(&vp.inferred_type);
        if vp.managed {
            crate::arc::own_named_in_current_frame(cg, &vp.name, &val);
        }
        cg.bind(vp.name.clone(), val);
    }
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
        if vp.managed {
            crate::arc::transfer_or_retain(cg, &coerced);
        }
        next_vals.push((vp, coerced));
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
