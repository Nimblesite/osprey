//! General self-tail-call loop lowering (#507).
//!
//! Converts any self-tail-recursive function (any parameter/return types,
//! including managed lists/strings/records/Results) into an explicit loop
//! inside the function with per-iteration ARC frames and invariant-parameter
//! elision, so tail recursion executes in O(1) native stack under GC, ARC,
//! ownership, debug (`-O0`), and wasm32. [GC-ARC-PERCEUS]

use crate::builder::{Codegen, ParamSig};
use crate::error::Result;
use crate::expr::gen_expr;
use crate::llty::LType;
use osprey_ast::{Expr, NamedArgument, Parameter, Stmt};
use std::collections::BTreeSet;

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
}

/// Peel single-expression blocks and type applications around a callee.
fn callee_ident(mut expr: &Expr) -> Option<&str> {
    loop {
        match expr {
            Expr::Block {
                statements,
                value: Some(inner),
                ..
            } if statements.is_empty() => expr = inner,
            Expr::TypeApply { function, .. } => expr = function,
            Expr::Identifier(name) => return Some(name.as_str()),
            _ => return None,
        }
    }
}

fn unwrap_trivial(mut expr: &Expr) -> &Expr {
    while let Expr::Block {
        statements,
        value: Some(inner),
        ..
    } = expr
    {
        if !statements.is_empty() {
            break;
        }
        expr = inner;
    }
    expr
}

/// Ordered argument references for a call to `param_names` (positional or named).
fn match_call_args<'a>(
    param_names: &[String],
    arguments: &'a [Expr],
    named_arguments: &'a [NamedArgument],
) -> Option<Vec<&'a Expr>> {
    if named_arguments.is_empty() {
        return (arguments.len() == param_names.len()).then(|| arguments.iter().collect());
    }
    if !arguments.is_empty() || named_arguments.len() != param_names.len() {
        return None;
    }
    param_names
        .iter()
        .map(|p| {
            named_arguments
                .iter()
                .find(|n| &n.name == p)
                .map(|n| &n.value)
        })
        .collect()
}

/// Collect tail-position self-call argument vectors and track which parameters
/// stay invariant across every tail call.
struct TailScan<'a> {
    name: &'a str,
    param_names: &'a [String],
    found_tail_call: bool,
    varying: Vec<bool>,
}

impl<'a> TailScan<'a> {
    fn new(name: &'a str, param_names: &'a [String]) -> Self {
        Self {
            name,
            param_names,
            found_tail_call: false,
            varying: vec![false; param_names.len()],
        }
    }

    fn visit(&mut self, expr: &Expr, shadowed: &BTreeSet<String>) {
        if shadowed.contains(self.name) {
            return;
        }
        match expr {
            Expr::Block {
                statements,
                value: Some(tail),
                ..
            } => {
                let mut inner = shadowed.clone();
                for stmt in statements {
                    if let Stmt::Let { name, .. } = stmt {
                        let _ = inner.insert(name.clone());
                    }
                }
                self.visit(tail, &inner);
            }
            Expr::Match { arms, .. } => {
                for arm in arms {
                    let mut inner = shadowed.clone();
                    inner.extend(osprey_ast::freevars::pattern_bindings(&arm.pattern));
                    self.visit(&arm.body, &inner);
                }
            }
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } if callee_ident(function) == Some(self.name) => {
                let Some(args) = match_call_args(self.param_names, arguments, named_arguments)
                else {
                    return;
                };
                self.found_tail_call = true;
                for (i, (param, arg)) in self.param_names.iter().zip(args).enumerate() {
                    let same = !shadowed.contains(param)
                        && matches!(unwrap_trivial(arg), Expr::Identifier(id) if id == param);
                    if !same && let Some(slot) = self.varying.get_mut(i) {
                        *slot = true;
                    }
                }
            }
            _ => {}
        }
    }
}

/// Prepare a general self-tail loop if `body` contains at least one self-tail
/// call and every varying managed parameter satisfies ownership constraints.
/// Returns `Some(SelfTailLoop)` after emitting the entry allocas, jumping to
/// `%tco.loop`, and binding the loaded varying parameters.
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
    let mut scan = TailScan::new(name, &param_names);
    scan.visit(body, &BTreeSet::new());
    if !scan.found_tail_call {
        return None;
    }
    // Under static ownership, every varying managed parameter must already be
    // owned by the function so entry never needs a runtime retain.
    if cg.ownership.on {
        for (i, ((pty, _), is_varying)) in param_sig.iter().zip(&scan.varying).enumerate() {
            if *is_varying && pty.ty.is_managed_ptr() && !crate::arc::owns_parameter(cg, name, i) {
                return None;
            }
        }
    }
    let varying = allocate_varying_slots(cg, parameters, param_sig, llvm_params, &scan.varying);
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
    };
    cg.tail.active = Some(state.clone());
    cg.tail.position = true;
    cg.tail.arm_position = false;
    cg.tail.jumped = false;
    Some(state)
}

fn allocate_varying_slots(
    cg: &mut Codegen,
    parameters: &[Parameter],
    param_sig: &[(ParamSig, Option<String>)],
    llvm_params: &[(LType, String)],
    is_varying: &[bool],
) -> Vec<VaryingParam> {
    let mut out = Vec::new();
    for (i, (((p, (pty, owner)), (_, reg)), &varies)) in parameters
        .iter()
        .zip(param_sig)
        .zip(llvm_params)
        .zip(is_varying)
        .enumerate()
    {
        if !varies {
            continue;
        }
        let managed = pty.ty.is_managed_ptr();
        let ty_str = pty.ty.as_str();
        let slot = cg.hoist_slot(ty_str);
        let incoming = format!("%{reg}");
        if managed && !crate::arc::take_parameter_entry(cg, &p.name) {
            crate::arc::retain_operand(cg, &incoming);
        }
        cg.emit(format!("store {ty_str} {incoming}, {ty_str}* {slot}"));
        let inferred_type = cg
            .prog
            .param_types(&cg.ownership.function)
            .and_then(|types| types.get(i))
            .cloned();
        out.push(VaryingParam {
            index: i,
            name: p.name.clone(),
            slot,
            sig: pty.clone(),
            owner: owner.clone(),
            inferred_type,
            managed,
        });
    }
    out
}

fn load_varying_params(cg: &mut Codegen, varying: &[VaryingParam]) {
    for vp in varying {
        let ty_str = vp.sig.ty.as_str();
        let loaded = cg.emit_reg(format!("load {ty_str}, {ty_str}* {}", vp.slot));
        if vp.managed {
            cg.emit(format!("store {ty_str} null, {ty_str}* {}", vp.slot));
        }
        let mut val =
            crate::cast::incoming_param(cg, loaded, vp.sig.clone(), vp.owner.clone());
        val.inferred_type = vp.inferred_type.clone();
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
    if callee_ident(function) != Some(state.name.as_str()) {
        return Ok(false);
    }
    let Some(ordered) = match_call_args(&state.param_names, arguments, named_arguments) else {
        return Ok(false);
    };
    // Verify invariant arguments still evaluate to the exact invariant binding
    // (guards against local shadowing of an invariant parameter).
    let varying_indices: BTreeSet<usize> = state.varying.iter().map(|v| v.index).collect();
    for (i, arg) in ordered.iter().enumerate() {
        if !varying_indices.contains(&i) {
            let Some(param_name) = state.param_names.get(i) else {
                return Ok(false);
            };
            if !matches!(unwrap_trivial(arg), Expr::Identifier(id) if id == param_name) {
                return Ok(false);
            }
        }
    }
    let mut next_vals = Vec::with_capacity(state.varying.len());
    for vp in &state.varying {
        let Some(&arg_expr) = ordered.get(vp.index) else {
            return Ok(false);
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
    for (vp, val) in next_vals {
        let ty_str = vp.sig.ty.as_str();
        cg.emit(format!("store {ty_str} {}, {ty_str}* {}", val.operand, vp.slot));
    }
    crate::arc::release_frames_from(cg, state.loop_frame_depth);
    cg.emit(format!("br label %{}", state.loop_label));
    cg.tail.jumped = true;
    Ok(true)
}
