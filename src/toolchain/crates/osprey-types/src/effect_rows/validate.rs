//! Effect row validate.
use super::{validate_handler_arms, Analyzer, CallableEnv, Instances, Stmt, Summary, TypeError};
use osprey_ast::Position;

/// File initializers run before program entry installs its policies. [ARITH-EFFECT-CONST]
pub(super) fn validate_arithmetic_initializers(
    analyzer: &Analyzer<'_>,
    statements: &[Stmt],
    errors: &mut Vec<TypeError>,
) {
    let mut env = CallableEnv::default();
    for statement in statements {
        if let Stmt::Let {
            value, position, ..
        } = statement
        {
            let summary = analyzer.expression(value, &[], &env);
            if summary
                .required
                .iter()
                .any(|request| request.effect == osprey_ast::ARITH_EFFECT)
            {
                errors.push(TypeError::new("This file-level value uses arithmetic that can fail, and nothing handles the failure here. Wrap it in `try` (or `attempt(() => ...)`) and handle the `Result`.").with_pos(*position));
            }
        }
        drop(analyzer.statements(std::slice::from_ref(statement), &[], &mut env));
    }
}

/// Which part of an entry summary a diagnostic is about.
pub(super) type Fault = fn(&Summary) -> bool;

const UNHANDLED: Fault = |summary| !summary.required.is_empty();
const POLYMORPHIC: Fault = |summary| !summary.parameter_uses.is_empty();
const DYNAMIC: Fault = |summary| summary.unresolved_dynamic_call;

/// The errors an entry's summary proves, each at the position `locate` finds
/// for its fault; a diagnostic that names only the file sends the reader
/// bisecting the program (#402).
pub(super) fn entry_errors(
    entry: &Summary,
    context: &str,
    show_dynamic: bool,
    instances: &Instances,
    locate: &dyn Fn(Fault) -> Option<Position>,
) -> Vec<TypeError> {
    let mut errors = Vec::new();
    if !entry.required.is_empty() {
        let operations: Vec<String> = entry
            .required
            .iter()
            .map(|requirement| super::reports::operation_name(instances, requirement))
            .collect();
        errors.push(TypeError::new(unhandled(&operations, context)).with_pos(locate(UNHANDLED)));
    }
    if !entry.parameter_uses.is_empty() {
        errors.push(
            TypeError::new(format!(
            "At {context}, a callback is called whose effects depend on its caller, so nothing can handle them. Call a specific function there instead."
        ))
            .with_pos(locate(POLYMORPHIC)),
        );
    }
    if show_dynamic && entry.unresolved_dynamic_call {
        errors.push(TypeError::new(format!(
            "At {context}, a function value is called whose effects cannot be tracked. Call the named function directly, or keep it in a binding Osprey can follow."
        ))
        .with_pos(locate(DYNAMIC)));
    }
    errors
}

pub(super) fn validate_statement_handlers(
    context: &super::validate_handlers::BoundaryContext<'_>,
    statements: &[Stmt],
    scope: &[String],
    env: &mut CallableEnv,
    errors: &mut Vec<TypeError>,
) {
    for statement in statements {
        let value = match statement {
            Stmt::Let {
                value, position, ..
            }
            | Stmt::Assignment {
                value, position, ..
            }
            | Stmt::Expr {
                value, position, ..
            } => Some((value, *position)),
            _ => None,
        };
        if let Some((value, position)) = value {
            let reported = errors.len();
            validate_handler_arms(context, value, scope, env, errors);
            super::validate_handlers::anchor_since(errors, reported, position);
        }
        match statement {
            Stmt::Let { name, value, .. } | Stmt::Assignment { name, value, .. } => {
                let _ = env.shadowed.insert(name.clone());
                if let Some(provenance) = context.analyzer.value(value, scope, env) {
                    drop(env.values.insert(name.clone(), provenance));
                } else {
                    drop(env.values.remove(name));
                }
                context.analyzer.mark_knotted_cell(statement, env);
            }
            _ => {}
        }
    }
}

/// What is unhandled where, then how to handle it.
fn unhandled(operations: &[String], context: &str) -> String {
    let named = operations
        .iter()
        .map(|operation| format!("`{operation}`"))
        .collect::<Vec<_>>();
    let has_arith = operations.iter().any(|op| op.starts_with("Arith."));
    let other: Vec<String> = operations
        .iter()
        .filter(|op| !op.starts_with("Arith."))
        .cloned()
        .collect();
    let mut message = format!("Nothing handles {} at {context}.", named.join(", "));
    if !other.is_empty() {
        message.push_str(" Put the code that performs ");
        message.push_str(if other.len() == 1 { "it" } else { "them" });
        message.push_str(" inside ");
        message.push_str(&handlers(&other).join(" and "));
        message.push('.');
    }
    if has_arith {
        message.push_str(
            " Wrap the arithmetic in `try` (or `attempt(() => ...)`) and handle the `Result`.",
        );
    }
    message
}

/// One handler per effect, naming the arm each of its operations needs.
fn handlers(operations: &[String]) -> Vec<String> {
    let mut arms: std::collections::BTreeMap<&str, Vec<String>> = std::collections::BTreeMap::new();
    for operation in operations {
        let (effect, arm) = operation.rsplit_once('.').unwrap_or((operation, operation));
        arms.entry(effect).or_default().push(format!("`{arm}`"));
    }
    arms.into_iter()
        .map(|(effect, arms)| {
            let noun = if arms.len() == 1 { "an arm" } else { "arms" };
            format!(
                "a handler for `{effect}` with {noun} for {}",
                arms.join(" and ")
            )
        })
        .collect()
}
