//! C-callback boundary resolution for `[ERR-FIBER]` and `[FFI-CALLBACKS]`.
//! Resolves direct `extern` calls, builtin C-callback slots (`spawnProcess`,
//! `httpListen`), local aliases/lambdas, and parameters forwarded through helper
//! functions into C callback slots.
use super::super::{
    expression_name, walk_children, Analyzer, BTreeSet, Callable, CallableEnv, Expr, HashMap,
    Position, Summary,
};

/// Shared read-only state for boundary validation: analyzer, effect axis, and
/// which function parameters flow into a C callback slot ([ERR-FIBER]).
pub(in crate::effect_rows) struct BoundaryContext<'a> {
    pub(in crate::effect_rows) analyzer: &'a Analyzer<'a>,
    pub(super) axis: &'a crate::multiplicity::OperationAxis,
    callback_slots: HashMap<usize, BTreeSet<usize>>,
}

impl<'a> BoundaryContext<'a> {
    pub(in crate::effect_rows) fn new(
        analyzer: &'a Analyzer<'a>,
        axis: &'a crate::multiplicity::OperationAxis,
    ) -> Self {
        Self {
            analyzer,
            axis,
            callback_slots: forwarded_c_callback_slots(analyzer),
        }
    }

    /// The rows and source positions of invoking each callback (lambda, named
    /// function, local alias, or forwarded slot) handed to C ([ERR-FIBER]).
    pub(super) fn callback_rows(
        &self,
        expression: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> Vec<(Summary, Option<Position>)> {
        let call_pos = crate::capability_escape::first_position(expression);
        c_callback_arguments(self.analyzer, &self.callback_slots, scope, env, expression)
            .into_iter()
            .filter_map(|callback| {
                let pos = crate::capability_escape::first_position(callback).or(call_pos);
                self.callback_summary(callback, scope, env)
                    .map(|summary| (summary, pos))
            })
            .collect()
    }

    fn callback_summary(
        &self,
        callback: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> Option<Summary> {
        if let Some(callee @ (Callable::Known(_) | Callable::Alternatives(_))) =
            self.analyzer.callable(callback, scope, env)
        {
            Some(self.analyzer.invoke_with_values(callee, &[]))
        } else {
            let name = expression_name(callback)?;
            (self.analyzer.index.extern_totality(scope, name) == Some(false)).then(|| Summary {
                diverges: true,
                ..Summary::default()
            })
        }
    }
}

/// Fixed point over functions: parameter indices that flow directly or through
/// helper functions into an `extern` or builtin C-callback slot ([ERR-FIBER]).
fn forwarded_c_callback_slots(analyzer: &Analyzer<'_>) -> HashMap<usize, BTreeSet<usize>> {
    let mut slots: HashMap<usize, BTreeSet<usize>> = HashMap::new();
    loop {
        let mut changed = false;
        for (id, function) in analyzer.index.functions.iter().enumerate() {
            let env = analyzer.scoped_env(&function.parameters);
            let mut found = BTreeSet::new();
            collect_forwarded_slots(
                analyzer,
                &slots,
                function.body,
                &function.scope,
                &env,
                &mut found,
            );
            let entry = slots.entry(id).or_default();
            let before = entry.len();
            entry.extend(found);
            changed |= entry.len() != before;
        }
        if !changed {
            return slots;
        }
    }
}

fn collect_forwarded_slots(
    analyzer: &Analyzer<'_>,
    slots: &HashMap<usize, BTreeSet<usize>>,
    expression: &Expr,
    scope: &[String],
    env: &CallableEnv,
    out: &mut BTreeSet<usize>,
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
                collect_forwarded_slots(analyzer, slots, value, scope, &local, out);
                analyzer.statement_environment(statement, scope, &mut local);
            }
        }
        if let Some(value) = value {
            collect_forwarded_slots(analyzer, slots, value, scope, &local, out);
        }
        return;
    }
    for callback in c_callback_arguments(analyzer, slots, scope, env, expression) {
        if let Some(callee) = analyzer.callable(callback, scope, env) {
            record_parameter_slots(&callee, out);
        }
    }
    walk_children(expression, |child| {
        collect_forwarded_slots(analyzer, slots, child, scope, env, out);
    });
}

fn record_parameter_slots(callee: &Callable, out: &mut BTreeSet<usize>) {
    match callee {
        Callable::Parameter {
            level: 0, index, ..
        } => {
            let _ = out.insert(*index);
        }
        Callable::Alternatives(choices) => {
            for choice in choices {
                record_parameter_slots(choice, out);
            }
        }
        _ => {}
    }
}

/// Arguments handed to a C callback boundary: declared `extern` calls, builtin
/// C-callback slots (`spawnProcess`, `httpListen`), or forwarded helper slots.
fn c_callback_arguments<'a>(
    analyzer: &Analyzer<'_>,
    slots: &HashMap<usize, BTreeSet<usize>>,
    scope: &[String],
    env: &CallableEnv,
    expression: &'a Expr,
) -> Vec<&'a Expr> {
    let Expr::Call {
        function,
        arguments,
        named_arguments,
    } = expression
    else {
        return Vec::new();
    };
    let Some(name) = expression_name(function) else {
        return Vec::new();
    };
    if analyzer.index.extern_totality(scope, name).is_some() {
        return arguments
            .iter()
            .chain(named_arguments.iter().map(|arg| &arg.value))
            .collect();
    }
    if matches!(function.as_ref(), Expr::Identifier(id) if !env.shadowed.contains(id)) {
        let builtin_args: Vec<_> = arguments
            .iter()
            .enumerate()
            .filter(|(idx, _)| crate::builtins::is_c_callback_slot(name, *idx))
            .map(|(_, arg)| arg)
            .collect();
        if !builtin_args.is_empty() {
            return builtin_args;
        }
    }
    if env.shadowed.contains(name) {
        return Vec::new();
    }
    let Some(fn_id) = analyzer.index.resolve(scope, name) else {
        return Vec::new();
    };
    let Some(forwarded) = slots.get(&fn_id) else {
        return Vec::new();
    };
    let params = analyzer
        .index
        .functions
        .get(fn_id)
        .map_or(&[][..], |function| function.parameters.as_slice());
    arguments
        .iter()
        .enumerate()
        .filter(|(idx, _)| forwarded.contains(idx))
        .map(|(_, arg)| arg)
        .chain(named_arguments.iter().filter_map(|arg| {
            let idx = params.iter().position(|param| param == &arg.name)?;
            forwarded.contains(&idx).then_some(&arg.value)
        }))
        .collect()
}
