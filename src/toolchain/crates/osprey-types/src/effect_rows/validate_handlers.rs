//! Effect row validate handlers.
use super::{
    validate_gpu_kernel, validate_statement_handlers, walk_children, Analyzer, CallableEnv, Expr,
    Summary, TypeError,
};

pub(super) fn validate_handler_arms(
    analyzer: &Analyzer<'_>,
    axis: &crate::multiplicity::OperationAxis,
    expression: &Expr,
    scope: &[String],
    env: &CallableEnv,
    errors: &mut Vec<TypeError>,
) {
    validate_gpu_kernel(analyzer, expression, scope, env, errors);
    if let Expr::Block {
        statements, value, ..
    } = expression
    {
        let mut local = env.clone();
        validate_statement_handlers(analyzer, axis, statements, scope, &mut local, errors);
        if let Some(value) = value {
            validate_handler_arms(analyzer, axis, value, scope, &local, errors);
        }
        return;
    }
    if let Expr::Handler {
        effect,
        arms,
        body,
        return_clause,
        finally,
        stage,
        position,
        ..
    } = expression
    {
        let site = super::handlers::HandlerSite::new(effect, arms, body, *position, *stage);
        let arm_envs = analyzer.handler_arm_envs(&site, scope, env);
        for (arm, local) in arms.iter().zip(arm_envs) {
            errors.extend(crate::multiplicity::arm_errors(axis, effect, arm));
            let row = analyzer.expression(&arm.body, scope, &local);
            if row.diverges {
                let place = format!("The handler arm `{effect}.{}`", arm.operation);
                errors.push(TypeError::new(div_message(&place)).with_pos(arm.position));
            }
            if stage.is_compile_time() && !row.runtime_builtins.is_empty() {
                errors.push(
                    TypeError::new(format!(
                        "static handler arm `{effect}.{}` requires runtime builtins: {}",
                        arm.operation,
                        row.runtime_builtins
                            .into_iter()
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                    .with_pos(arm.position),
                );
            }
            // An arm performing its OWN operation forwards the request to the
            // enclosing handler — the arm's requirements stay obligations of
            // the region around this handler, which is exactly how a handler
            // delegates part of an interface outward. With no outer handler the
            // requirement survives to program entry and is reported there as an
            // unhandled operation. Implements [EFFECTS-STATIC-DISCHARGE].
            validate_handler_arms(analyzer, axis, &arm.body, scope, &local, errors);
        }
        if stage.is_compile_time() {
            validate_static_escape(analyzer, expression, scope, env, errors);
        }
        let body_env = env.under_handler(effect, arms, *stage);
        validate_handler_arms(analyzer, axis, body, scope, &body_env, errors);
        for clause in return_clause.iter().chain(finally) {
            validate_handler_arms(analyzer, axis, clause, scope, env, errors);
        }
        if let Some(cleanup) = finally {
            let at = Crossing {
                analyzer,
                axis,
                scope,
                env,
            };
            let row = at.row(cleanup);
            if row.diverges {
                errors
                    .push(TypeError::new(div_message("The `finally` clause")).with_pos(*position));
            }
            errors.extend(at.control_errors(&row, *position, finally_message));
        }
        return;
    }
    let at = Crossing {
        analyzer,
        axis,
        scope,
        env,
    };
    if let Expr::Spawn { body, .. } = expression {
        errors.extend(at.control_errors(&at.row(body), None, spawn_message));
    }
    for row in callback_rows(&at, expression) {
        if row.diverges {
            errors.push(TypeError::new(div_message("The C callback")));
        }
        errors.extend(at.control_errors(&row, None, callback_message));
    }
    walk_children(expression, |child| {
        validate_handler_arms(analyzer, axis, child, scope, env, errors);
    });
}

/// What a boundary check reads the crossing expression's row with.
struct Crossing<'a, 'b> {
    analyzer: &'a Analyzer<'b>,
    axis: &'a crate::multiplicity::OperationAxis,
    scope: &'a [String],
    env: &'a CallableEnv,
}

impl Crossing<'_, '_> {
    fn row(&self, expression: &Expr) -> Summary {
        self.analyzer.expression(expression, self.scope, self.env)
    }

    /// A control operation still needed where no handler can follow: one in
    /// `finally` could stop cleanup early or suspend it
    /// ([EFFECTS-FINALLY-TOTAL]); one in a `spawn` body or a C callback would
    /// reach for a handler on another fiber or through a C frame ([ERR-FIBER]).
    fn control_errors(
        &self,
        row: &Summary,
        position: Option<osprey_ast::Position>,
        message: fn(&str, &str) -> String,
    ) -> Vec<TypeError> {
        row.required
            .iter()
            .filter(|need| self.axis.is_control(&need.effect, &need.operation))
            .map(|need| TypeError::new(message(&need.effect, &need.operation)).with_pos(position))
            .collect()
    }
}

/// The rows of invoking each named function or capture-free lambda an
/// `extern` call hands to C ([FFI-CALLBACKS]).
fn callback_rows(at: &Crossing<'_, '_>, expression: &Expr) -> Vec<Summary> {
    let Expr::Call {
        function,
        arguments,
        ..
    } = expression
    else {
        return Vec::new();
    };
    let Expr::Identifier(name) = function.as_ref() else {
        return Vec::new();
    };
    if at.analyzer.index.extern_totality(at.scope, name).is_none() {
        return Vec::new();
    }
    arguments
        .iter()
        .filter_map(|callback| invoked(at, callback))
        .map(|call| at.row(&call))
        .collect()
}

/// `callback(0, …)`: a call of the callback with one placeholder per
/// parameter, whose row is what C may run.
fn invoked(at: &Crossing<'_, '_>, callback: &Expr) -> Option<Expr> {
    let arity = match callback {
        Expr::Lambda { parameters, .. } => parameters.len(),
        Expr::Identifier(name) => {
            let id = at.analyzer.index.resolve(at.scope, name)?;
            at.analyzer.index.functions.get(id)?.parameters.len()
        }
        _ => return None,
    };
    Some(Expr::Call {
        function: Box::new(callback.clone()),
        arguments: vec![Expr::Integer(0); arity],
        named_arguments: Vec::new(),
    })
}

/// Handler arms, `finally` and C callbacks must finish: none may carry `div`
/// ([ERR-DEADLINE]).
fn div_message(place: &str) -> String {
    format!(
        "{place} may run forever: Osprey cannot prove that the code it calls terminates. Move that work out of it, or call only code that terminates (an `extern` declared `![]`)."
    )
}

fn finally_message(effect: &str, operation: &str) -> String {
    format!(
        "The `finally` clause performs `{effect}.{operation}`, a control operation, so cleanup could stop early or suspend. Handle `{effect}` inside the clause, or make `{operation}` a value operation."
    )
}

fn callback_message(effect: &str, operation: &str) -> String {
    format!(
        "The C callback performs `{effect}.{operation}`, a control operation, but no handler crosses a C frame. Handle `{effect}` inside the callback, or make `{operation}` a value operation."
    )
}

fn spawn_message(effect: &str, operation: &str) -> String {
    format!(
        "The `spawn` body performs `{effect}.{operation}`, a control operation, but no handler crosses into the new fiber. Handle `{effect}` inside the `spawn` body, or make `{operation}` a value operation."
    )
}

/// Anchor each error reported since `from` that has no position of its own at
/// the statement or function that holds it ([TYPE-ERROR-LOCATED]).
pub(super) fn anchor_since(
    errors: &mut [TypeError],
    from: usize,
    position: Option<osprey_ast::Position>,
) {
    for error in errors.iter_mut().skip(from) {
        error.position = error.position.or(position);
    }
}

// Fail closed rather than bind future operations to the construction handler.
// The lowering pass cannot yet re-specialize an escaping callable at invocation.
// Implements [EFFECTS-STATIC-DISCHARGE], [STAGE-LOWER-ORDER].
fn validate_static_escape(
    analyzer: &Analyzer<'_>,
    expression: &Expr,
    scope: &[String],
    env: &CallableEnv,
    errors: &mut Vec<TypeError>,
) {
    let escaped = escaping_operations(analyzer, expression, scope, env);
    if let Expr::Handler {
        effect, position, ..
    } = expression
        && !escaped.is_empty()
    {
        errors.push(escape_error(effect, &escaped, *position));
    }
}

fn escaping_operations(
    analyzer: &Analyzer<'_>,
    expression: &Expr,
    scope: &[String],
    env: &CallableEnv,
) -> Vec<String> {
    let Expr::Handler {
        effect,
        arms,
        position,
        ..
    } = expression
    else {
        return Vec::new();
    };
    let Some(value) = analyzer.value(expression, scope, env) else {
        return Vec::new();
    };
    let arguments =
        analyzer.instance_arguments(effect, *position, &analyzer.instances.handlers, "handler");
    latent_operations(&value)
        .into_iter()
        .filter(|required| {
            required.effect == osprey_ast::effect_name::base(effect)
                && required.arguments == arguments
                && arms.iter().any(|arm| arm.operation == required.operation)
        })
        .map(|required| super::requirement_name(&required))
        .collect()
}

/// A reusable handler may receive its computation only at a later call site.
/// Carry the handler's boundary through symbolic return projections until
/// substitution reveals the actual closure, iterator, or aggregate.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct StaticEscape {
    effect: String,
    location: (u32, u32),
    pub(super) operations: super::Requirements,
}

impl Analyzer<'_> {
    fn record_deferred_error(&self, (line, column): (u32, u32), error: TypeError) {
        let key = (line, column, error.message.clone());
        drop(
            self.index
                .deferred_errors
                .borrow_mut()
                .insert(key, error.with_pos(Some(super::Position { line, column }))),
        );
    }

    pub(super) fn mark_static_result(
        &self,
        site: &super::handlers::HandlerSite<'_>,
        value: &mut super::Value,
    ) {
        let Some(pos) = site.position else { return };
        let args = self.instance_arguments(
            site.effect,
            site.position,
            &self.instances.handlers,
            "handler",
        );
        let operations = site
            .arms
            .iter()
            .map(|arm| super::Requirement::new(site.effect, &arm.operation, args.clone()))
            .collect();
        mark_symbolic_result(
            value,
            &StaticEscape {
                effect: site.effect.to_owned(),
                location: (pos.line, pos.column),
                operations,
            },
        );
    }

    pub(super) fn resolve_static_escape(
        &self,
        mut value: super::Value,
        boundary: &StaticEscape,
    ) -> super::Value {
        let escaped: Vec<_> = latent_operations(&value)
            .iter()
            .filter(|required| boundary.operations.contains(&required.unmasked()))
            .map(super::requirement_name)
            .collect();
        if !escaped.is_empty() {
            self.record_deferred_error(
                boundary.location,
                escape_error(&boundary.effect, &escaped, None),
            );
        }
        mark_symbolic_result(&mut value, boundary);
        value
    }
}

fn mark_symbolic_result(value: &mut super::Value, boundary: &StaticEscape) {
    for child in value.container_children_mut() {
        mark_symbolic_result(child, boundary);
    }
    match &mut value.callable {
        Some(super::Callable::Parameter { projection, .. }) => {
            let step = super::Projection::StaticEscape(Box::new(boundary.clone()));
            if projection.last() != Some(&step) {
                projection.push(step);
            }
        }
        Some(super::Callable::Alternatives(choices)) => {
            super::provenance::map_alternatives(choices, |branch| {
                mark_symbolic_result(branch, boundary);
            });
        }
        Some(super::Callable::Known(known)) => {
            if let Some(returned) = &mut known.returned {
                mark_symbolic_result(returned, boundary);
            }
        }
        _ => {}
    }
}

fn escape_error(effect: &str, escaped: &[String], position: Option<super::Position>) -> TypeError {
    TypeError::new(format!("static handler `{effect}` returns deferred work requiring {}; escaping static work requires invocation-time specialization, which is not implemented", escaped.join(", "))).with_pos(position)
}

fn latent_operations(value: &super::Value) -> super::Requirements {
    // Lazy iterator callbacks run when consumed, after this handler may have
    // ended. Quarantine their escape as well as ordinary closures until
    // invocation-time specialization preserves [STAGE-LOWER-ORDER].
    let mut operations = value.deferred.required.clone();
    if let Some(super::Callable::Alternatives(choices)) = &value.callable {
        for choice in choices {
            operations.extend(latent_operations(&super::Value::from_callable(
                choice.clone(),
            )));
        }
    }
    if let Some(super::Callable::Known(callable)) = &value.callable {
        operations.extend(callable.summary.required.iter().cloned());
        if let Some(returned) = &callable.returned {
            operations.extend(latent_operations(returned));
        }
    }
    for nested in value.nested() {
        operations.extend(latent_operations(nested));
    }
    operations
}
