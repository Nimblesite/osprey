//! Aliased and forwarded C-callback registration functions ([ERR-FIBER], [FFI-CALLBACKS]).
use super::{call_site, direct_callback_summary, CallSite, Crossing};
use crate::effect_rows::{
    expression_name, ordered_values, type_can_call, value_shapes, walk_children, Analyzer,
    BTreeSet, CCallbackRegistrar, CallArguments, Callable, CallableEnv, Expr, KnownCallable,
    Position, Summary, Value,
};

pub(super) fn registrar_callbacks(
    analyzer: &Analyzer<'_>,
    site: &CallSite<'_>,
    registrar: &CCallbackRegistrar,
) -> Vec<(Summary, Option<Position>)> {
    let positional = site
        .arguments
        .iter()
        .enumerate()
        .filter(|(idx, _)| registrar.slots.contains(idx))
        .map(|(_, arg)| arg);
    let named = site
        .named
        .iter()
        .filter(|arg| registrar.named.contains(&arg.name))
        .map(|arg| &arg.value);
    positional
        .chain(named)
        .filter_map(|arg| {
            let pos = crate::capability_escape::first_position(arg).or(site.position);
            direct_callback_summary(analyzer, arg, site.scope, site.env).map(|row| (row, pos))
        })
        .collect()
}

pub(super) fn forwarded_registrar_callbacks(
    crossing: &Crossing<'_>,
    site: &CallSite<'_>,
    depth: usize,
) -> Vec<(Summary, Option<Position>)> {
    if depth >= 8 {
        return Vec::new();
    }
    let analyzer = crossing.analyzer;
    let call_args = analyzer.callsite_arguments(
        site.callee,
        site.arguments,
        site.named,
        site.scope,
        site.env,
    );
    if !args_carry_registrar(&call_args) {
        return Vec::new();
    }
    let Some((params, body, body_scope)) = resolve_callee_body(analyzer, site) else {
        return Vec::new();
    };
    let values = ordered_values(&params, &call_args.positional, &call_args.named);
    let local = bind_param_values(analyzer, &params, &values);
    let mut found = Vec::new();
    collect_bound_registrar_calls(crossing, body, body_scope, &local, depth + 1, &mut found);
    for (_, pos) in &mut found {
        *pos = site.position.or(*pos);
    }
    found
}

fn args_carry_registrar(call_args: &CallArguments) -> bool {
    call_args
        .positional
        .iter()
        .chain(call_args.named.iter().map(|(_, v)| v))
        .flatten()
        .any(|val| !val.c_registrar.is_empty())
}

fn bind_param_values(
    analyzer: &Analyzer<'_>,
    params: &[String],
    values: &[Option<Value>],
) -> CallableEnv {
    let mut local = analyzer.scoped_env(params);
    for (param, value) in params.iter().zip(values.iter()) {
        if let Some(value) = value {
            drop(local.values.insert(param.clone(), value.clone()));
        }
    }
    local
}

fn resolve_callee_body<'a>(
    analyzer: &'a Analyzer<'a>,
    site: &'a CallSite<'a>,
) -> Option<(Vec<String>, &'a Expr, &'a [String])> {
    if let Expr::Lambda {
        parameters, body, ..
    } = site.callee
    {
        let names = parameters.iter().map(|p| p.name.clone()).collect();
        return Some((names, body, site.scope));
    }
    let name = callee_name(site)?;
    let fn_id = analyzer.index.resolve(site.scope, &name)?;
    let function = analyzer.index.functions.get(fn_id)?;
    Some((function.parameters.clone(), function.body, &function.scope))
}

fn callee_name(site: &CallSite<'_>) -> Option<String> {
    if let Expr::Path(path) = site.callee {
        Some(path.to_string())
    } else {
        let id = expression_name(site.callee)?;
        (!site.env.shadowed.contains(id)).then(|| id.to_owned())
    }
}

fn collect_bound_registrar_calls(
    crossing: &Crossing<'_>,
    expression: &Expr,
    scope: &[String],
    env: &CallableEnv,
    depth: usize,
    out: &mut Vec<(Summary, Option<Position>)>,
) {
    if let Expr::Block {
        statements, value, ..
    } = expression
    {
        walk_block_registrar_calls(
            crossing,
            statements,
            value.as_deref(),
            scope,
            env,
            depth,
            out,
        );
        return;
    }
    if let Some(site) = call_site(expression, scope, env) {
        check_bound_call_site(crossing, &site, depth, out);
    }
    walk_children(expression, |child| {
        collect_bound_registrar_calls(crossing, child, scope, env, depth, out);
    });
}

fn walk_block_registrar_calls(
    crossing: &Crossing<'_>,
    statements: &[osprey_ast::Stmt],
    value: Option<&Expr>,
    scope: &[String],
    env: &CallableEnv,
    depth: usize,
    out: &mut Vec<(Summary, Option<Position>)>,
) {
    let mut local = env.clone();
    for statement in statements {
        if let osprey_ast::Stmt::Let { value, .. }
        | osprey_ast::Stmt::Assignment { value, .. }
        | osprey_ast::Stmt::Expr { value, .. } = statement
        {
            collect_bound_registrar_calls(crossing, value, scope, &local, depth, out);
            crossing
                .analyzer
                .statement_environment(statement, scope, &mut local);
        }
    }
    if let Some(value) = value {
        collect_bound_registrar_calls(crossing, value, scope, &local, depth, out);
    }
}

fn check_bound_call_site(
    crossing: &Crossing<'_>,
    site: &CallSite<'_>,
    depth: usize,
    out: &mut Vec<(Summary, Option<Position>)>,
) {
    if let Some(val) = crossing.analyzer.value(site.callee, site.scope, site.env)
        && !val.c_registrar.is_empty()
    {
        out.extend(registrar_callbacks(
            crossing.analyzer,
            site,
            &val.c_registrar,
        ));
    } else {
        out.extend(forwarded_registrar_callbacks(crossing, site, depth));
    }
}

pub(in crate::effect_rows) fn extern_callable_value(
    analyzer: &Analyzer<'_>,
    scope: &[String],
    name: &str,
    scalar_type: fn(&crate::ty::Type) -> bool,
) -> Option<Value> {
    let parameters = analyzer.index.extern_parameters(scope, name)?;
    let diverges = !analyzer.index.extern_totality(scope, name)?;
    let (params, ret) = analyzer.extern_signature(scope, name)?;
    let slots: BTreeSet<usize> = params
        .iter()
        .enumerate()
        .filter(|(_, ty)| type_can_call(ty))
        .map(|(index, _)| index)
        .collect();
    if !slots.is_empty() {
        let named = slots
            .iter()
            .filter_map(|&index| parameters.get(index).cloned())
            .collect();
        return Some(Value {
            c_registrar: CCallbackRegistrar { slots, named },
            ..Value::default()
        });
    }
    let is_data_value = |ty: &crate::ty::Type| {
        scalar_type(ty)
            || matches!(
                ty,
                crate::ty::Type::Con { name, args }
                    if args.is_empty() && analyzer.instances.data_types.is_data_record(name)
            )
    };
    (params.iter().all(is_data_value) && is_data_value(ret)).then(|| {
        Value::from_callable(Callable::Known(Box::new(KnownCallable {
            parameters: parameters.clone(),
            summary: Summary {
                diverges,
                ..Summary::default()
            },
            returned: value_shapes::value_shape(ret)
                .or_else(|| {
                    crate::effect_rows::data_shapes::data_shape(ret, &analyzer.instances.data_types)
                })
                .map(Box::new),
        })))
    })
}
