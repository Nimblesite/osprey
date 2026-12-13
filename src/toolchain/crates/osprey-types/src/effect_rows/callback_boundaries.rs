//! C-callback boundary resolution for `[ERR-FIBER]` and `[FFI-CALLBACKS]`.
//! Resolves direct `extern` calls, builtin C-callback slots (`spawnProcess`,
//! `httpListen`), local aliases/lambdas, wrapper lambdas capturing parameters,
//! record-field callbacks, pipes, and fails closed on unresolved dynamic
//! callbacks crossing a C frame. The same fixed point finds a function handed
//! through helper parameters into a `spawn` body or a `finally` clause.
#[path = "boundary_scan.rs"]
mod boundary_scan;
#[path = "registrar_aliases.rs"]
mod registrar_aliases;
use super::super::{
    expression_name, ordered_values, type_can_call, walk_children, Analyzer, Callable, CallableEnv,
    Expr, ExprArgs, HashMap, NamedArgument, Position, Summary,
};
use boundary_scan::{is_lambda_call, BoundaryScan};
pub(in crate::effect_rows) use registrar_aliases::extern_callable_value;
use registrar_aliases::{forwarded_registrar_callbacks, registrar_callbacks};
use std::collections::BTreeSet;

/// A place no handler follows a function into: a C frame or a new fiber
/// ([ERR-FIBER]), or cleanup that must finish ([EFFECTS-FINALLY-TOTAL]).
#[derive(Clone, Copy)]
pub(super) enum Boundary {
    Callback,
    /// A C callback without a per-request deadline: it may not `div`
    /// ([ERR-FIBER], [ERR-FIBER-SERVER-DEADLINE]).
    UntimedCallback,
    Spawn,
    /// A `spawn` with no deadline that is no daemon worker: it may not `div`.
    UntimedSpawn,
    Finally,
    /// A handler arm: it may not `div`.
    Arm,
}

/// Per-function parameter-dependent summaries of what crosses one boundary.
type Forwarded = HashMap<usize, Summary>;

/// Shared read-only state for boundary validation: analyzer, effect axis, and
/// per-function parameter-dependent summaries for each boundary.
pub(in crate::effect_rows) struct BoundaryContext<'a> {
    pub(in crate::effect_rows) analyzer: &'a Analyzer<'a>,
    pub(super) axis: &'a crate::multiplicity::OperationAxis,
    scan: BoundaryScan,
    forwarded: Forwarded,
    untimed_callbacks: Forwarded,
    spawned: Forwarded,
    untimed: Forwarded,
    finally: Forwarded,
    arms: Forwarded,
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
        let scan = BoundaryScan::new(analyzer);
        Self {
            analyzer,
            axis,
            forwarded: forwarded_summaries(analyzer, &scan, Boundary::Callback),
            untimed_callbacks: forwarded_summaries(analyzer, &scan, Boundary::UntimedCallback),
            spawned: forwarded_summaries(analyzer, &scan, Boundary::Spawn),
            untimed: forwarded_summaries(analyzer, &scan, Boundary::UntimedSpawn),
            finally: forwarded_summaries(analyzer, &scan, Boundary::Finally),
            arms: forwarded_summaries(analyzer, &scan, Boundary::Arm),
            scan,
        }
    }

    /// The rows of calls that hand a function, through helper parameters, into
    /// a `spawn` body or a `finally` clause.
    pub(super) fn forwarded_rows(
        &self,
        boundary: Boundary,
        expression: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> Vec<(Summary, Option<Position>)> {
        let forwarded = match boundary {
            Boundary::Spawn => &self.spawned,
            Boundary::UntimedSpawn => &self.untimed,
            Boundary::Finally => &self.finally,
            Boundary::Arm => &self.arms,
            Boundary::Callback => &self.forwarded,
            Boundary::UntimedCallback => &self.untimed_callbacks,
        };
        if forwarded.is_empty() && !is_lambda_call(expression) {
            return Vec::new();
        }
        let crossing = Crossing {
            analyzer: self.analyzer,
            scan: &self.scan,
            forwarded,
            boundary,
        };
        call_site(expression, scope, env)
            .map_or_else(Vec::new, |site| forwarded_call_rows(&crossing, &site))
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
        let crossing = Crossing {
            analyzer: self.analyzer,
            scan: &self.scan,
            forwarded: &self.forwarded,
            boundary: Boundary::Callback,
        };
        collect_expression_callbacks(&crossing, expression, scope, env)
    }

    /// Callbacks crossing C without a per-request deadline budget: these must
    /// prove termination ([ERR-FIBER], [ERR-FIBER-SERVER-DEADLINE]).
    pub(super) fn untimed_callback_rows(
        &self,
        expression: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> Vec<(Summary, Option<Position>)> {
        let crossing = Crossing {
            analyzer: self.analyzer,
            scan: &self.scan,
            forwarded: &self.untimed_callbacks,
            boundary: Boundary::UntimedCallback,
        };
        collect_expression_callbacks(&crossing, expression, scope, env)
    }
}

/// One boundary's fixed-point state while it is read.
struct Crossing<'a> {
    analyzer: &'a Analyzer<'a>,
    scan: &'a BoundaryScan,
    forwarded: &'a Forwarded,
    boundary: Boundary,
}

/// Worklist fixed point over functions: parameter-dependent `Summary`
/// (`parameter_uses` at level 0) of every function that crosses `boundary`
/// directly or via wrapper/helper functions ([ERR-FIBER]).
fn forwarded_summaries(
    analyzer: &Analyzer<'_>,
    scan: &BoundaryScan,
    boundary: Boundary,
) -> Forwarded {
    let mut forwarded = Forwarded::new();
    let mut queue = scan.seed(analyzer, boundary);
    let mut queued: BTreeSet<usize> = queue.iter().copied().collect();
    let max_visits = analyzer.index.functions.len().saturating_mul(16).max(16);
    let mut visits = 0_usize;
    while let Some(id) = queue.pop_front() {
        let _ = queued.remove(&id);
        visits += 1;
        if visits > max_visits {
            break;
        }
        let Some(function) = analyzer.index.functions.get(id) else {
            continue;
        };
        let env = analyzer.scoped_env(&function.parameters);
        let mut found = Summary::default();
        let crossing = Crossing {
            analyzer,
            scan,
            forwarded: &forwarded,
            boundary,
        };
        collect_forwarded_uses(&crossing, function.body, &function.scope, &env, &mut found);
        found.parameter_uses.retain(|use_| use_.level == 0);
        if found.parameter_uses.is_empty() {
            continue;
        }
        let entry = forwarded.entry(id).or_default();
        let before = entry.parameter_uses.len();
        entry.parameter_uses.extend(found.parameter_uses);
        if entry.parameter_uses.len() != before {
            scan.enqueue_callers(analyzer, id, &mut queued, &mut queue);
        }
    }
    forwarded
}

fn collect_forwarded_uses(
    crossing: &Crossing<'_>,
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
                collect_forwarded_uses(crossing, value, scope, &local, out);
                crossing
                    .analyzer
                    .statement_environment(statement, scope, &mut local);
            }
        }
        if let Some(value) = value {
            collect_forwarded_uses(crossing, value, scope, &local, out);
        }
        return;
    }
    if let Expr::Match { value, arms } = expression {
        collect_forwarded_uses(crossing, value, scope, env, out);
        for (arm, local) in crossing.analyzer.arm_environments(value, arms, scope, env) {
            collect_forwarded_uses(crossing, &arm.body, scope, &local, out);
        }
        return;
    }
    for (row, _) in boundary_rows(crossing, expression, scope, env) {
        out.parameter_uses.extend(row.parameter_uses);
    }
    walk_children(expression, |child| {
        collect_forwarded_uses(crossing, child, scope, env, out);
    });
}

/// What `expression` hands across the crossing's boundary.
fn boundary_rows(
    crossing: &Crossing<'_>,
    expression: &Expr,
    scope: &[String],
    env: &CallableEnv,
) -> Vec<(Summary, Option<Position>)> {
    let crossed = match (crossing.boundary, expression) {
        (Boundary::Callback | Boundary::UntimedCallback, _) => {
            return collect_expression_callbacks(crossing, expression, scope, env);
        }
        (Boundary::Spawn, Expr::Spawn { body, .. }) => vec![body.as_ref()],
        (
            Boundary::UntimedSpawn,
            Expr::Spawn {
                body,
                deadline: None,
            },
        ) if !super::daemon_worker(body) => vec![body.as_ref()],
        (Boundary::Finally, Expr::Handler { finally, .. }) => {
            finally.iter().map(Box::as_ref).collect()
        }
        (Boundary::Arm, Expr::Handler { arms, .. }) => arms.iter().map(|arm| &arm.body).collect(),
        _ => Vec::new(),
    };
    let direct = crossed
        .into_iter()
        .map(|body| (crossing.analyzer.expression(body, scope, env), None));
    let forwarded = call_site(expression, scope, env)
        .map_or_else(Vec::new, |site| forwarded_call_rows(crossing, &site));
    direct.into_iter().chain(forwarded).collect()
}

/// `expression` read as a call, a pipe being one.
fn call_site<'a>(
    expression: &'a Expr,
    scope: &'a [String],
    env: &'a CallableEnv,
) -> Option<CallSite<'a>> {
    let (callee, arguments, named): (&Expr, &[Expr], &[NamedArgument]) = match expression {
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => (function, arguments, named_arguments),
        Expr::Pipe { left, right } => (right, std::slice::from_ref(left.as_ref()), &[]),
        _ => return None,
    };
    let position = crate::capability_escape::first_position(expression);
    Some(CallSite {
        callee,
        arguments,
        named,
        position,
        scope,
        env,
    })
}

fn collect_expression_callbacks(
    crossing: &Crossing<'_>,
    expression: &Expr,
    scope: &[String],
    env: &CallableEnv,
) -> Vec<(Summary, Option<Position>)> {
    call_site(expression, scope, env).map_or_else(Vec::new, |site| call_callbacks(crossing, &site))
}

fn call_callbacks(
    crossing: &Crossing<'_>,
    site: &CallSite<'_>,
) -> Vec<(Summary, Option<Position>)> {
    let analyzer = crossing.analyzer;
    if crossing.scan.has_externs
        && analyzer
            .foreign_totality(site.callee, site.scope, site.env)
            .is_some()
    {
        return extern_callbacks(analyzer, site);
    }
    if let Some(name) = expression_name(site.callee)
        && matches!(site.callee, Expr::Identifier(id) if !site.env.shadowed.contains(id))
    {
        if name == "httpListen"
            && matches!(crossing.boundary, Boundary::UntimedCallback)
            && site.named.iter().any(|arg| arg.name == "deadline")
        {
            return Vec::new();
        }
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
    if crossing.scan.callee_may_be_registrar(analyzer, site)
        && let Some(val) = analyzer.value(site.callee, site.scope, site.env)
        && !val.c_registrar.is_empty()
    {
        return registrar_callbacks(analyzer, site, &val.c_registrar);
    }
    let mut rows = if crossing.forwarded.is_empty() && !matches!(site.callee, Expr::Lambda { .. }) {
        Vec::new()
    } else {
        forwarded_call_rows(crossing, site)
    };
    if crossing.scan.args_may_carry_registrar(analyzer, site) {
        rows.extend(forwarded_registrar_callbacks(crossing, site, 0));
    }
    rows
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
    crossing: &Crossing<'_>,
    site: &CallSite<'_>,
) -> Vec<(Summary, Option<Position>)> {
    let analyzer = crossing.analyzer;
    let Some((params, template)) = resolve_forwarded_target(crossing, site) else {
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
    crossing: &Crossing<'_>,
    site: &CallSite<'_>,
) -> Option<(Vec<String>, Summary)> {
    let analyzer = crossing.analyzer;
    if let Expr::Lambda {
        parameters, body, ..
    } = site.callee
    {
        let names: Vec<String> = parameters.iter().map(|param| param.name.clone()).collect();
        let env = analyzer.scoped_env(&names);
        let mut found = Summary::default();
        collect_forwarded_uses(crossing, body, site.scope, &env, &mut found);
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
    let template = crossing.forwarded.get(&fn_id)?.clone();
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
