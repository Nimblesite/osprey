//! Preserve application types and lexical bindings when selecting callbacks.
use super::{invoke, Callback, Codegen, CodegenError, Expr, Result};
use crate::closure::forwarding_body;
use crate::expr::{apply_fold_lambda_values, gen_expr};
use crate::llty::{LType, Value};

/// Resolve known local bodies; computed and module-stored values retain cells.
pub(crate) fn of(cg: &mut Codegen, expr: &Expr) -> Result<Callback> {
    applied(cg, expr, expr)
}

/// [`of`] for `expr` reached through the applications `callee` writes on the
/// way to it: a generic declaration's callback calls `callee` itself, so the
/// checker's bindings for this use specialise every element's call.
fn applied(cg: &mut Codegen, expr: &Expr, callee: &Expr) -> Result<Callback> {
    match expr {
        Expr::TypeApply {
            function, position, ..
        } if !file_lambda(cg, function) => {
            crate::expr::with_application(cg, function, *position, |cg| {
                applied(cg, function, callee)
            })
        }
        Expr::Identifier(_) if file_lambda(cg, expr) => value(cg, expr),
        Expr::Identifier(name) => identifier(cg, name, callee),
        Expr::Lambda { .. } => lambda(cg, expr),
        _ => value(cg, expr),
    }
}

fn lambda(cg: &Codegen, expr: &Expr) -> Result<Callback> {
    let Expr::Lambda {
        parameters,
        body,
        position,
        ..
    } = expr
    else {
        return Err(CodegenError::invalid("callback lambda expected"));
    };
    let definition = (parameters.clone(), (**body).clone(), *position);
    Ok(known_lambda(cg, definition, None))
}

/// The concrete inferred type of a lambda callback's `index`-th parameter;
/// `None` for a named or computed callback, or a still-generic lambda.
pub(crate) fn param_type(
    cg: &Codegen,
    callback: &Callback,
    index: usize,
) -> Option<osprey_types::Type> {
    let (Callback::Lambda(.., position) | Callback::Closed(.., position)) = callback else {
        return None;
    };
    let declared = cg
        .prog
        .lambda_type(cg.source_function.as_deref(), *position)?;
    let osprey_types::Type::Fun { params, .. } = declared else {
        return None;
    };
    params
        .get(index)
        .filter(|ty| !osprey_types::has_type_var(ty))
        .cloned()
}

pub(crate) fn is_scalar_type(ty: &osprey_types::Type) -> bool {
    !osprey_types::has_type_var(ty)
        && !crate::types::is_managed(ty)
        && matches!(crate::types::ltype_of(ty), LType::Num(_) | LType::I1)
}

fn sig_is_scalar(sig: &crate::builder::FnSig) -> bool {
    matches!(sig.1, LType::Num(_) | LType::I1) && sig.2.is_none()
}

/// Whether `callback` is statically known to return a scalar (number or bool,
/// never a managed pointer, `Result`, `any`, or unspecialized type variable) (#565).
pub(crate) fn returns_scalar(cg: &Codegen, callback: &Callback) -> bool {
    match callback {
        Callback::Named(name) => cg
            .prog
            .return_type(name)
            .cloned()
            .or_else(|| match osprey_types::builtin_function_type(name)? {
                osprey_types::Type::Fun { ret, .. } => Some(*ret),
                _ => None,
            })
            .is_some_and(|ty| is_scalar_type(&ty)),
        Callback::Lambda(_, _, sig, pos) | Callback::Closed(_, _, _, sig, pos) => {
            if let Some(osprey_types::Type::Fun { ret, .. }) =
                cg.prog.lambda_type(cg.source_function.as_deref(), *pos)
            {
                return is_scalar_type(ret);
            }
            sig.as_ref().is_some_and(sig_is_scalar)
        }
        Callback::Local(_, sig) | Callback::Value(_, sig) => sig_is_scalar(sig),
        Callback::Extracted(_) => true,
    }
}

fn identifier(cg: &mut Codegen, name: &str, callee: &Expr) -> Result<Callback> {
    if let Some(sig) = cg.fn_ptr_locals.get(name) {
        return Ok(Callback::Local(name.to_string(), sig.clone()));
    }
    if let Some(target) = cg
        .call_aliases
        .get(name)
        .filter(|target| *target != name)
        .cloned()
    {
        return of(cg, &Expr::Identifier(target));
    }
    if let Some(definition) = cg.lambda_def(name).cloned() {
        return Ok(bound_lambda(cg, name, definition, callee));
    }
    module_global(cg, name).unwrap_or_else(|| Ok(named(cg, name, callee)))
}

/// The lambda that a `let` calls `name`, at the types of this use.
fn bound_lambda(
    cg: &mut Codegen,
    name: &str,
    definition: crate::builder::LambdaDef,
    callee: &Expr,
) -> Callback {
    if typed_by_use(cg, definition.2) {
        return forwarded_lambda(cg, name, definition.0.len(), callee);
    }
    known_lambda(cg, definition, cg.lambda_envs.get(name).cloned())
}

/// Whether the lambda at `position` has no single type but the one that this
/// use of it applies.
fn typed_by_use(cg: &mut Codegen, position: Option<osprey_ast::Position>) -> bool {
    cg.application_caller.is_some()
        && cg.with_caller_types(|cg| {
            cg.prog
                .lambda_type(cg.source_function.as_deref(), position)
                .is_some_and(osprey_types::has_type_var)
        })
}

/// A lambda whose uses differ in type is called as `fn(a) => callee(a)` would
/// be, like a generic declaration ([`named`]): its body is lowered after the
/// applications of this use have ended, and read a `float` as an `int` (#995).
/// Implements [TYPE-GENERICS-APPLY].
fn forwarded_lambda(cg: &mut Codegen, name: &str, arity: usize, callee: &Expr) -> Callback {
    let env = crate::closure::capture(cg, std::iter::once(name.to_owned()).collect());
    let (parameters, body) = forwarding_body(&format!("{name}$argument"), arity, callee.clone());
    Callback::Closed(env, parameters, body, None, None)
}

/// A function-valued module global is called through its closure cell: the
/// name has no emitted symbol of its own, so a named callback would link to
/// a `declare` no `define` ever produced. Implements
/// [MODULES-FILE-SCOPE-BINDING], [TYPE-GENERICS-FN].
fn module_global(cg: &mut Codegen, name: &str) -> Option<Result<Callback>> {
    let sig = crate::globals::fn_type(cg, name)
        .as_ref()
        .and_then(|ty| Codegen::fn_value_sig(&cg.prog, ty))?;
    crate::globals::read(cg, name).map(|handle| Ok(Callback::Value(handle.operand, sig)))
}

fn known_lambda(
    cg: &Codegen,
    (params, body, position): crate::builder::LambdaDef,
    env: Option<crate::closure::Environment>,
) -> Callback {
    let sig = crate::expr::inline_sig(cg, position);
    match env {
        Some(env) => Callback::Closed(env, params, body, sig, position),
        None => Callback::Lambda(params, body, sig, position),
    }
}

/// A generic declaration named as a callback is called as `fn(a) => callee(a)`
/// would be, behind a lexical barrier: each element is an ordinary generic call
/// under the applications `callee` carries. Inlining the body directly lowered
/// it after those applications had ended, at its unresolved scheme, so a record
/// built there was read through another layout (#393). Implements
/// [BUILTIN-ITER-CALLBACK], [TYPE-GENERICS-FN].
///
/// A declaration whose body can name itself again takes the same route: its
/// own walk would otherwise be expanded inside itself without end, while an
/// ordinary call specialises the recursion once.
fn named(cg: &Codegen, name: &str, callee: &Expr) -> Callback {
    match cg.fn_defs.get(name) {
        Some((params, ..))
            if matches!(callee, Expr::TypeApply { .. })
                || crate::monofn::reaches_itself(cg, name) =>
        {
            let (parameters, body) =
                forwarding_body(&format!("{name}$argument"), params.len(), callee.clone());
            Callback::Closed(
                crate::closure::Environment::default(),
                parameters,
                body,
                None,
                None,
            )
        }
        // A bare name (an inlined parameter's alias) has no bindings to carry:
        // its body inlines at each element, typed by the element's own value.
        Some((params, body, position)) => Callback::Closed(
            crate::closure::Environment::default(),
            params.clone(),
            cg.cov_inline_body(body.as_ref().clone(), *position),
            None,
            None,
        ),
        None => eta_builtin(cg, name).unwrap_or_else(|| Callback::Named(name.to_string())),
    }
}

/// A builtin with no value form has no emitted symbol either, so naming it as
/// a callback lowers it as `fn(a) => builtin(a)` would: an ordinary builtin
/// call per element. `None` for every other name.
fn eta_builtin(cg: &Codegen, name: &str) -> Option<Callback> {
    if crate::builtin_values::shadowed(cg, name) || crate::expr::has_value_form(name) {
        return None;
    }
    let osprey_types::Type::Fun { params, .. } = osprey_types::builtin_function_type(name)? else {
        return None;
    };
    let (parameters, body) = forwarding_body(
        &format!("{name}$argument"),
        params.len(),
        Expr::Identifier(name.to_string()),
    );
    Some(Callback::Lambda(parameters, body, None, None))
}

fn file_lambda(cg: &Codegen, expr: &Expr) -> bool {
    let Expr::Identifier(name) = expr else {
        return false;
    };
    cg.file_lambdas
        .get(name)
        .is_some_and(|file| cg.lambda_def(name) == Some(file))
}

fn value(cg: &mut Codegen, expr: &Expr) -> Result<Callback> {
    let sig = cg
        .callee_fn_type(expr)
        .as_ref()
        .and_then(|ty| Codegen::fn_value_sig(&cg.prog, ty))
        .ok_or_else(|| {
            CodegenError::unsupported("iterator callback must be a function name or lambda")
        })?;
    let handle = gen_expr(cg, expr)?;
    Ok(Callback::Value(handle.operand, sig))
}

/// Apply `combine(acc_val, elem)`, owning a managed accumulator as a named
/// binding for inline lambdas so earlier borrows (`mapGet(m, w)`) allow a
/// last-use move (`mapSet(m, w, v)`), while same-statement multi-reads
/// (`either(c, listAppend(acc, x), acc)`) still borrow safely
/// [GC-ARC-PERCEUS] [MEM-OWNERSHIP-STATIC-SHARING].
pub(super) fn invoke_fold_step(
    cg: &mut Codegen,
    cb: &Callback,
    acc_val: Value,
    elem: Value,
) -> Result<Value> {
    let owned = acc_val.ty.is_managed_ptr();
    match cb {
        Callback::Lambda(params, body, sig, position) if owned && !params.is_empty() => {
            apply_fold_lambda_values(
                cg,
                params,
                body,
                vec![acc_val, elem],
                sig.as_ref(),
                *position,
            )
        }
        Callback::Closed(env, params, body, sig, position) if owned && !params.is_empty() => {
            crate::closure::within_env(cg, env, body, |cg| {
                apply_fold_lambda_values(
                    cg,
                    params,
                    body,
                    vec![acc_val, elem],
                    sig.as_ref(),
                    *position,
                )
            })
        }
        _ => {
            if owned {
                crate::arc::own(cg, &acc_val);
            }
            invoke(cg, cb, vec![acc_val, elem])
        }
    }
}

/// Keep a named step's type application active until its body is emitted,
/// exposing the step itself to the ownership proof [GC-ARC-PERCEUS].
pub(super) fn with_step<T>(
    cg: &mut Codegen,
    step: &Expr,
    lower: impl FnOnce(&mut Codegen, &Expr) -> Result<T>,
) -> Result<T> {
    if let Expr::TypeApply {
        function, position, ..
    } = step
        && matches!(function.as_ref(), Expr::Identifier(_))
    {
        return crate::expr::with_application(cg, function, *position, |cg| lower(cg, function));
    }
    lower(cg, step)
}
