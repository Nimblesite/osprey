//! Emitting one user function: its parameters, its body and the value it
//! returns, typed by inference.
use crate::builder::{Codegen, ParamSig};
use crate::error::Result;
use crate::llty::{LType, Value};
use osprey_ast::{Expr, Parameter, Position};

pub(super) fn gen_function(
    cg: &mut Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    position: Option<Position>,
) -> Result<()> {
    let param_sig = cg.fn_param_sig(name).unwrap_or_else(|| {
        vec![
            (
                ParamSig {
                    ty: LType::I64,
                    result_inner: None,
                    fiber: None,
                    inferred_type: None,
                },
                None,
            );
            parameters.len()
        ]
    });

    cg.begin_function(name, position);
    // The function's own name scopes every position-keyed type lookup inside
    // it, and only inside it: file-scope statements lowered afterwards look
    // their types up at file scope again.
    cg.within_source_function(name, |cg| {
        emit_function_body(cg, name, parameters, body, position, &param_sig)
    })
}

fn emit_function_body(
    cg: &mut Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    position: Option<Position>,
    param_sig: &[(ParamSig, Option<String>)],
) -> Result<()> {
    let abort_abi = crate::effects::user_fn_abort_abi(cg, name);
    let decl_ret = crate::effects::declared_user_ret_spelling(cg, name);
    cg.abort.set_abi(abort_abi, Some(decl_ret));
    let emit_name = crate::effects::callee_symbol(cg, name);
    // Record any function-typed parameters so a call through one lowers to an
    // indirect call (the higher-order `f(x)` in `fn apply(f, x) = f(x)`).
    let fn_ptr_params: Vec<(String, osprey_types::Type)> =
        cg.prog.param_types(name).map_or_default(|ptys| {
            parameters
                .iter()
                .zip(ptys)
                .filter(|(_, t)| matches!(t, osprey_types::Type::Fun { .. }))
                .map(|(p, t)| (p.name.clone(), t.clone()))
                .collect()
        });
    for (n, t) in fn_ptr_params {
        cg.bind_fn_local(&n, t);
    }
    let mut params = Vec::new();
    for (i, (p, (pty, owner))) in parameters.iter().zip(param_sig.iter()).enumerate() {
        let reg = crate::llty::param_register(i);
        let mut v = crate::cast::incoming_param(cg, format!("%{reg}"), pty.clone(), owner.clone());
        v.inferred_type = cg
            .prog
            .param_types(name)
            .and_then(|types| types.get(i))
            .cloned();
        cg.emit_debug_param(&p.name, &v, i);
        crate::arc::own_parameter(cg, name, i, &p.name, &v);
        cg.bind(p.name.clone(), v);
        params.push((pty.ty, reg));
    }
    // A `-> Unit` function discards its body's value, so a body that is a
    // `match` over side-effecting arms needs no common arm type
    // ([`crate::pattern::finish_phi`]).
    cg.value_discarded = cg.fn_ret_is_unit(name);
    cg.cell_vars = crate::effects::captured_mut_vars(body);
    // The definition line counts as covered when the body executes
    // [TESTING-COVERAGE-CODEGEN].
    cg.cov_hit(position);
    if crate::tco::try_emit_checked_add_tco(cg, name, parameters, body, param_sig, &params)? {
        return Ok(());
    }
    let pure_cell = cg.ownership.pure_cell_fns.contains(name);
    crate::effects::ask_in(cg, name);
    let tco_in = crate::tco::SelfTcoInput {
        name,
        parameters,
        body,
        param_sig,
        llvm_params: &params,
    };
    match crate::tco::try_lower_self_tco(
        cg,
        &tco_in,
        |cg, expr| {
            crate::arc::with_elided_cell_pin(cg, pure_cell, |cg| gen_fn_body(cg, name, expr))
        },
        |cg, val| finish_return_value(cg, name, val),
    )? {
        crate::tco::SelfTcoOutcome::FastSpan(ret_ty) => {
            let ret_ty = ret_ty.unwrap_or_else(|| fallback_ret_ty(cg, name));
            finish_with_wrapper(cg, &ret_ty, [&emit_name, name], &params);
            return Ok(());
        }
        crate::tco::SelfTcoOutcome::NotTco => crate::effects::poll_on_entry(cg, name),
        crate::tco::SelfTcoOutcome::Standard => {}
    }
    cg.tail.position = crate::tco::TailPosition::body(cg);
    let body_val =
        crate::arc::with_elided_cell_pin(cg, pure_cell, |cg| gen_fn_body(cg, name, body))?;
    let jumped_all = cg.tail.jumped;
    if !jumped_all && !body_val.is_never() {
        crate::tco::accumulator::flush_self_tco_deferred(cg);
    }
    cg.tail = crate::tco::TailState::default();
    if jumped_all || body_val.is_never() {
        cg.emit("unreachable");
        let ret_ty = fallback_ret_ty(cg, name);
        finish_with_wrapper(cg, &ret_ty, [&emit_name, name], &params);
        return Ok(());
    }
    let ret_ty = finish_return_value(cg, name, body_val)?;
    finish_with_wrapper(cg, &ret_ty, [&emit_name, name], &params);
    Ok(())
}

/// Close the function emitted as `emitted`, with the wrapper that a library
/// exports as `name` if the two differ.
fn finish_with_wrapper(
    cg: &mut Codegen,
    ret_ty: &str,
    [emitted, name]: [&str; 2],
    params: &[(LType, String)],
) {
    cg.finish_function(ret_ty, emitted, params);
    if emitted != name {
        crate::effects::emit_library_wrapper(cg, ret_ty, name, params);
    }
}

fn finish_return_value(cg: &mut Codegen, name: &str, body_val: Value) -> Result<String> {
    crate::iter::reject_escape(cg, &body_val)?;
    let ret = coerce_return(cg, name, body_val)?;
    // Returns transfer +1; everything else the function owned drops here
    // [GC-ARC-PERCEUS].
    crate::arc::epilogue(cg, Some(&ret));
    let ret_ty = ret.llvm_ty();
    crate::effects::emit_fn_return(cg, &ret_ty, &ret.operand);
    Ok(ret_ty)
}

fn fallback_ret_ty(cg: &Codegen, name: &str) -> String {
    cg.prog.return_type(name).map_or_else(
        || {
            cg.fn_ret_ltype(name)
                .unwrap_or(LType::I64)
                .as_str()
                .to_owned()
        },
        |ty| {
            let sig = ParamSig::of(&cg.prog, ty);
            match sig.result_inner {
                Some(inner) => Value::result(String::new(), inner).llvm_ty(),
                None => sig.ty.as_str().to_owned(),
            }
        },
    )
}

/// Lower a function body. A body that IS a lambda (`fn makeAdder(n) = fn(x) =>
/// x + n`) becomes a closure cell typed by the function's declared/inferred
/// return type — the same signature its callers will use — so maker and caller
/// agree on the ABI.
fn gen_fn_body(cg: &mut Codegen, name: &str, body: &Expr) -> Result<Value> {
    if let Expr::Lambda {
        parameters,
        body: lbody,
        position,
        ..
    } = body
        && let Some(sig) = cg
            .prog
            .return_type(name)
            .and_then(|t| Codegen::fn_value_sig(&cg.prog, t))
    {
        // The closure is the body's tail: nothing is read after it, so
        // an owned parameter it captures moves into its cell.
        crate::arc::scope_parameters(cg);
        crate::arc::begin_moves(cg, body, &std::collections::BTreeSet::new());
        let cell = crate::closure::emit_closure(cg, parameters, lbody, &sig, *position);
        crate::arc::end_moves(cg);
        return Ok(cell);
    }
    crate::expr::gen_body(cg, body)
}

/// Coerce a function body value to its declared return type. A `Result<T, E>`
/// return wraps a bare body into a Success block (or passes an existing Result
/// through); everything else coerces to the inferred scalar return type.
fn coerce_return(cg: &mut Codegen, name: &str, body: Value) -> Result<Value> {
    // A returned list literal leaves the only scope that knows it is the flat
    // layout — callers see `List<T>` [`crate::listlit::escaping`].
    let body = crate::listlit::escaping(cg, body);
    if let Some(ty) = cg.prog.return_type(name).cloned() {
        let signature = ParamSig::of(&cg.prog, &ty);
        return crate::cast::coerce_semantic_param(cg, body, &signature);
    }
    let ret_ty = cg.fn_ret_ltype(name).unwrap_or(LType::I64);
    // This cast never RECOVERS anything: a body of type `any` returned through
    // a concrete annotation is rejected by inference before emission
    // ([TYPE-ANY], `unify_assignable`), so the surviving `i64 -> i8*` direction
    // is only the uniform collection/fiber element ABI, whose element type the
    // owner tag still names — and no ownership crosses it. An `any` return is
    // the OTHER direction: `coerce_to` boxes it with its shape descriptor
    // ([`crate::anybox`]), which is where the erasing transfer happens (#208).
    crate::cast::coerce_to(cg, body, ret_ty)
}
