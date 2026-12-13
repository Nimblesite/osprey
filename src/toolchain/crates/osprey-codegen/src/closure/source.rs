//! Materialize source closures with their inferred ABI and native debug scope.
use super::captures::closure_captures;
use super::Capture;
use super::{
    bind_params_from, cell_struct_ty, cell_value, closure_return, reload_captures, spelling,
};
use crate::builder::{Codegen, FnSig};
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use osprey_ast::{Expr, Parameter, Position};

/// Build a closure body that forwards its parameters to the supplied callee.
pub(crate) fn forwarding_body(prefix: &str, arity: usize, callee: Expr) -> (Vec<Parameter>, Expr) {
    let parameters: Vec<Parameter> = (0..arity)
        .map(|index| Parameter {
            name: format!("{prefix}{index}"),
            ty: None,
            inline_constraint: false,
        })
        .collect();
    let body = Expr::Call {
        function: Box::new(callee),
        arguments: parameters
            .iter()
            .map(|parameter| Expr::Identifier(parameter.name.clone()))
            .collect(),
        named_arguments: Vec::new(),
    };
    (parameters, body)
}

struct Definition<'a> {
    parameters: &'a [Parameter],
    body: &'a Expr,
    sig: &'a FnSig,
    position: Option<Position>,
    source_name: Option<&'a str>,
}

/// Lower a lambda in plain expression position (returned, block tail, stored)
/// using its HM-inferred type as the ABI. A lambda whose recorded type is
/// still generic (inside an inlined generic function, where one source
/// position serves several instantiations) is rejected loudly — a
/// variables-as-`i64` ABI would silently corrupt string/float instantiations.
pub(crate) fn lambda_value(
    cg: &mut Codegen,
    parameters: &[Parameter],
    body: &Expr,
    position: Option<Position>,
) -> Result<Value> {
    let ty = lambda_type(cg, position)?;
    let sig = Codegen::fn_value_sig(&cg.prog, &ty).ok_or_else(|| untyped_lambda(cg, position))?;
    let mut value = emit_closure(cg, parameters, body, &sig, position)?;
    value.inferred_type = Some(ty);
    Ok(value)
}

fn lambda_type(cg: &Codegen, position: Option<Position>) -> Result<osprey_types::Type> {
    let inferred = cg
        .prog
        .lambda_type(cg.source_function.as_deref(), position)
        .ok_or_else(|| untyped_lambda(cg, position))?;
    if crate::types::fn_value_concrete(inferred) {
        Ok(inferred.clone())
    } else {
        specialized_lambda_type(cg, position)
    }
}

fn specialized_lambda_type(cg: &Codegen, position: Option<Position>) -> Result<osprey_types::Type> {
    cg.expected_lambda.as_ref()
        .filter(|(sites, ty)| position.is_some_and(|position| sites.contains(&position))
            && crate::types::fn_value_concrete(ty))
        .map(|(_, ty)| ty.clone())
        .ok_or_else(|| CodegenError::unsupported(format!(
            "a closure value with a still-generic type (wrap it in a function with concrete parameter/return types){}",
            lambda_site(cg, position),
        )))
}

/// Which lambda a message is about: its enclosing function and source line.
fn untyped_lambda(cg: &Codegen, position: Option<Position>) -> CodegenError {
    CodegenError::invalid(format!(
        "lambda has no inferred function type{}",
        lambda_site(cg, position)
    ))
}

fn lambda_site(cg: &Codegen, position: Option<Position>) -> String {
    let function = cg
        .source_function
        .as_deref()
        .map_or_default(|name| format!(" in `{name}`"));
    let site = position.map_or_default(|at| format!(" at {}:{}", at.line, at.column));
    format!("{function}{site}")
}

/// Emit a lambda as a closure value with the given signature (the consuming
/// slot's ABI when known, else the lambda's own inferred type).
pub(crate) fn emit_closure(
    cg: &mut Codegen,
    parameters: &[Parameter],
    body: &Expr,
    sig: &FnSig,
    position: Option<Position>,
) -> Result<Value> {
    emit_closure_keyed(cg, parameters, body, sig, None, position, None)
}

/// [`emit_closure`] with an optional **emit-once key** naming a (function, ABI)
/// pair whose lowering is identical every time — a generic function specialised
/// into the same slot ABI at several call sites. The first use emits the body
/// and its cell; later ones re-point at that cell, so the module carries one
/// body per instantiation instead of one per call site. Implements
/// [TYPE-GENERICS-FN].
///
/// Only a **capture-free** cell is shareable, and the caller's captures are
/// recomputed here rather than assumed: a capturing cell snapshots the values
/// live at *its* evaluation, so two evaluations are two different closures.
pub(crate) fn emit_closure_keyed(
    cg: &mut Codegen,
    parameters: &[Parameter],
    body: &Expr,
    sig: &FnSig,
    key: Option<String>,
    position: Option<Position>,
    source_name: Option<&str>,
) -> Result<Value> {
    let definition = Definition {
        parameters,
        body,
        sig,
        position,
        source_name,
    };
    owned_closure(cg, &definition, key)
}

fn owned_closure(
    cg: &mut Codegen,
    definition: &Definition<'_>,
    key: Option<String>,
) -> Result<Value> {
    let caps = closure_captures(cg, definition.parameters, definition.body);
    let key = key.filter(|_| caps.is_empty());
    let lends = !caps.is_empty() && crate::arc::lends(cg, definition.position);
    let shared = key.as_deref().and_then(|k| cg.fnval_cells.get(k).cloned());
    let v = if let Some(cell) = shared {
        super::shared_cell(cg, &cell)
    } else {
        // A closure passed straight to a checked callee borrows what it
        // captures [MEM-OWNERSHIP-STATIC-CLOSURES].
        crate::arc::set_lending(cg, lends);
        crate::arc::allow_lent_captures(cg);
        let fresh = emit_fresh_closure(cg, &caps, definition, key);
        crate::arc::set_lending(cg, false);
        fresh?
    };
    // A cell that could not take a capture holds it lent
    // [MEM-OWNERSHIP-STATIC-CLOSURES].
    let lends = lends || crate::arc::take_lent_capture(cg);
    // The cell is a fresh +1 producer here; a spawn's cell instead transfers
    // to the fiber runtime (fiber.rs calls `cell_value` directly).
    crate::arc::own(cg, &v);
    if lends {
        crate::arc::mark_lent(cg, &v);
    }
    Ok(v)
}

/// Lower a brand-new closure body and cell, registering the cell under `key`
/// when one was supplied so the next same-ABI use can share it.
fn emit_fresh_closure(
    cg: &mut Codegen,
    caps: &[Capture],
    definition: &Definition<'_>,
    key: Option<String>,
) -> Result<Value> {
    let id = cg.next_lambda_id();
    let fn_name = format!("__closure_fn_{id}");
    let cell_ty = cell_struct_ty(caps);
    emit_closure_fn(cg, &fn_name, &cell_ty, caps, definition)?;
    if let Some(k) = key {
        drop(cg.fnval_cells.insert(k, format!("@__closure_cell_{id}")));
    }
    Ok(cell_value(cg, id, &fn_name, &cell_ty, caps, definition.sig))
}

/// Emit the lifted closure function: `define {ret} @{fn_name}(i8* %__env, …)`,
/// reloading each capture from the cell before lowering the body.
fn emit_closure_fn(
    cg: &mut Codegen,
    fn_name: &str,
    cell_ty: &str,
    caps: &[Capture],
    definition: &Definition<'_>,
) -> Result<()> {
    let (ret_spelling, _) = spelling(definition.sig);
    let saved = cg.enter_nested_body(definition.body);
    cg.abort.set_param(!crate::effects::is_wasm(cg));
    begin_named_source(cg, fn_name, definition.source_name, definition.position);
    cg.cov_hit(definition.source_name.and(definition.position)); // [TESTING-COVERAGE-CODEGEN]
    let params = prepare_body(cg, cell_ty, caps, definition);
    let emitted = closure_return(cg, definition.body, definition.sig);
    cg.exit_nested_fn(saved, &ret_spelling, fn_name, &params);
    emitted
}

fn prepare_body(
    cg: &mut Codegen,
    cell_ty: &str,
    caps: &[Capture],
    definition: &Definition<'_>,
) -> Vec<(LType, String)> {
    reload_captures(cg, cell_ty, caps);
    let mut params = vec![(LType::Ptr, String::from("__env"))];
    params.extend(bind_params_from(
        cg,
        definition.parameters,
        &definition.sig.0,
        0,
    ));
    source_parameters(cg, definition.parameters, 1);
    params
}

/// Source lambdas retain their own scope; synthetic adapters have no source.
/// Implements [DEBUGGER-LAMBDA-SCOPES].
pub(crate) fn begin_source(cg: &mut Codegen, name: &str, position: Option<Position>) {
    if position.is_some() {
        cg.begin_nested_debug(name, position);
    }
}

/// Number source arguments after any compiler-supplied leading parameters.
pub(crate) fn source_parameters(cg: &mut Codegen, parameters: &[Parameter], offset: usize) {
    for (index, parameter) in parameters.iter().enumerate() {
        if let Some(value) = cg.lookup(&parameter.name) {
            cg.emit_debug_param(&parameter.name, &value, index + offset);
        }
    }
}

/// A materialized generic body keeps its declaration name rather than its adapter symbol.
pub(crate) fn begin_named_source(
    cg: &mut Codegen,
    symbol: &str,
    source_name: Option<&str>,
    position: Option<Position>,
) {
    let name = match source_name {
        Some(name) => name,
        None => symbol,
    };
    begin_source(cg, name, position);
}
