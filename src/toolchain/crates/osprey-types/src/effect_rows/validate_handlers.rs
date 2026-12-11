//! Effect row validate handlers.
use super::{
    validate_gpu_kernel, validate_statement_handlers, walk_children, Analyzer, CallableEnv, Expr,
    TypeError,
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
        for arm in arms {
            errors.extend(crate::multiplicity::arm_errors(axis, effect, arm));
            let local = analyzer.handler_arm_env(effect, arm, body, *stage, scope, env);
            let row = analyzer.expression(&arm.body, scope, &local);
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
            errors.extend(finally_control_errors(
                analyzer, axis, cleanup, scope, env, *position,
            ));
        }
        return;
    }
    walk_children(expression, |child| {
        validate_handler_arms(analyzer, axis, child, scope, env, errors);
    });
}

/// A `finally` whose row still needs a control operation could stop early or
/// suspend while it cleans up. Implements [EFFECTS-FINALLY-TOTAL].
fn finally_control_errors(
    analyzer: &Analyzer<'_>,
    axis: &crate::multiplicity::OperationAxis,
    cleanup: &Expr,
    scope: &[String],
    env: &CallableEnv,
    position: Option<osprey_ast::Position>,
) -> Vec<TypeError> {
    let row = analyzer.expression(cleanup, scope, env);
    row.required
        .iter()
        .filter(|need| axis.is_control(&need.effect, &need.operation))
        .map(|need| {
            let (effect, operation) = (&need.effect, &need.operation);
            TypeError::new(format!(
                "The `finally` clause performs `{effect}.{operation}`, a control operation, so cleanup could stop early or suspend. Handle `{effect}` inside the clause, or make `{operation}` a value operation."
            ))
            .with_pos(position)
        })
        .collect()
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
