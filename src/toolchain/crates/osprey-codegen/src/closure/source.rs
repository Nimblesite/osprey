//! Materialize source closures with their inferred ABI and native debug scope.
use super::captures::closure_captures;
use super::Capture;
use super::{
    bind_params_from, cell_struct_ty, cell_value, closure_return, reload_captures, spelling,
};
use crate::builder::{Codegen, FnSig, LambdaDef};
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use osprey_ast::{Expr, Parameter, Position};
use std::collections::{HashMap, HashSet};

/// A closure body queued for top-level iterative emission so nested closures
/// never recurse through `emit_closure_fn` on the host call stack.
pub(crate) struct DeferredClosure {
    fn_name: String,
    cell_ty: String,
    caps: Vec<Capture>,
    parameters: Vec<Parameter>,
    body: Expr,
    sig: FnSig,
    position: Option<Position>,
    source_name: Option<String>,
    prog: osprey_types::ProgramTypes,
    application_caller: Option<osprey_types::ProgramTypes>,
    source_function: Option<String>,
    ownership_function: String,
    ownership_position: Option<Position>,
    fn_ptr_locals: HashMap<String, FnSig>,
    fn_value_types: HashMap<String, osprey_types::Type>,
    lambdas: HashMap<String, LambdaDef>,
    lambda_envs: HashMap<String, super::Environment>,
    call_aliases: HashMap<String, String>,
    inlining: HashSet<String>,
}

impl DeferredClosure {
    fn capture(
        cg: &Codegen,
        fn_name: String,
        cell_ty: String,
        caps: &[Capture],
        definition: &Definition<'_>,
    ) -> Self {
        Self {
            fn_name,
            cell_ty,
            caps: caps.to_vec(),
            parameters: definition.parameters.to_vec(),
            body: definition.body.clone(),
            sig: definition.sig.clone(),
            position: definition.position,
            source_name: definition.source_name.map(str::to_owned),
            prog: cg.prog.clone(),
            application_caller: cg.application_caller.clone(),
            source_function: cg.source_function.clone(),
            ownership_function: cg.ownership.function.clone(),
            ownership_position: cg.ownership.position,
            fn_ptr_locals: cg.fn_ptr_locals.clone(),
            fn_value_types: cg.fn_value_types.clone(),
            lambdas: cg.lambdas.clone(),
            lambda_envs: cg.lambda_envs.clone(),
            call_aliases: cg.call_aliases.clone(),
            inlining: cg.inlining.clone(),
        }
    }
}

/// Emit every queued closure body in FIFO order without nesting host stack
/// frames across nested lambdas.
pub(crate) fn drain_deferred(cg: &mut Codegen) -> Result<()> {
    while let Some(job) = cg.deferred_closures.pop_front() {
        emit_deferred(cg, job)?;
    }
    Ok(())
}

fn emit_deferred(cg: &mut Codegen, job: DeferredClosure) -> Result<()> {
    let saved_prog = std::mem::replace(&mut cg.prog, job.prog);
    let saved_caller = std::mem::replace(&mut cg.application_caller, job.application_caller);
    let saved_src = std::mem::replace(&mut cg.source_function, job.source_function);
    let saved_own_fn = std::mem::replace(&mut cg.ownership.function, job.ownership_function);
    let saved_own_pos = std::mem::replace(&mut cg.ownership.position, job.ownership_position);
    let saved_fn_ptrs = std::mem::replace(&mut cg.fn_ptr_locals, job.fn_ptr_locals);
    let saved_fn_types = std::mem::replace(&mut cg.fn_value_types, job.fn_value_types);
    let saved_lambdas = std::mem::replace(&mut cg.lambdas, job.lambdas);
    let saved_lambda_envs = std::mem::replace(&mut cg.lambda_envs, job.lambda_envs);
    let saved_aliases = std::mem::replace(&mut cg.call_aliases, job.call_aliases);
    let saved_inlining = std::mem::replace(&mut cg.inlining, job.inlining);
    let definition = Definition {
        parameters: &job.parameters,
        body: &job.body,
        sig: &job.sig,
        position: job.position,
        source_name: job.source_name.as_deref(),
    };
    let result = emit_closure_fn(cg, &job.fn_name, &job.cell_ty, &job.caps, &definition);
    cg.inlining = saved_inlining;
    cg.call_aliases = saved_aliases;
    cg.lambda_envs = saved_lambda_envs;
    cg.lambdas = saved_lambdas;
    cg.fn_value_types = saved_fn_types;
    cg.fn_ptr_locals = saved_fn_ptrs;
    cg.ownership.position = saved_own_pos;
    cg.ownership.function = saved_own_fn;
    cg.source_function = saved_src;
    cg.application_caller = saved_caller;
    cg.prog = saved_prog;
    result
}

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
    let mut value = emit_closure(cg, parameters, body, &sig, position);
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
        specialized_lambda_type(cg, inferred, position)
    }
}

/// The type of a lambda whose `inferred` one is still open: its binding's, or
/// else its own where nothing in the program decides the open part.
fn specialized_lambda_type(
    cg: &Codegen,
    inferred: &osprey_types::Type,
    position: Option<Position>,
) -> Result<osprey_types::Type> {
    cg.expected_lambda.as_ref()
        .filter(|expected| position.is_some_and(|position| expected.lambdas.contains(&position)))
        .map(|expected| expected.ty.clone())
        .or_else(|| Some(cg.prog.undecided_as_unit(inferred)).filter(crate::types::fn_value_concrete))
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
) -> Value {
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
) -> Value {
    let definition = Definition {
        parameters,
        body,
        sig,
        position,
        source_name,
    };
    owned_closure(cg, &definition, key)
}

fn owned_closure(cg: &mut Codegen, definition: &Definition<'_>, key: Option<String>) -> Value {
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
        fresh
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
    v
}

/// Lower a brand-new closure body and cell, registering the cell under `key`
/// when one was supplied so the next same-ABI use can share it.
fn emit_fresh_closure(
    cg: &mut Codegen,
    caps: &[Capture],
    definition: &Definition<'_>,
    key: Option<String>,
) -> Value {
    let id = cg.next_lambda_id();
    let fn_name = format!("__closure_fn_{id}");
    let cell_ty = cell_struct_ty(caps);
    if let Some(k) = key {
        drop(cg.fnval_cells.insert(k, format!("@__closure_cell_{id}")));
    }
    cg.deferred_closures.push_back(DeferredClosure::capture(
        cg,
        fn_name.clone(),
        cell_ty.clone(),
        caps,
        definition,
    ));
    cell_value(cg, id, &fn_name, &cell_ty, caps, definition.sig)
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
