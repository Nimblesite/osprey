//! The call-site-concrete function type a binding's initializer must produce
//! when inference left the function it names or returns generic.
use crate::builder::Codegen;
use osprey_ast::{Expr, Position};
use osprey_types::Type;
use std::collections::BTreeSet;

/// The binding's checked function type, and the sites that take it: the
/// returned lambdas of an inlined handler factory, or the named functions a
/// selection (`f = if flag => id else id`) picks between (#670).
pub(crate) struct ExpectedFnValue {
    /// Returned-lambda sites of the factory the initializer calls.
    pub(crate) lambdas: Vec<Position>,
    /// Top-level functions the initializer selects as values.
    pub(crate) functions: Vec<String>,
    /// The binding's concrete function type.
    pub(crate) ty: Type,
}

pub(super) fn expected_fn_value(
    cg: &Codegen,
    name: &str,
    value: &Expr,
    position: Option<Position>,
) -> Option<ExpectedFnValue> {
    let lambdas = factory_lambdas(cg, value).unwrap_or_default();
    let functions = selected_functions(cg, value).unwrap_or_default();
    if lambdas.is_empty() && functions.is_empty() {
        return None;
    }
    let ty = cg
        .prog
        .let_type_named(cg.source_function.as_deref(), name, position)?
        .clone();
    crate::types::fn_value_concrete(&ty).then_some(ExpectedFnValue {
        lambdas,
        functions,
        ty,
    })
}

fn factory_lambdas(cg: &Codegen, value: &Expr) -> Option<Vec<Position>> {
    let callee = crate::expr::callee_name(value)?;
    let (_, body, _) = cg.fn_defs.get(callee)?;
    let mut lambdas = Vec::new();
    returned_lambda_positions(body, &mut lambdas);
    Some(lambdas)
}

fn returned_lambda_positions(body: &Expr, positions: &mut Vec<Position>) {
    match body {
        Expr::Lambda {
            position: Some(position),
            ..
        } => positions.push(*position),
        Expr::Block {
            value: Some(value), ..
        } => returned_lambda_positions(value, positions),
        Expr::Match { arms, .. } => {
            for arm in arms {
                returned_lambda_positions(&arm.body, positions);
            }
        }
        _ => {}
    }
}

/// The top-level functions a selection yields in every arm. A name its
/// conditions also read is left out: there it may stand at another
/// instantiation, so the binding's type is not its own.
fn selected_functions(cg: &Codegen, value: &Expr) -> Option<Vec<String>> {
    let Expr::Match { .. } = value else {
        return None;
    };
    let mut functions = Vec::new();
    let mut conditions = BTreeSet::new();
    selection_arms(value, &mut functions, &mut conditions)?;
    functions.retain(|name| cg.fn_defs.contains_key(name) && !conditions.contains(name));
    Some(functions)
}

fn selection_arms(
    value: &Expr,
    functions: &mut Vec<String>,
    conditions: &mut BTreeSet<String>,
) -> Option<()> {
    match value {
        Expr::Identifier(name) => {
            functions.push(name.clone());
            Some(())
        }
        Expr::Block {
            statements,
            value: Some(value),
            ..
        } if statements.is_empty() => selection_arms(value, functions, conditions),
        Expr::Match { value, arms } => {
            osprey_ast::freevars::free_idents(value, conditions);
            arms.iter()
                .try_for_each(|arm| selection_arms(&arm.body, functions, conditions))
        }
        _ => None,
    }
}
