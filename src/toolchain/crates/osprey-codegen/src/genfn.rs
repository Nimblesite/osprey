//! Generic calls inline within a bounded expansion budget. Closed first-order
//! calls then reuse emitted instantiations instead of duplicating nested bodies.
//! Higher-order calls retain inline aliases and indirect closure dispatch.

mod inline_lambda;
pub(crate) use inline_lambda::{called_only, inline_argument, tail_calls_param, InlineLambda};

use crate::builder::Codegen;
use crate::error::Result;
use crate::expr::gen_expr;
use crate::llty::Value;
use osprey_ast::{Expr, NamedArgument, Parameter};

const INLINE_EXPANSION_BUDGET: usize = 64;

/// Specialize a generic call without exposing its caller's lexical bindings.
/// Implements [TYPE-GENERICS-FN].
pub(crate) fn try_inline(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    named: &[NamedArgument],
    rest: &[crate::curry::ArgGroup<'_>],
    is_tail: bool,
) -> Result<Option<Value>> {
    if cg.is_local_binding(name) {
        return Ok(None);
    }
    if cg.inlining.contains(name) {
        return recursive_inline(cg, name, args, named, rest);
    }
    let Some((params, body, _)) = cg.fn_defs.get(name).cloned() else {
        return Ok(None);
    };
    let value = match (crate::monofn::calls_itself(name, &body), rest.is_empty()) {
        (true, true) => specialize_at(cg, name, &params, &body, args, named),
        (true, false) => Ok(None),
        (false, _) => expand_call(cg, name, &params, &body, args, named, rest, is_tail),
    }?;
    Ok(value.map(|value| {
        if cg.tail.jumped {
            value
        } else {
            checked_return(cg, name, rest, value)
        }
    }))
}

/// A whole call's value carries the return type the checker resolved for
/// `name` when that type is concrete and the lowered value has none of its
/// own — concrete as the ABI sees it, so an open `Result` error channel,
/// which is always a message, does not count ([`crate::types::abi_shape_concrete`]).
/// An inlined body that ends in a phi over a constructed `Success` and a
/// mutually recursive specialisation merges to a bare `Result` block, and a
/// field read off its payload — a field two records declare — was then
/// quarantined although the checker had named the record
/// ([TYPE-FIELD-ACCESS-NON-RECORD], [TYPE-GENERICS-FN]). A partial
/// application (`rest` non-empty) returns a function, not this type.
fn checked_return(
    cg: &Codegen,
    name: &str,
    rest: &[crate::curry::ArgGroup<'_>],
    mut value: Value,
) -> Value {
    if !rest.is_empty() || value.inferred_type.is_some() {
        return value;
    }
    let Some(ty) = cg.prog.return_type(name) else {
        return value;
    };
    if !crate::types::abi_shape_concrete(ty) {
        return value;
    }
    if value.result_inner.is_some() && value.payload_owner.is_none() {
        value.payload_owner = crate::types::result_payload_owner(&cg.prog, ty);
    }
    value.inferred_type = Some(ty.clone());
    value
}

/// Mutual recursion closes on the symbol registered before its body is lowered.
fn recursive_inline(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    named: &[NamedArgument],
    rest: &[crate::curry::ArgGroup<'_>],
) -> Result<Option<Value>> {
    match (cg.fn_defs.get(name).cloned(), rest.is_empty()) {
        (Some((params, body, _)), true) => specialize_at(cg, name, &params, &body, args, named),
        _ => Err(recursive_without_signature(name)),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "expansion threads call args and tail flag"
)]
fn expand_call(
    cg: &mut Codegen,
    name: &str,
    params: &[Parameter],
    body: &Expr,
    args: &[Expr],
    named: &[NamedArgument],
    rest: &[crate::curry::ArgGroup<'_>],
    is_tail: bool,
) -> Result<Option<Value>> {
    let share =
        rest.is_empty() && (share_instantiation(cg, name) || owning_instantiation(cg, name));
    cg.inline_expansions += 1;
    if !share {
        cg.cov_hit_inline_fn(name);
    }
    // Caller arguments precede both the lexical barrier and recursion guard.
    let lowered = lower_inline_args(
        cg,
        name,
        params,
        applied_body(body, rest.len()),
        args,
        named,
    )?;
    finish_expansion(cg, name, params, body, lowered, rest, share, is_tail)
}

#[expect(
    clippy::too_many_arguments,
    reason = "expansion threads lowered args and tail flag"
)]
fn finish_expansion(
    cg: &mut Codegen,
    name: &str,
    params: &[Parameter],
    body: &Expr,
    lowered: Vec<InlineArg>,
    rest: &[crate::curry::ArgGroup<'_>],
    share: bool,
    is_tail: bool,
) -> Result<Option<Value>> {
    if share {
        if let Some(values) = shareable_values(&lowered) {
            return crate::monofn::specialize_values(cg, name, params, body, values).map(Some);
        }
        cg.cov_hit_inline_fn(name);
    }
    inline_body(cg, name, params, body, lowered, rest, is_tail).map(Some)
}

/// Under compile-time ownership a generic function that owns a parameter is
/// emitted as a real function, which can take the reference its caller gives
/// [MEM-OWNERSHIP-STATIC-PARAMETERS].
fn owning_instantiation(cg: &Codegen, name: &str) -> bool {
    cg.ownership.on
        && crate::arc::owns_a_parameter(cg, name)
        && crate::monofn::instantiable(cg, name)
}

fn share_instantiation(cg: &Codegen, name: &str) -> bool {
    cg.inline_expansions >= INLINE_EXPANSION_BUDGET
        && cg
            .prog
            .param_types(name)
            .zip(cg.prog.return_type(name))
            .is_some_and(|(params, ret)| {
                params
                    .iter()
                    .chain(std::iter::once(ret))
                    .all(closed_first_order)
            })
}

fn closed_first_order(ty: &osprey_types::Type) -> bool {
    use osprey_types::Type;
    match ty {
        Type::Var(_) | Type::Fun { .. } => false,
        // Error always carries a string; its phantom type cannot expand IR.
        Type::Con { name, args } if name == osprey_types::names::RESULT => {
            args.first().is_none_or(closed_first_order)
        }
        Type::Con { name, .. }
            if name == osprey_types::names::FIBER || name == osprey_types::names::CHANNEL =>
        {
            false
        }
        Type::Con { args, .. } => args.iter().all(closed_first_order),
        Type::Record { fields, .. } => fields.values().all(closed_first_order),
        Type::Union { variants, .. } => variants.iter().all(closed_first_order),
    }
}

fn shareable_values(arguments: &[InlineArg]) -> Option<Vec<Value>> {
    arguments
        .iter()
        .map(|argument| match argument {
            InlineArg::Value(value, None) => Some(value.as_ref().clone()),
            InlineArg::Alias(_) | InlineArg::Lambda(_) | InlineArg::Value(_, Some(_)) => None,
        })
        .collect()
}

/// Emit (or reuse) the instantiation `name` selected by this call's value
/// arguments, then call it. Shared by direct self-recursion and by the
/// mutual-recursion re-entry above.
fn specialize_at(
    cg: &mut Codegen,
    name: &str,
    params: &[Parameter],
    body: &Expr,
    args: &[Expr],
    named: &[NamedArgument],
) -> Result<Option<Value>> {
    let exprs = pair_args(params, args, named)
        .into_iter()
        .map(|(_, a)| a)
        .collect::<Vec<_>>();
    crate::monofn::specialize(cg, name, params, body, &exprs).map(Some)
}

fn recursive_without_signature(name: &str) -> crate::error::CodegenError {
    crate::error::CodegenError::unsupported(format!(
        "`{name}` is recursive but its signature is not fully inferred; \
         annotate its parameters and return type so it is emitted as a real function"
    ))
}

fn inline_body(
    cg: &mut Codegen,
    name: &str,
    params: &[Parameter],
    body: &Expr,
    lowered: Vec<InlineArg>,
    rest: &[crate::curry::ArgGroup<'_>],
    is_tail: bool,
) -> Result<Value> {
    let own_scope = cg.ownership.on && rest.is_empty() && crate::arc::owns_a_parameter(cg, name);
    if own_scope {
        for (index, argument) in lowered.iter().enumerate() {
            if crate::arc::owns_parameter(cg, name, index)
                && let InlineArg::Value(v, _) = argument
            {
                crate::arc::give_one_argument(cg, v);
            }
        }
    }
    let mut groups = crate::curry::Groups::file_scoped(cg, rest);
    cg.cell_vars = crate::effects::captured_mut_vars(body);
    let _ = cg.inlining.insert(name.to_string());
    if own_scope {
        crate::arc::push_frame(cg, crate::arc::FrameKind::Scope);
    }
    let result = crate::arc::sealed_moves(cg, |cg| {
        cg.within_source_function(name, |cg| {
            let lower = |cg: &mut Codegen| {
                for (index, (parameter, argument)) in params.iter().zip(lowered).enumerate() {
                    let owned = own_scope && crate::arc::owns_parameter(cg, name, index);
                    bind_inline_arg(cg, parameter, argument, owned);
                }
                cg.tail.position = is_tail;
                let out = eval_inline_body(cg, body, &mut groups, own_scope);
                cg.tail.position = false;
                out
            };
            if own_scope {
                crate::arc::with_unscoped_parameters(cg, lower)
            } else {
                lower(cg)
            }
        })
    });
    if own_scope {
        crate::arc::leave_scope_preserving(cg, result.as_ref().ok(), cg.tail.jumped);
    }
    groups.restore(cg);
    result.and_then(|value| {
        if cg.tail.jumped {
            Ok(value)
        } else {
            inline_result(cg, name, value, rest.is_empty())
        }
    })
}

fn eval_inline_body(
    cg: &mut Codegen,
    body: &Expr,
    groups: &mut crate::curry::Groups<'_>,
    own_scope: bool,
) -> Result<Value> {
    if own_scope && !matches!(body, Expr::Block { .. }) {
        crate::arc::scope_parameters(cg);
        crate::arc::begin_moves(cg, body, &std::collections::BTreeSet::new());
        let out = crate::curry::apply_groups(cg, body, groups);
        crate::arc::end_moves(cg);
        out
    } else {
        crate::curry::apply_groups(cg, body, groups)
    }
}

fn inline_result(cg: &mut Codegen, name: &str, value: Value, final_group: bool) -> Result<Value> {
    let returns_result = cg.prog.return_type(name).is_some_and(|ty| {
        matches!(ty, osprey_types::Type::Con { name, .. } if name == osprey_types::names::RESULT)
    });
    if returns_result && final_group && value.result_inner.is_none() {
        let inner = value.ty;
        crate::result::make_ok(cg, value, inner)
    } else {
        Ok(value)
    }
}

/// Re-lay a PLACEHOLDER `Result` argument onto the success slot inference gave
/// the parameter.
///
/// A bare `Error { message: m }` has no success value, so its block is built
/// with `m`'s own type in slot 0 and marked a placeholder
/// ([`crate::aggregate`]). Handed straight to an inlined generic body, the
/// `Success { value }` arm then binds that arbitrary slot: `resultScore(Error {
/// message: "x" })` matched a `string` success against an `int` error arm, the
/// arms disagreed, and the whole `match` collapsed to a discarded value that
/// printed `0` — a silently wrong answer, not a diagnostic. Implements
/// [ERR-PAYLOAD].
fn relaid_placeholder(
    cg: &mut Codegen,
    v: Value,
    declared: Option<&osprey_types::Type>,
) -> Result<Value> {
    let Some(inner) = declared.and_then(crate::types::result_inner) else {
        return Ok(v);
    };
    if !v.result_inner_is_placeholder || v.result_inner == Some(inner) {
        return Ok(v);
    }
    crate::result::repack_to_inner(cg, v, inner)
}

/// One inlined-call argument, already lowered in the caller's scope: either the
/// callee a bare name stands for (so the parameter stays callable) or a value
/// paired with the function type to register for it.
pub(crate) enum InlineArg {
    Alias(String),
    Lambda(Box<InlineLambda>),
    Value(Box<Value>, Option<osprey_types::Type>),
}

/// The body a curried spine's later `groups` reach: each consumes one leading
/// lambda by beta-reduction, so a parameter called only inside those lambdas
/// is still only called ([FLAVOR-ML-CURRY]).
fn applied_body(mut body: &Expr, groups: usize) -> &Expr {
    for _ in 0..groups {
        match body {
            Expr::Lambda { body: inner, .. } => body = inner,
            _ => break,
        }
    }
    body
}

/// Lower every argument of an inlined call in the CALLER's scope, in call
/// order.
fn lower_inline_args(
    cg: &mut Codegen,
    name: &str,
    params: &[Parameter],
    callee_body: &Expr,
    args: &[Expr],
    named: &[NamedArgument],
) -> Result<Vec<InlineArg>> {
    let declared = cg.prog.param_types(name).map(<[_]>::to_vec);
    cg.with_caller_types(|cg| {
        pair_args(params, args, named)
            .into_iter()
            .enumerate()
            .map(|(i, (p, a))| {
                lower_inline_arg(
                    cg,
                    name,
                    callee_body,
                    p,
                    a,
                    declared.as_ref().and_then(|d| d.get(i)),
                )
            })
            .collect()
    })
}

/// Lower one inlined-call argument: a bare callee name becomes a call alias;
/// a lambda literal passed to a call-only parameter beta-reduces inline (#512);
/// anything else lowers to a value.
fn lower_inline_arg(
    cg: &mut Codegen,
    callee: &str,
    callee_body: &Expr,
    p: &Parameter,
    a: &Expr,
    declared: Option<&osprey_types::Type>,
) -> Result<InlineArg> {
    if let Some(inline) = inline_argument(cg, callee_body, &p.name, a) {
        return Ok(InlineArg::Lambda(Box::new(inline)));
    }
    if let Some(value) = crate::closure::adapted_argument(cg, a, declared)? {
        return Ok(value);
    }
    if let Some(callee) = alias_target(cg, a) {
        return Ok(InlineArg::Alias(callee));
    }
    let v = gen_expr(cg, a)?;
    crate::arc::share_cell_argument_for(cg, Some(callee), a, &v);
    let v = if p
        .ty
        .as_ref()
        .is_some_and(|ty| ty.name == osprey_types::names::RESULT)
        && v.result_inner.is_none()
    {
        let inner = v.ty;
        crate::result::make_ok(cg, v, inner)?
    } else {
        relaid_placeholder(cg, v, declared)?
    };
    let v = string_word(cg, v, declared)?;
    let mut v = crate::anybox::erased_argument(cg, v, p)?;
    // The value an inlined body pattern-matches must know its own INSTANCE of
    // a generic union: the literal alone carries only the erased layout, so a
    // `Tree<string>` destructured inside `all@string` bound its payload as the
    // raw storage word and the string read back as an int (#278). The declared
    // parameter type — resolved per call site by the checker's application —
    // is that instance; an emitted function's parameters get the same through
    // [`crate::monofn`]'s `ParamSig`.
    v.inferred_type = v.inferred_type.or_else(|| declared.cloned());
    let function_type = v
        .inferred_type
        .as_ref()
        .filter(|ty| matches!(ty, osprey_types::Type::Fun { .. }))
        .cloned()
        .or_else(|| crate::stmt::fn_result_type(cg, a));
    Ok(InlineArg::Value(Box::new(v), function_type))
}

/// A machine word whose declared parameter type is `string` is the string's
/// pointer: a payload read through a slot whose element type was erased, such
/// as `mapGet` on a map reached through an unannotated record parameter. Left a
/// word, the inlined body compared it with a string as a number (#401).
fn string_word(cg: &mut Codegen, v: Value, declared: Option<&osprey_types::Type>) -> Result<Value> {
    let string = declared.is_some_and(|ty| crate::types::ltype_of(ty) == crate::llty::LType::Str);
    if string && v.ty == crate::llty::LType::I64 && v.result_inner.is_none() {
        crate::cast::coerce_to(cg, v, crate::llty::LType::Str)
    } else {
        Ok(v)
    }
}

/// Bind one already-lowered argument to its parameter inside the inlined body's
/// scope.
fn bind_inline_arg(cg: &mut Codegen, p: &Parameter, arg: InlineArg, owned: bool) {
    match arg {
        InlineArg::Alias(callee) => {
            drop(cg.call_aliases.insert(p.name.clone(), callee));
        }
        InlineArg::Lambda(inline) => {
            drop(cg.inline_lambdas.insert(p.name.clone(), *inline));
        }
        InlineArg::Value(v, fn_ty) => {
            if let Some(ty) = fn_ty {
                cg.bind_fn_local(&p.name, ty);
            }
            if owned {
                crate::arc::own_named_in_current_frame(cg, &p.name, &v);
            }
            cg.bind(p.name.clone(), *v);
        }
    }
}

/// Pair parameters with their argument expressions — named arguments matched by
/// name, otherwise positional.
fn pair_args<'a>(
    params: &'a [Parameter],
    args: &'a [Expr],
    named: &'a [NamedArgument],
) -> Vec<(&'a Parameter, &'a Expr)> {
    if named.is_empty() {
        params.iter().zip(args).collect()
    } else {
        params
            .iter()
            .enumerate()
            .filter_map(|(index, p)| {
                args.get(index)
                    .or_else(|| named.iter().find(|n| n.name == p.name).map(|n| &n.value))
                    .map(|argument| (p, argument))
            })
            .collect()
    }
}

/// When an argument is a bare name that is a callee (a function/builtin) rather
/// than a bound value or a nullary constructor, return the callee it stands for
/// so the parameter can redirect calls to it. A forwarded parameter of an
/// enclosing inline is itself an alias: it resolves to that callee, not to its
/// own name, which no symbol defines (#280).
fn alias_target(cg: &Codegen, arg: &Expr) -> Option<String> {
    match arg {
        Expr::Identifier(n)
            if cg.lookup(n).is_none()
                && !cg.is_ctor(n)
                && (cg.lambda_def(n).is_some() || !value_binding(cg, n)) =>
        {
            Some(cg.call_aliases.get(n).cloned().unwrap_or_else(|| n.clone()))
        }
        _ => None,
    }
}

/// Whether `name` is a file-scope or handler-promoted binding holding a VALUE.
///
/// Absence from `lookup` does not mean "a bare callee name". Two ordinary
/// bindings are deliberately not scope-bound: a `mut` a handler arm reads,
/// which [EFFECTS-HANDLER-STATE] promotes to a heap cell, and a file-scope
/// binding read from inside a function body, which lives in its module global
/// ([`crate::globals`]). Reading either as a callee aliased it as a function,
/// and codegen then demanded a signature the author never wrote. A global that
/// really does hold a function keeps aliasing, which is what `let g = identity`
/// needs.
fn value_binding(cg: &Codegen, name: &str) -> bool {
    cg.cell_slots.contains_key(name)
        || (cg.module_globals.contains_key(name) && crate::globals::fn_type(cg, name).is_none())
}

/// If `name` is a function-typed local (a higher-order parameter or a let-bound
/// function value), lower `f(x)` to a closure call: extract the fnptr from the
/// cell `name` holds and call it with the cell as env ([`crate::closure`]).
pub(crate) fn try_indirect(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    named: &[NamedArgument],
) -> Result<Option<Value>> {
    // A function value reached through a module global has no entry in this
    // frame's tables; its ABI comes from the global's inferred type instead
    // ([`crate::globals`]).
    let Some(sig) = cg.fn_ptr_locals.get(name).cloned().or_else(|| {
        crate::globals::fn_type(cg, name)
            .as_ref()
            .and_then(|t| Codegen::fn_value_sig(&cg.prog, t))
    }) else {
        return Ok(None);
    };
    let local = cg.cell_read(name).or_else(|| cg.lookup(name));
    let Some(handle) = local.or_else(|| crate::globals::read(cg, name)) else {
        return Ok(None);
    };
    crate::arc::share_cell_callee(cg, name, &handle);
    let exprs = crate::expr::arg_exprs(args, named);
    crate::closure::cell_call_exprs(cg, &handle.operand, &sig, &exprs).map(Some)
}

#[cfg(test)]
pub(crate) mod tests {
    use osprey_types::{names, Type};

    #[test]
    fn first_order_result_sharing_ignores_the_phantom_error_channel() {
        let result = Type::con(names::RESULT, vec![Type::con("Term", vec![]), Type::Var(0)]);
        assert!(super::closed_first_order(&result));
    }

    #[test]
    fn result_sharing_still_requires_a_concrete_first_order_success_value() {
        let unresolved = Type::con(names::RESULT, vec![Type::Var(0), Type::Var(1)]);
        let closure = Type::Fun {
            params: vec![],
            ret: Box::new(Type::con(names::INT, vec![])),
        };
        let higher_order = Type::con(names::RESULT, vec![closure, Type::Var(0)]);
        let fiber = Type::con(names::FIBER, vec![Type::con(names::STRING, vec![])]);
        assert!(!super::closed_first_order(&unresolved));
        assert!(!super::closed_first_order(&higher_order));
        assert!(!super::closed_first_order(&fiber));
    }
    pub(crate) fn fanout_helpers() -> String {
        use std::fmt::Write;
        (1..=8).fold(String::new(), |mut source, depth| {
            let previous = if depth == 1 {
                "leaf".into()
            } else {
                format!("l{}", depth - 1)
            };
            writeln!(
                source,
                "fn l{depth}(x) = \"${{{previous}(x)}}${{{previous}(x)}}\""
            )
            .expect("in-memory source");
            source
        })
    }

    #[test]
    fn result_fanout_shares_after_budget_and_preserves_higher_order_calls() {
        let source = format!(
            "fn leaf(x) = x\n{}fn checked(x) = Success {{ value: trim(x) }}\nfn apply(f, x) = f(x)\nlet warm = l8(\"z\")\nlet a = checked(\" one \")\nlet b = checked(\" two \")\nlet c = apply(|x| => x + \"!\", \"three\")\nprint(\"${{warm}} ${{a ?: \"error\"}} ${{b ?: \"error\"}} ${{c}}\")\n",
            fanout_helpers()
        );
        let parsed = osprey_syntax::parse_program_for_path("result-fanout.osp", &source);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        let ir = crate::compile_program(&parsed.program).expect("Result fanout must compile");
        let definitions = symbol_lines(&ir, "define ", "@checked$mono");
        let calls = symbol_lines(&ir, "call ", "@checked$mono");
        assert_eq!(definitions, 1, "one shared checked body: {ir}");
        assert_eq!(calls, 2, "both calls reuse the same checked body: {ir}");
        assert!(
            !ir.contains("@apply$mono"),
            "higher-order aliases remain inline: {ir}"
        );
    }

    fn symbol_lines(ir: &str, operation: &str, symbol: &str) -> usize {
        ir.lines()
            .filter(|line| line.contains(operation) && line.contains(symbol))
            .count()
    }
}
