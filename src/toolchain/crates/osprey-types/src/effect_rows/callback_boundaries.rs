//! C-callback boundary resolution for `[ERR-FIBER]` and `[FFI-CALLBACKS]`.
//! Resolves direct `extern` calls, builtin C-callback slots (`spawnProcess`,
//! `httpListen`), local aliases/lambdas, wrapper lambdas capturing parameters,
//! record-field callbacks, pipes, and fails closed on unresolved dynamic
//! callbacks crossing a C frame.
use super::super::{
    expression_name, ordered_values, type_can_call, walk_children, Analyzer, Callable, CallableEnv,
    Expr, ExprArgs, HashMap, NamedArgument, Position, Summary,
};

/// Shared read-only state for boundary validation: analyzer, effect axis, and
/// per-function parameter-dependent C-callback summaries ([ERR-FIBER]).
pub(in crate::effect_rows) struct BoundaryContext<'a> {
    pub(in crate::effect_rows) analyzer: &'a Analyzer<'a>,
    pub(super) axis: &'a crate::multiplicity::OperationAxis,
    forwarded: HashMap<usize, Summary>,
}

struct CallSite<'a> {
    callee: &'a Expr,
    arguments: &'a [Expr],
    named: &'a [NamedArgument],
    position: Option<Position>,
    scope: &'a [String],
    env: &'a CallableEnv,
}

impl<'a> BoundaryContext<'a> {
    pub(in crate::effect_rows) fn new(
        analyzer: &'a Analyzer<'a>,
        axis: &'a crate::multiplicity::OperationAxis,
    ) -> Self {
        Self {
            analyzer,
            axis,
            forwarded: forwarded_c_callback_summaries(analyzer),
        }
    }

    /// The rows and source positions of invoking each callback (direct, aliased,
    /// wrapper-captured, piped, or forwarded through helpers) handed to C
    /// ([ERR-FIBER]).
    pub(super) fn callback_rows(
        &self,
        expression: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> Vec<(Summary, Option<Position>)> {
        collect_expression_callbacks(self.analyzer, &self.forwarded, expression, scope, env)
    }
}

/// Fixed point over functions: parameter-dependent `Summary` (`parameter_uses`
/// at level 0) of every callback handed to C directly or via wrapper/helper
/// functions ([ERR-FIBER]).
fn forwarded_c_callback_summaries(analyzer: &Analyzer<'_>) -> HashMap<usize, Summary> {
    let mut forwarded: HashMap<usize, Summary> = HashMap::new();
    let max_rounds = analyzer.index.functions.len().saturating_mul(8).max(8);
    for _ in 0..max_rounds {
        let mut changed = false;
        for (id, function) in analyzer.index.functions.iter().enumerate() {
            let env = analyzer.scoped_env(&function.parameters);
            let mut found = Summary::default();
            collect_forwarded_uses(
                analyzer,
                &forwarded,
                function.body,
                &function.scope,
                &env,
                &mut found,
            );
            found.parameter_uses.retain(|use_| use_.level == 0);
            if found.parameter_uses.is_empty() {
                continue;
            }
            let entry = forwarded.entry(id).or_default();
            let before = entry.parameter_uses.len();
            entry.parameter_uses.extend(found.parameter_uses);
            changed |= entry.parameter_uses.len() != before;
        }
        if !changed {
            break;
        }
    }
    forwarded
}

fn collect_forwarded_uses(
    analyzer: &Analyzer<'_>,
    forwarded: &HashMap<usize, Summary>,
    expression: &Expr,
    scope: &[String],
    env: &CallableEnv,
    out: &mut Summary,
) {
    if let Expr::Block {
        statements, value, ..
    } = expression
    {
        let mut local = env.clone();
        for statement in statements {
            if let osprey_ast::Stmt::Let { value, .. }
            | osprey_ast::Stmt::Assignment { value, .. }
            | osprey_ast::Stmt::Expr { value, .. } = statement
            {
                collect_forwarded_uses(analyzer, forwarded, value, scope, &local, out);
                analyzer.statement_environment(statement, scope, &mut local);
            }
        }
        if let Some(value) = value {
            collect_forwarded_uses(analyzer, forwarded, value, scope, &local, out);
        }
        return;
    }
    for (row, _) in collect_expression_callbacks(analyzer, forwarded, expression, scope, env) {
        out.parameter_uses.extend(row.parameter_uses);
    }
    walk_children(expression, |child| {
        collect_forwarded_uses(analyzer, forwarded, child, scope, env, out);
    });
}

fn collect_expression_callbacks(
    analyzer: &Analyzer<'_>,
    forwarded: &HashMap<usize, Summary>,
    expression: &Expr,
    scope: &[String],
    env: &CallableEnv,
) -> Vec<(Summary, Option<Position>)> {
    let position = crate::capability_escape::first_position(expression);
    match expression {
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => call_callbacks(
            analyzer,
            forwarded,
            &CallSite {
                callee: function,
                arguments,
                named: named_arguments,
                position,
                scope,
                env,
            },
        ),
        Expr::Pipe { left, right } => call_callbacks(
            analyzer,
            forwarded,
            &CallSite {
                callee: right,
                arguments: std::slice::from_ref(left.as_ref()),
                named: &[],
                position,
                scope,
                env,
            },
        ),
        _ => Vec::new(),
    }
}

fn call_callbacks(
    analyzer: &Analyzer<'_>,
    forwarded: &HashMap<usize, Summary>,
    site: &CallSite<'_>,
) -> Vec<(Summary, Option<Position>)> {
    if analyzer
        .foreign_totality(site.callee, site.scope, site.env)
        .is_some()
    {
        return extern_callbacks(analyzer, site);
    }
    if let Some(name) = expression_name(site.callee)
        && matches!(site.callee, Expr::Identifier(id) if !site.env.shadowed.contains(id))
    {
        let builtin_rows: Vec<_> = site
            .arguments
            .iter()
            .enumerate()
            .filter(|(idx, _)| crate::builtins::is_c_callback_slot(name, *idx))
            .filter_map(|(_, arg)| {
                let pos = crate::capability_escape::first_position(arg).or(site.position);
                direct_callback_summary(analyzer, arg, site.scope, site.env).map(|row| (row, pos))
            })
            .collect();
        if !builtin_rows.is_empty() {
            return builtin_rows;
        }
    }
    forwarded_call_rows(analyzer, forwarded, site)
}

fn extern_callbacks(
    analyzer: &Analyzer<'_>,
    site: &CallSite<'_>,
) -> Vec<(Summary, Option<Position>)> {
    let name = match site.callee {
        Expr::Path(path) => Some(path.to_string()),
        _ => expression_name(site.callee).map(str::to_owned),
    };
    let signature = name
        .as_deref()
        .and_then(|n| analyzer.extern_signature(site.scope, n));
    let parameters = name
        .as_deref()
        .and_then(|n| analyzer.index.extern_parameters(site.scope, n));
    site.arguments
        .iter()
        .enumerate()
        .map(|(idx, arg)| (Some(idx), arg))
        .chain(site.named.iter().map(|arg| {
            let idx =
                parameters.and_then(|params| params.iter().position(|param| param == &arg.name));
            (idx, &arg.value)
        }))
        .filter(|(idx, arg)| {
            let expected = idx.and_then(|i| signature.and_then(|(params, _)| params.get(i)));
            expected.map_or_else(|| analyzer.may_be_callable(arg), type_can_call)
        })
        .filter_map(|(_, arg)| {
            let pos = crate::capability_escape::first_position(arg).or(site.position);
            direct_callback_summary(analyzer, arg, site.scope, site.env).map(|row| (row, pos))
        })
        .collect()
}

fn forwarded_call_rows(
    analyzer: &Analyzer<'_>,
    forwarded: &HashMap<usize, Summary>,
    site: &CallSite<'_>,
) -> Vec<(Summary, Option<Position>)> {
    let Some((params, template)) = resolve_forwarded_target(analyzer, forwarded, site) else {
        return Vec::new();
    };
    if template.parameter_uses.is_empty() {
        return Vec::new();
    }
    let call_args = analyzer.callsite_arguments(
        site.callee,
        ExprArgs::new(site.arguments),
        site.named,
        site.scope,
        site.env,
    );
    let values = ordered_values(&params, &call_args.positional, &call_args.named);
    let mut specialized = analyzer.substitute_summary_at(template, 0, &values);
    if specialized.unresolved_dynamic_call {
        specialized.diverges = true;
    }
    vec![(specialized, site.position)]
}

fn resolve_forwarded_target(
    analyzer: &Analyzer<'_>,
    forwarded: &HashMap<usize, Summary>,
    site: &CallSite<'_>,
) -> Option<(Vec<String>, Summary)> {
    if let Expr::Lambda {
        parameters, body, ..
    } = site.callee
    {
        let names: Vec<String> = parameters.iter().map(|param| param.name.clone()).collect();
        let env = analyzer.scoped_env(&names);
        let mut found = Summary::default();
        collect_forwarded_uses(analyzer, forwarded, body, site.scope, &env, &mut found);
        found.parameter_uses.retain(|use_| use_.level == 0);
        return Some((names, found));
    }
    let name = if let Expr::Path(path) = site.callee {
        path.to_string()
    } else {
        let id = expression_name(site.callee)?;
        if site.env.shadowed.contains(id) {
            return None;
        }
        id.to_owned()
    };
    let fn_id = analyzer.index.resolve(site.scope, &name)?;
    let template = forwarded.get(&fn_id)?.clone();
    let params = analyzer
        .index
        .functions
        .get(fn_id)
        .map_or_else(Vec::new, |function| function.parameters.clone());
    Some((params, template))
}

fn direct_callback_summary(
    analyzer: &Analyzer<'_>,
    callback: &Expr,
    scope: &[String],
    env: &CallableEnv,
) -> Option<Summary> {
    match analyzer.callable(callback, scope, env) {
        Some(Callable::Unknown) => Some(unresolved_callback_summary()),
        Some(callee) => {
            let mut summary = analyzer.invoke_with_values(callee, &[]);
            if summary.unresolved_dynamic_call {
                summary.diverges = true;
            }
            Some(summary)
        }
        None => {
            if let Some(name) = expression_name(callback)
                && let Some(is_total) = analyzer.index.extern_totality(scope, name)
            {
                return (!is_total).then(|| Summary {
                    diverges: true,
                    ..Summary::default()
                });
            }
            Some(unresolved_callback_summary())
        }
    }
}

fn unresolved_callback_summary() -> Summary {
    Summary {
        diverges: true,
        unresolved_dynamic_call: true,
        ..Summary::default()
    }
}
