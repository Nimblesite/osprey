//! Expression lambdas lowering.
use super::{gen_expr, Codegen, CodegenError, Expr, FnSig, Parameter, Position, Result, Value};

/// Beta-reduce a lambda at its application site: bind each parameter to its
/// argument and lower the body in a fresh scope. The returned value keeps its
/// complete inferred representation, including a Result wrapper.
/// Apply a let-bound lambda that was recorded for inlining rather than
/// materialized as a cell.
///
/// A lambda a GENERIC function returned also closes over that call's
/// parameters, evaluated once at the binding
/// ([`crate::closure::Environment`], [`crate::stmt`]). Captures are bindings,
/// not lambda parameters: prepending them shifts callback slots away from the
/// lambda's inferred signature and emits calls to nonexistent function names.
pub(super) fn apply_bound_lambda(
    cg: &mut Codegen,
    name: &str,
    params: &[Parameter],
    body: &Expr,
    position: Option<Position>,
    arguments: &[&Expr],
    is_tail: crate::tco::TailPosition,
) -> Result<Value> {
    let values = shared_values(cg, arguments)?;
    with_lambda_captures(cg, name, |cg| {
        cg.tail.position = is_tail;
        let sig = inline_sig(cg, position);
        apply_lambda_values(cg, params, body, values, sig.as_ref(), position)
    })
}

/// Bind the file-scope names of an inlined lambda from their lexical scope.
/// Its caller may have locals with the same names.
fn file_lambda_globals(cg: &Codegen, name: &str) -> Vec<String> {
    let Some((parameters, body, _)) = cg.file_lambdas.get(name) else {
        return Vec::new();
    };
    let mut names = std::collections::BTreeSet::new();
    osprey_ast::freevars::free_idents(body, &mut names);
    for parameter in parameters {
        let _ = names.remove(&parameter.name);
    }
    names
        .into_iter()
        .filter(|name| cg.module_globals.contains_key(name))
        .collect()
}

fn is_file_lambda_binding(cg: &Codegen, name: &str) -> bool {
    cg.file_lambdas
        .get(name)
        .is_some_and(|file| cg.lambdas.get(name).is_none_or(|local| local == file))
}

/// Lower `emit` in the lexical scope of the inline lambda `name`: module
/// storage for a file-scope binding, else the environment fixed where the
/// lambda was defined ([`crate::closure::within`]).
pub(super) fn with_lambda_captures<T>(
    cg: &mut Codegen,
    name: &str,
    emit: impl FnOnce(&mut Codegen) -> Result<T>,
) -> Result<T> {
    if !is_file_lambda_binding(cg, name) {
        return crate::closure::within(cg, name, emit);
    }
    let globals = file_lambda_globals(cg, name);
    let prefix = file_prefix_values(cg, name)?;
    cg.with_file_scope(|cg| bind_and_emit(cg, globals, prefix, emit))
}

fn bind_and_emit<T>(
    cg: &mut Codegen,
    globals: Vec<String>,
    prefix: Option<(Vec<Parameter>, Vec<Value>)>,
    emit: impl FnOnce(&mut Codegen) -> Result<T>,
) -> Result<T> {
    if globals.is_empty() && prefix.is_none() {
        return emit(cg);
    }
    cg.push_scope();
    let saved_fn_ptrs = cg.fn_ptr_locals.clone();
    for global in globals {
        crate::globals::bind_capture(cg, &global);
    }
    bind_lambda_prefix(cg, prefix);
    let result = emit(cg);
    cg.fn_ptr_locals = saved_fn_ptrs;
    cg.pop_scope();
    result
}

fn file_prefix_values(
    cg: &mut Codegen,
    name: &str,
) -> Result<Option<(Vec<Parameter>, Vec<Value>)>> {
    let Some((parameters, slots)) = cg.file_lambda_prefix.get(name).cloned() else {
        return Ok(None);
    };
    let values = slots
        .iter()
        .map(|slot| crate::globals::read(cg, slot).ok_or_else(|| CodegenError::unknown(slot)))
        .collect::<Result<Vec<_>>>()?;
    Ok(Some((parameters, values)))
}

fn bind_lambda_prefix(cg: &mut Codegen, prefix: Option<(Vec<Parameter>, Vec<Value>)>) {
    let Some((parameters, values)) = prefix else {
        return;
    };
    for (parameter, value) in parameters.iter().zip(values) {
        if let Some(ty @ osprey_types::Type::Fun { .. }) = &value.inferred_type {
            cg.bind_fn_local(&parameter.name, ty.clone());
        }
        cg.bind(parameter.name.clone(), value);
    }
}

/// Lower each argument, sharing what a cell may hold on to.
pub(super) fn shared_values(cg: &mut Codegen, arguments: &[&Expr]) -> Result<Vec<Value>> {
    let mut values = Vec::with_capacity(arguments.len());
    for a in arguments {
        let v = gen_expr(cg, a)?;
        crate::arc::share_cell_argument(cg, a, &v);
        values.push(v);
    }
    Ok(values)
}

pub(super) fn apply_lambda(
    cg: &mut Codegen,
    parameters: &[Parameter],
    body: &Expr,
    position: Option<Position>,
    arguments: &[&Expr],
    is_tail: crate::tco::TailPosition,
) -> Result<Value> {
    let values = shared_values(cg, arguments)?;
    cg.tail.position = is_tail;
    let sig = inline_sig(cg, position);
    apply_lambda_values(cg, parameters, body, values, sig.as_ref(), position)
}

/// The signature to fit an INLINED lambda application to, or `None` when the
/// lambda is still generic.
///
/// Inference records ONE type per lambda position, so fitting a generic lambda
/// to it used whichever instantiation happened to be recorded: `let idl = |x|
/// => x` applied to an `int` and then to a `string` coerced the string into the
/// int slot, and the second call printed a pointer as a number. A generic
/// lambda is specialised by its ARGUMENTS at each call site instead, exactly as
/// a generic function is ([`crate::genfn`], [TYPE-GENERICS-FN]).
pub(crate) fn inline_sig(cg: &Codegen, position: Option<Position>) -> Option<FnSig> {
    concrete_lambda_type(cg, position).and_then(|t| Codegen::fn_value_sig(&cg.prog, t))
}

/// The CONCRETELY-typed result recorded for the lambda at `position`, or `None`
/// while it is still generic — no single cell ABI exists for one, so it stays an
/// inline body its call sites specialise ([TYPE-GENERICS-FN]).
pub(crate) fn concrete_lambda_type(
    cg: &Codegen,
    position: Option<Position>,
) -> Option<&osprey_types::Type> {
    cg.prog
        .lambda_type(cg.source_function.as_deref(), position)
        .filter(|t| crate::types::fn_value_concrete(t))
}

/// [`apply_lambda`] over already-evaluated argument values — shared with the
/// iterator builtins, which produce loop elements as values.
pub(crate) fn apply_lambda_values(
    cg: &mut Codegen,
    parameters: &[Parameter],
    body: &Expr,
    values: Vec<Value>,
    sig: Option<&FnSig>,
    position: Option<Position>,
) -> Result<Value> {
    reduce_lambda(
        cg,
        parameters,
        body,
        values
            .into_iter()
            .map(|v| LambdaArg::Value(Box::new(v)))
            .collect(),
        sig,
        &mut crate::curry::Groups::default(),
        position,
    )
}

/// [`apply_lambda_values`] with the groups of a curried application spine that
/// this lambda does not itself consume ([`crate::curry`]). While groups remain
/// the value produced is the spine's result rather than this lambda's return,
/// so this lambda's return adaptation is skipped until the last group.
/// One argument a reduced lambda binds: a lowered value, or a lambda literal
/// beta-reduced at each call of its parameter (#512).
pub(crate) enum LambdaArg {
    Value(Box<Value>),
    Inline(Box<crate::genfn::InlineLambda>),
}

struct LambdaSpec<'a> {
    parameters: &'a [Parameter],
    body: &'a Expr,
    sig: Option<&'a FnSig>,
    position: Option<Position>,
    own_first: bool,
}

/// [`apply_lambda_values`] for a fold step whose first parameter receives the
/// owned accumulator as a named binding tracked by last-use moves
/// [GC-ARC-PERCEUS] [MEM-OWNERSHIP-STATIC-SHARING].
pub(crate) fn apply_fold_lambda_values(
    cg: &mut Codegen,
    parameters: &[Parameter],
    body: &Expr,
    values: Vec<Value>,
    sig: Option<&FnSig>,
    position: Option<Position>,
) -> Result<Value> {
    let spec = LambdaSpec {
        parameters,
        body,
        sig,
        position,
        own_first: true,
    };
    reduce_lambda_inner(
        cg,
        &spec,
        values
            .into_iter()
            .map(|v| LambdaArg::Value(Box::new(v)))
            .collect(),
        &mut crate::curry::Groups::default(),
    )
}

pub(crate) fn reduce_lambda(
    cg: &mut Codegen,
    parameters: &[Parameter],
    body: &Expr,
    values: Vec<LambdaArg>,
    sig: Option<&FnSig>,
    rest: &mut crate::curry::Groups<'_>,
    position: Option<Position>,
) -> Result<Value> {
    let spec = LambdaSpec {
        parameters,
        body,
        sig,
        position,
        own_first: false,
    };
    reduce_lambda_inner(cg, &spec, values, rest)
}

fn reduce_lambda_inner(
    cg: &mut Codegen,
    spec: &LambdaSpec<'_>,
    values: Vec<LambdaArg>,
    rest: &mut crate::curry::Groups<'_>,
) -> Result<Value> {
    let held = hold_arguments(cg, spec, &values, rest);
    cg.push_scope();
    // `fn_ptr_locals` is per-FUNCTION, not per-scope ([`Codegen::begin_function`]),
    // so a function-typed lambda parameter registered below must be unwound by
    // hand — exactly as an inlined call does ([`crate::genfn`]).
    let saved_fn_ptrs = cg.fn_ptr_locals.clone();
    let saved_fn_types = cg.fn_value_types.clone();
    let saved_inline = cg.inline_lambdas.clone();
    let is_tail = std::mem::take(&mut cg.tail.position);
    let lower = |cg: &mut Codegen| {
        bind_lambda_params(
            cg,
            spec.parameters,
            values,
            spec.sig,
            spec.position,
            spec.own_first,
        )?;
        let final_group = rest.is_empty();
        cg.tail.position = is_tail;
        let value = eval_scoped_body(cg, spec.body, rest, spec.own_first)?;
        cg.tail.position = crate::tco::TailPosition::default();
        if final_group && !cg.tail.jumped {
            fit_lambda_return(cg, value, spec.sig)
        } else {
            Ok(value)
        }
    };
    let lowered = crate::arc::sealed_moves(cg, |cg| {
        if spec.own_first {
            crate::arc::with_unscoped_parameters(cg, lower)
        } else {
            lower(cg)
        }
    });
    cg.fn_ptr_locals = saved_fn_ptrs;
    cg.fn_value_types = saved_fn_types;
    cg.inline_lambdas = saved_inline;
    cg.pop_scope();
    crate::arc::let_go(cg, &held);
    lowered
}

/// Keep every argument the lambda's body reads more than once: its parameter
/// is another name for a value the caller's statement made. A fold's owned
/// accumulator is a binding already.
fn hold_arguments(
    cg: &mut Codegen,
    spec: &LambdaSpec<'_>,
    arguments: &[LambdaArg],
    rest: &crate::curry::Groups<'_>,
) -> crate::arc::Reread {
    let body = crate::genfn::applied_body(spec.body, rest.len());
    let named = spec.parameters.iter().zip(arguments);
    named.skip(usize::from(spec.own_first)).fold(
        crate::arc::Reread::default(),
        |held, (parameter, argument)| {
            let values = match argument {
                LambdaArg::Value(value) => vec![value.as_ref()],
                LambdaArg::Inline(lambda) => lambda.captured_values(),
            };
            held.and(crate::arc::hold_argument(cg, body, &parameter.name, values))
        },
    )
}

pub(crate) fn eval_scoped_body(
    cg: &mut Codegen,
    body: &Expr,
    rest: &mut crate::curry::Groups<'_>,
    own_scope: bool,
) -> Result<Value> {
    if own_scope && !matches!(body, Expr::Block { .. }) {
        crate::arc::scope_parameters(cg);
        crate::arc::begin_moves(cg, body, &std::collections::BTreeSet::new());
        let value = crate::curry::apply_groups(cg, body, rest);
        crate::arc::end_moves(cg);
        value
    } else {
        crate::curry::apply_groups(cg, body, rest)
    }
}

/// Bind a lambda's parameters to its argument values, coercing each to the
/// parameter type its signature declares.
fn bind_lambda_params(
    cg: &mut Codegen,
    parameters: &[Parameter],
    values: Vec<LambdaArg>,
    sig: Option<&FnSig>,
    position: Option<Position>,
    own_first: bool,
) -> Result<()> {
    let declared = cg
        .prog
        .lambda_type(cg.source_function.as_deref(), position)
        .cloned();
    for (index, (p, arg)) in parameters.iter().zip(values).enumerate() {
        let raw = match arg {
            LambdaArg::Value(v) => *v,
            LambdaArg::Inline(inline) => {
                drop(cg.inline_lambdas.insert(p.name.clone(), *inline));
                continue;
            }
        };
        bind_lambda_fn_param(cg, &p.name, declared.as_ref(), index, &raw);
        let mark = crate::arc::frame_mark(cg);
        let raw_copy = (own_first && index == 0).then(|| raw.clone());
        let v = match sig.and_then(|s| s.0.get(index)) {
            Some(want) => crate::cast::coerce_semantic_param(cg, raw, want)?,
            None => raw,
        };
        if let Some(orig) = raw_copy {
            own_fold_acc(cg, &p.name, &orig, &v, mark);
        }
        cg.bind(p.name.clone(), typed_param(v, declared.as_ref(), index));
    }
    Ok(())
}

fn own_fold_acc(cg: &mut Codegen, name: &str, raw: &Value, coerced: &Value, mark: usize) {
    if crate::arc::frame_mark(cg) > mark {
        crate::arc::own(cg, raw);
    } else {
        crate::arc::own_named_in_current_frame(cg, name, coerced);
    }
}

/// An argument that reaches a lambda through a generic caller (an inlined
/// `step value` in `carried (outcome, step)`) carries no record type, so the
/// lambda's own inferred parameter type names it; otherwise a field two
/// records declare is quarantined on the untracked receiver (#512).
fn typed_param(mut v: Value, declared: Option<&osprey_types::Type>, index: usize) -> Value {
    if v.inferred_type.is_none()
        && let Some(osprey_types::Type::Fun { params, .. }) = declared
    {
        // A type with an open argument still says what kind of value it is.
        let open = v.known_type().is_none();
        v.inferred_type = params
            .get(index)
            .filter(|ty| match ty {
                osprey_types::Type::Var(_) => false,
                ty => open || !osprey_types::has_type_var(ty),
            })
            .cloned();
    }
    v
}

/// Register a function-typed lambda parameter so a call through it lowers to an
/// indirect call, the way a top-level function's own higher-order parameters are
/// registered ([`crate::lower`]).
///
/// Without this the curried ML head `feeding reading body = handle … in body ()`
/// — whose `body` is a LAMBDA parameter, not a function parameter — lowered
/// `body ()` to a direct call on an `@body` symbol nothing defines, and the
/// program failed at the LINKER. The tupled head `feeding (reading, body)` put
/// the same parameter on the function itself and so always worked
/// [FLAVOR-ML-CURRY], [FLAVOR-IR-EQUIV]. A generic function named as a
/// callback has no lambda type of its own, so there the value says it is a
/// function: `foldList(stages, n, runStage)` called `@stage` the same way.
fn bind_lambda_fn_param(
    cg: &mut Codegen,
    name: &str,
    declared: Option<&osprey_types::Type>,
    index: usize,
    value: &Value,
) {
    let written = match declared {
        Some(osprey_types::Type::Fun { params, .. }) => params.get(index),
        _ => value.inferred_type.as_ref(),
    };
    if let Some(ty @ osprey_types::Type::Fun { .. }) = written {
        cg.bind_fn_local(name, ty.clone());
    }
}

/// Adapt a lambda body's value to the lambda's own inferred signature — the
/// shared tail of beta-reduction ([`apply_lambda_values`]) and kernel
/// extraction ([`crate::gpu_kernel`]), so the two lowerings of one lambda
/// produce the same value by construction [GPU-KERNEL-EXTRACT].
pub(crate) fn fit_lambda_return(
    cg: &mut Codegen,
    value: Value,
    sig: Option<&FnSig>,
) -> Result<Value> {
    // A lambda's return slot is typed by its signature, so a list literal
    // returned through a cell loses the flat tag [`crate::listlit::escaping`].
    let value = crate::listlit::escaping(cg, value);
    match sig {
        Some(signature) => {
            let want = crate::builder::ParamSig {
                ty: signature.1,
                result_inner: signature.2,
                fiber: signature.3.clone(),
                inferred_type: signature.5.clone(),
            };
            crate::cast::coerce_semantic_param(cg, value, &want)
        }
        None => Ok(value),
    }
}
