//! Expression calls lowering.
use super::arguments::call_builtin_with_values;
use super::{
    apply_bound_lambda, apply_lambda, arg_exprs, eval_arg, gen_expr, gen_user_call, has_value_form,
    Codegen, CodegenError, Expr, FnSig, LType, NamedArgument, Position, Result, Value,
};

/// One runtime-builtin dispatcher: returns `None` when `name` is not its
/// builtin, so a chain of them falls through to a user call.
type BuiltinDispatch = fn(&mut Codegen, &str, &[Expr], &[NamedArgument]) -> Result<Option<Value>>;

/// The fiber dispatcher predates named arguments and takes none; this adapts it
/// to the shared shape rather than making the table's element type optional.
fn gen_fiber_builtin(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    _named: &[NamedArgument],
) -> Result<Option<Value>> {
    crate::fiber::gen_builtin(cg, name, args)
}

/// Runtime builtin dispatchers IN RESOLUTION ORDER. A bare name shared by the
/// string and collection runtimes resolves on the RECEIVER, so
/// `gen_receiver_directed` must come before the name-keyed string/collection
/// dispatchers — reordering this table changes which builtin a shared name
/// means.
const BUILTIN_DISPATCH: [BuiltinDispatch; 8] = [
    crate::testing::r#gen,
    crate::collections::gen_receiver_directed,
    crate::strings::r#gen,
    crate::collections::r#gen,
    crate::iter::r#gen,
    crate::gpu::r#gen,
    gen_fiber_builtin,
    crate::extern_call::r#gen,
];

pub(crate) fn unapplied(mut expression: &Expr) -> &Expr {
    while let Expr::TypeApply { function, .. } = expression {
        expression = function;
    }
    expression
}

/// The name a call's callee spells, ignoring any type application written on
/// the way to it, or `None` for a call through a computed function value.
pub(crate) fn callee_name(call: &Expr) -> Option<&str> {
    let Expr::Call { function, .. } = call else {
        return None;
    };
    match unapplied(function) {
        Expr::Identifier(name) => Some(name),
        _ => None,
    }
}

#[inline]
pub(crate) fn with_application<R>(
    cg: &mut Codegen,
    function: &Expr,
    position: Option<Position>,
    generate: impl FnOnce(&mut Codegen) -> R,
) -> R {
    let Some(specialized) = application_types(cg, function, position) else {
        return generate(cg);
    };
    let original = std::mem::replace(&mut cg.prog, specialized);
    let previous = cg.application_caller.replace(original);
    let result = generate(cg);
    if let Some(original) = std::mem::replace(&mut cg.application_caller, previous) {
        cg.prog = original;
    }
    result
}

/// The types in force inside the call `function` heads: every application
/// written on the way to the callee specializes that one call, outermost
/// first. They are folded here so the caller recorded for the call's
/// arguments is the real caller, never an outer layer's substitution: a
/// generic call nested in its own argument (`then(then(a, f), g)`) was
/// otherwise lowered under the outer call's types ([TYPE-GENERICS-APPLY]).
fn application_types(
    cg: &Codegen,
    function: &Expr,
    position: Option<Position>,
) -> Option<osprey_types::ProgramTypes> {
    let mut types = None;
    let mut layer = Some((function, position));
    while let Some((callee, position)) = layer {
        let current = types.as_ref().unwrap_or(&cg.prog);
        let bindings = position.and_then(|at| current.applications.get(&(at.line, at.column)));
        if let Some(bindings) = bindings {
            types = Some(current.specialized(&bindings, application_scope(cg, callee)));
        }
        layer = match callee {
            Expr::TypeApply {
                function, position, ..
            } => Some((function.as_ref(), *position)),
            _ => None,
        };
    }
    types
}

/// A call specializes its own body; expanded bindings may also mention other
/// generic functions that must remain free for their later instantiations.
fn application_scope<'a>(cg: &'a Codegen, function: &'a Expr) -> Option<&'a str> {
    match unapplied(function) {
        Expr::Identifier(name) => {
            let name = cg.call_aliases.get(name).unwrap_or(name);
            cg.fn_defs.contains_key(name).then_some(name.as_str())
        }
        _ => None,
    }
}

/// Deferred generic dotted calls select against the instantiated receiver.
/// Binding its value before selecting also guarantees exactly one evaluation.
pub(super) fn gen_method_call(
    cg: &mut Codegen,
    target: &Expr,
    method: &str,
    arguments: &[Expr],
    named: &[NamedArgument],
) -> Result<Value> {
    let receiver = gen_expr(cg, target)?;
    let source = osprey_ast::symbol::demangle(method).unwrap_or_else(|| method.to_owned());
    let field = source.rsplit("::").next().unwrap_or(&source);
    let has_field = receiver
        .inferred_type
        .as_ref()
        .and_then(|ty| cg.prog.field_type(ty, field))
        .is_some()
        || receiver
            .osp_ty
            .as_ref()
            .and_then(|owner| cg.prog.ctors.get(owner))
            .is_some_and(|ctor| ctor.fields.iter().any(|(name, _)| name == field));
    let temporary = osprey_ast::generated_name("method_receiver", 0);
    if has_field {
        crate::arc::share_cell_argument(cg, target, &receiver);
    } else {
        crate::arc::share_cell_argument_for(cg, Some(method), target, &receiver);
    }
    if !has_field
        && !cg.fn_params.contains_key(method)
        && !cg.prog.functions.contains_key(method)
        && !cg.call_aliases.contains_key(method)
        && !cg.module_globals.contains_key(method)
        && cg.lambda_def(method).is_none()
        && cg.lookup(method).is_none()
        && osprey_types::builtin_signature(method).is_none()
    {
        return Err(CodegenError::unsupported("method call"));
    }
    let target = Expr::Identifier(temporary.clone());
    let mut arguments = arguments.to_vec();
    let function = if has_field {
        Expr::FieldAccess {
            target: Box::new(target),
            field: field.to_owned(),
        }
    } else {
        arguments.insert(0, target);
        Expr::Identifier(method.to_owned())
    };
    cg.push_scope();
    cg.bind(temporary, receiver);
    let result = gen_call(cg, &function, &arguments, named);
    cg.pop_scope();
    result
}

pub(super) fn gen_call(
    cg: &mut Codegen,
    function: &Expr,
    arguments: &[Expr],
    named: &[NamedArgument],
) -> Result<Value> {
    gen_call_tail(
        cg,
        function,
        arguments,
        named,
        crate::tco::TailPosition::default(),
    )
}

pub(super) fn gen_call_tail(
    cg: &mut Codegen,
    function: &Expr,
    arguments: &[Expr],
    named: &[NamedArgument],
    is_tail: crate::tco::TailPosition,
) -> Result<Value> {
    if let Expr::TypeApply {
        function, position, ..
    } = function
    {
        return with_application(cg, function, *position, |cg| {
            gen_call_tail(cg, unapplied(function), arguments, named, is_tail)
        });
    }
    // A method call of a builtin names what follows the receiver
    // [CALL-ARGUMENTS]; every other named call of one was placed on elaboration.
    if let Expr::Identifier(name) = function
        && !named.is_empty()
        && !crate::builtin_values::shadowed(cg, name)
    {
        let (mut placed, mut left) = (arguments.to_vec(), named.to_vec());
        osprey_types::place_named(name, &mut placed, &mut left);
        if left.is_empty() {
            return gen_call_tail(cg, function, &placed, &left, is_tail);
        }
    }
    // A directly-applied lambda (`x |> fn(y) => …`, `(fn(y) => …)(x)`) is
    // beta-reduced inline.
    if let Expr::Lambda {
        parameters,
        body,
        position,
        ..
    } = function
    {
        let slots = arg_exprs(arguments, named);
        return apply_lambda(cg, parameters, body, *position, &slots, is_tail);
    }
    // `applyCurried g 3 4` — the callee is an application spine headed by a
    // GENERIC user function, whose intermediate lambdas exist only inside an
    // inlined specialisation and have no closure ABI to materialise
    // [FLAVOR-ML-CURRY]. This runs before the closure-cell path below because
    // that path would build exactly the cell that cannot exist.
    if let Some(v) = crate::curry::try_spine(cg, function, arguments, named, is_tail)? {
        return Ok(v);
    }
    // `makeAdder(5)(3)` — the callee is itself a call producing a function
    // value: evaluate it to a closure handle and call through the cell.
    if let Some(sig) = call_result_sig(cg, function) {
        return call_fn_value(cg, function, Some(&sig), arguments, named, is_tail);
    }
    let Expr::Identifier(ident) = function else {
        // A higher-order callee that is an arbitrary expression — a chained
        // application (`add3(1)(2)(3)`) or a function held in a record field.
        // Recover its signature from the type table and dispatch through the
        // closure cell; fail loudly only when the callee is not a function value.
        let sig = cg
            .callee_fn_type(function)
            .as_ref()
            .and_then(|t| Codegen::fn_value_sig(&cg.prog, t));
        return call_fn_value(cg, function, sig.as_ref(), arguments, named, is_tail);
    };
    // A function-valued parameter (bound while inlining a generic function)
    // redirects to its real callee, so `f(x)` becomes `toString(x)` / `addOne(x)`.
    // The source call still targets a value: preserve its written slots before
    // the known declaration's named-argument path can reorder them.
    // Implements [CALL-ARGUMENTS].
    let aliased_arguments = alias_slot_arguments(cg, ident, arguments, named);
    let (arguments, named) = aliased_arguments
        .as_deref()
        .map_or((arguments, named), |arguments| (arguments, &[]));
    let name: String = cg
        .call_aliases
        .get(ident)
        .cloned()
        .unwrap_or_else(|| ident.clone());
    let name = name.as_str();
    // A lambda literal passed to a call-only parameter of an inlined generic
    // helper beta-reduces directly without closure allocation (#512).
    if let Some(inline) = cg.inline_lambdas.get(name).cloned() {
        let slots = arg_exprs(arguments, named);
        let mut values = Vec::with_capacity(slots.len());
        for arg in slots {
            let v = gen_expr(cg, arg)?;
            crate::arc::share_cell_argument(cg, arg, &v);
            values.push(v);
        }
        return inline.apply(cg, values, is_tail);
    }
    // A call through a function-typed local (`f(x)` where `f` holds a closure
    // cell) goes through the cell FIRST — the cell snapshots captures at
    // creation, the one capture semantics. The beta-reduction fast path below
    // only serves lambdas that never materialized as a value.
    if let Some(v) = crate::genfn::try_indirect(cg, name, arguments, named, is_tail)? {
        return Ok(v);
    }
    // A let-bound lambda with no materialized cell is inlined at its call site.
    if let Some((params, body, position)) = cg.lambda_def(name).cloned() {
        let slots = arg_exprs(arguments, named);
        return apply_bound_lambda(cg, name, &params, &body, position, &slots, is_tail.inside());
    }
    if cg.extern_params.contains_key(name) {
        return gen_user_call(
            cg,
            name,
            arguments,
            named,
            crate::tco::TailPosition::default(),
        );
    }
    let pure_call = crate::arc::can_elide_cell_pins_for_call(cg, name, arguments, named);
    crate::arc::with_elided_cell_pin(cg, pure_call, |cg| match name {
        // Every intrinsic with a value form — print, toString, the float and
        // integer builtins — lowers through the one table the iterator
        // callbacks use, so a direct call and `gpuMap(toFloat)` agree.
        // A source declaration of the same name wins ([BUILTIN-MIN-MAX-SHADOWING]).
        name if has_value_form(name) && !crate::builtin_values::shadowed(cg, name) => {
            gen_value_form_builtin(cg, name, arguments, named)
        }
        // Runtime builtins take precedence over a same-named user function: the
        // names below are reserved. Each dispatcher returns `None` when the name
        // is not its builtin, so the chain falls through to a user call.
        _ => {
            for dispatch in BUILTIN_DISPATCH {
                if let Some(v) = dispatch(cg, name, arguments, named)? {
                    return Ok(v);
                }
            }
            // A generic user function is specialised by inlining its body with
            // the concrete argument types at this call site.
            if let Some(v) = crate::genfn::try_inline(cg, name, arguments, named, &[], is_tail)? {
                return Ok(v);
            }
            gen_user_call(cg, name, arguments, named, is_tail)
        }
    })
}

/// A value-form builtin called with argument expressions: the operands are
/// evaluated in call order, an integer builtin's operands keep their width
/// [BUILTIN-BITWISE], and the shared value form does the lowering.
fn gen_value_form_builtin(
    cg: &mut Codegen,
    name: &str,
    arguments: &[Expr],
    named: &[NamedArgument],
) -> Result<Value> {
    let integer = crate::arithmetic::is_word_builtin(name) || is_binary_integer_builtin(name);
    let mut values = Vec::new();
    for argument in arg_exprs(arguments, named) {
        let value = gen_expr(cg, argument)?;
        values.push(if integer && !matches!(value.ty, LType::Num(_)) {
            crate::cast::coerce_to(cg, value, LType::I64)?
        } else {
            value
        });
    }
    call_builtin_with_values(cg, name, &values)
        .unwrap_or_else(|| Err(CodegenError::invalid(format!("{name} has no value form"))))
}

/// Normalize a value call before an inlining alias exposes a declaration's
/// formal parameter names. The implicit UFCS receiver stays before its values.
fn alias_slot_arguments(
    cg: &Codegen,
    name: &str,
    arguments: &[Expr],
    named: &[NamedArgument],
) -> Option<Vec<Expr>> {
    (!named.is_empty() && cg.call_aliases.contains_key(name)).then(|| {
        arguments
            .iter()
            .chain(named.iter().map(|argument| &argument.value))
            .cloned()
            .collect()
    })
}

fn call_result_sig(cg: &Codegen, function: &Expr) -> Option<FnSig> {
    let Expr::Call {
        function: inner, ..
    } = function
    else {
        return None;
    };
    let Expr::Identifier(name) = &**inner else {
        return None;
    };
    cg.call_result_fn_type(name)
        .as_ref()
        .and_then(|ty| Codegen::fn_value_sig(&cg.prog, ty))
}

/// Call through an evaluated function value: lower the callee expression to a
/// closure handle, coerce the arguments to the signature's parameter types,
/// and call through the cell.
fn call_fn_value(
    cg: &mut Codegen,
    callee: &Expr,
    sig: Option<&FnSig>,
    arguments: &[Expr],
    named: &[NamedArgument],
    is_tail: crate::tco::TailPosition,
) -> Result<Value> {
    let handle = gen_expr(cg, callee)?;
    crate::arc::share_cell_argument(cg, callee, &handle);
    // Generic constructor layouts retain erased field templates. The loaded
    // closure carries its instantiated type, including float returns and the
    // function types of callback parameters.
    let semantic = handle.inferred_type.as_ref();
    let actual = semantic.and_then(|ty| Codegen::fn_value_sig(&cg.prog, ty));
    let sig = actual
        .as_ref()
        .or(sig)
        .ok_or_else(|| CodegenError::unsupported("indirect / higher-order call"))?;
    let slots: Vec<_> = match semantic {
        Some(osprey_types::Type::Fun { params, .. }) => params
            .iter()
            .map(|ty| Codegen::fn_value_sig(&cg.prog, ty))
            .collect(),
        _ => Vec::new(),
    };
    let exprs = arg_exprs(arguments, named);
    let values = exprs
        .iter()
        .enumerate()
        .map(|(i, expr)| eval_arg(cg, None, expr, slots.get(i).and_then(Option::as_ref), false))
        .collect::<Result<Vec<_>>>()?;
    cg.tail.position = is_tail.inside();
    let mut result = crate::closure::cell_call_values(cg, &handle.operand, sig, values)?;
    if let Some(osprey_types::Type::Fun { ret, .. }) = semantic {
        result.inferred_type = Some((**ret).clone());
    }
    Ok(result)
}

pub(super) fn is_binary_integer_builtin(name: &str) -> bool {
    matches!(
        name,
        "intDiv"
            | "checkedAdd"
            | "checkedSub"
            | "checkedMul"
            | "wrapAdd"
            | "wrapSub"
            | "wrapMul"
            | "satAdd"
            | "satSub"
            | "satMul"
    )
}
