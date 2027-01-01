//! Effect row validate handlers.
#[path = "callback_boundaries.rs"]
mod callback_boundaries;
use callback_boundaries::Boundary;
pub(super) use callback_boundaries::{extern_callable_value, BoundaryContext};

use super::{
    validate_gpu_kernel, validate_statement_handlers, walk_children, Analyzer, CallableEnv, Expr,
    Summary, TypeError,
};

pub(super) fn validate_handler_arms(
    context: &BoundaryContext<'_>,
    expression: &Expr,
    scope: &[String],
    env: &CallableEnv,
    errors: &mut Vec<TypeError>,
) {
    let analyzer = context.analyzer;
    validate_gpu_kernel(analyzer, expression, scope, env, errors);
    if let Expr::Block {
        statements,
        value,
        position,
    } = expression
    {
        let mut local = env.clone();
        validate_statement_handlers(context, statements, scope, &mut local, errors);
        if let Some(value) = value {
            let reported = errors.len();
            validate_handler_arms(context, value, scope, &local, errors);
            anchor_since(errors, reported, *position);
        }
        return;
    }
    if matches!(expression, Expr::Handler { .. }) {
        validate_handler_site(context, expression, scope, env, errors);
        return;
    }
    if let Expr::Match { value, arms } = expression {
        validate_handler_arms(context, value, scope, env, errors);
        for (arm, local) in analyzer.arm_environments(value, arms, scope, env) {
            validate_handler_arms(context, &arm.body, scope, &local, errors);
        }
        return;
    }
    validate_crossings(context, expression, scope, env, errors);
    walk_children(expression, |child| {
        validate_handler_arms(context, child, scope, env, errors);
    });
}

/// A `handle` expression: its arms must finish and keep their multiplicity,
/// a static handler stays static, and its `finally` crosses nothing.
fn validate_handler_site(
    context: &BoundaryContext<'_>,
    expression: &Expr,
    scope: &[String],
    env: &CallableEnv,
    errors: &mut Vec<TypeError>,
) {
    let (analyzer, axis) = (context.analyzer, context.axis);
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
        // The body sees every cell an arm reassigns, as the row analysis does.
        let (flowed, arm_envs) = analyzer.handler_body_env(&site, scope, env);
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
            validate_handler_arms(context, &arm.body, scope, &local, errors);
        }
        if stage.is_compile_time() {
            validate_static_escape(analyzer, expression, scope, env, errors);
        }
        let body_env = flowed.under_handler(effect, arms, *stage);
        validate_handler_arms(context, body, scope, &body_env, errors);
        for clause in return_clause.iter().chain(finally) {
            validate_handler_arms(context, clause, scope, env, errors);
        }
        if let Some(cleanup) = finally {
            let at = Crossing {
                context,
                scope,
                env,
            };
            let row = at.row(cleanup);
            let cleanup_pos = crate::capability_escape::first_position(cleanup).or(*position);
            if row.diverges {
                errors.push(
                    TypeError::new(div_message("The `finally` clause")).with_pos(cleanup_pos),
                );
            }
            errors.extend(at.crossing_errors(&row, cleanup_pos, FINALLY));
        }
    }
}

/// A `spawn`, a C callback, or a call handing a function across one of them
/// or into a `finally` clause or handler arm ([ERR-FIBER], [ERR-DEADLINE]).
fn validate_crossings(
    context: &BoundaryContext<'_>,
    expression: &Expr,
    scope: &[String],
    env: &CallableEnv,
    errors: &mut Vec<TypeError>,
) {
    let at = Crossing {
        context,
        scope,
        env,
    };
    if let Expr::Spawn { body, deadline } = expression {
        let pos = crate::capability_escape::first_position(body);
        let row = at.row(body);
        if row.diverges && deadline.is_none() && !daemon_worker(body) {
            errors.push(TypeError::new(UNTIMED_DIV_SPAWN).with_pos(pos));
        }
        errors.extend(at.crossing_errors(&row, pos, SPAWN));
    }
    for (row, pos) in context.callback_rows(Boundary::Callback, expression, scope, env) {
        errors.extend(at.control_errors(&row, pos, callback_message));
    }
    for (row, pos) in context.callback_rows(Boundary::ForeignCallback, expression, scope, env) {
        errors.extend(at.value_errors(&row, pos, foreign_callback_message));
    }
    for (row, pos) in context.callback_rows(Boundary::UntimedCallback, expression, scope, env) {
        if row.diverges {
            errors.push(TypeError::new(div_message("The C callback")).with_pos(pos));
        }
    }
    for (boundary, place) in [(Boundary::Spawn, SPAWN), (Boundary::Finally, FINALLY)] {
        for (row, pos) in context.forwarded_rows(boundary, expression, scope, env) {
            errors.extend(at.crossing_errors(&row, pos, place));
        }
    }
    let finally_div = div_message(FINALLY.0);
    let arm_div = div_message("A handler arm");
    for (boundary, message) in [
        (Boundary::UntimedSpawn, UNTIMED_DIV_SPAWN),
        (Boundary::Finally, finally_div.as_str()),
        (Boundary::Arm, arm_div.as_str()),
    ] {
        let rows = context.forwarded_rows(boundary, expression, scope, env);
        errors.extend(
            rows.into_iter()
                .filter(|(row, _)| row.diverges && !row.unresolved_dynamic_call)
                .map(|(_, pos)| TypeError::new(message).with_pos(pos)),
        );
    }
}

/// What a boundary check reads the crossing expression's row with.
struct Crossing<'a, 'b> {
    context: &'a BoundaryContext<'b>,
    scope: &'a [String],
    env: &'a CallableEnv,
}

impl Crossing<'_, '_> {
    fn row(&self, expression: &Expr) -> Summary {
        self.context
            .analyzer
            .expression(expression, self.scope, self.env)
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
        self.needs(row, position, message, true)
    }

    /// A value operation still needed where C holds nothing but a code pointer:
    /// C may call it after the handler has ended ([FFI-CALLBACKS]).
    fn value_errors(
        &self,
        row: &Summary,
        position: Option<osprey_ast::Position>,
        message: fn(&str, &str) -> String,
    ) -> Vec<TypeError> {
        self.needs(row, position, message, false)
    }

    fn needs(
        &self,
        row: &Summary,
        position: Option<osprey_ast::Position>,
        message: fn(&str, &str) -> String,
        control: bool,
    ) -> Vec<TypeError> {
        row.required
            .iter()
            .filter(|need| self.context.axis.is_control(&need.effect, &need.operation) == control)
            .map(|need| TypeError::new(message(&need.effect, &need.operation)).with_pos(position))
            .collect()
    }

    /// [`Self::control_errors`], failing closed on a call whose effects Osprey
    /// cannot see, such as a function read out of a list ([ERR-FIBER]).
    fn crossing_errors(
        &self,
        row: &Summary,
        position: Option<osprey_ast::Position>,
        (place, message): Place,
    ) -> Vec<TypeError> {
        let unseen = row
            .unresolved_dynamic_call
            .then(|| TypeError::new(unseen_message(place)).with_pos(position));
        self.control_errors(row, position, message)
            .into_iter()
            .chain(unseen)
            .collect()
    }
}

/// A boundary's name in messages and its control-operation message.
type Place = (&'static str, fn(&str, &str) -> String);
const SPAWN: Place = ("The `spawn` body", spawn_message);
const FINALLY: Place = ("The `finally` clause", finally_message);

fn unseen_message(place: &str) -> String {
    format!(
        "{place} calls a function whose effects Osprey cannot see, so a control operation could cross it. Call a named function, or pass the function in as a parameter."
    )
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
        "The C callback performs `{effect}.{operation}`, a control operation, but no handler crosses a C frame. Handle `{effect}` inside the callback."
    )
}

fn foreign_callback_message(effect: &str, operation: &str) -> String {
    format!(
        "The C callback performs `{effect}.{operation}`, but C can call it when no handler for `{effect}` is left. Handle `{effect}` inside the callback."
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
    value.update_children_if(
        |child| super::tree_guards::has_symbolic_escape_target(child, boundary),
        |child| mark_symbolic_result(child, boundary),
    );
    match &mut value.callable {
        Some(super::Callable::Parameter { projection, .. }) => {
            let step = super::Projection::StaticEscape(Box::new(boundary.clone()));
            if projection.last() != Some(&step) {
                projection.push(step);
            }
        }
        Some(super::Callable::Alternatives(choices)) => {
            super::provenance::map_alternatives(choices, |b| mark_symbolic_result(b, boundary));
        }
        Some(super::Callable::Known(known)) => mark_known_result(known, boundary),
        _ => {}
    }
}

fn mark_known_result(known: &mut super::Shared<super::KnownCallable>, b: &StaticEscape) {
    let needs = |r: &super::Value| super::tree_guards::has_symbolic_escape_target(r, b);
    known.update_if(
        |k| k.returned.as_deref().is_some_and(needs),
        |k| super::shared_tree::update_opt(&mut k.returned, needs, |r| mark_symbolic_result(r, b)),
    );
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

/// An untimed worker that may run forever needs a budget or the daemon
/// token ([ERR-DEADLINE], [ERR-MODEL-GAPS-DAEMON]).
const UNTIMED_DIV_SPAWN: &str = "This `spawn` body may run forever: Osprey cannot prove that the code it calls terminates. Give it a budget with `spawn(deadline: ms)`, or start it with `spawnDaemon(daemon)` using the `DaemonToken` that `main(daemon: DaemonToken)` receives.";

/// Whether a spawn body is a `spawnDaemon(token) body` worker: it opens with
/// the daemon grant, which only the token's holder can call.
fn daemon_worker(body: &Expr) -> bool {
    let Expr::Block { statements, .. } = body else {
        return false;
    };
    matches!(statements.first(), Some(osprey_ast::Stmt::Expr { value: Expr::Call { function, .. }, .. })
        if matches!(function.as_ref(), Expr::Identifier(name) if name == osprey_ast::DAEMON_GRANT))
}
