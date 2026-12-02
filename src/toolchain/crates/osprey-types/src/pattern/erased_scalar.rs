//! Checked scalar arms over an erased `any` ([TYPE-ANY-SCALAR-ARMS]).
//!
//! A literal arm or a scalar type-annotated arm over `any` is not a raw read:
//! codegen tests the box's descriptor first and reads the payload only when it
//! names that scalar, so the arm declines every other shape. These are the
//! only non-structural arms an erased scrutinee accepts.

use crate::ty::{names, Type};
use osprey_ast::{Expr, Pattern};

/// The scalar a pattern tests an erased value for, when it is a checked
/// scalar arm: a literal's own scalar or a scalar annotation's type.
pub(super) fn checked_scalar(pattern: &Pattern) -> Option<Type> {
    match pattern {
        Pattern::Literal(literal) => literal_scalar(literal),
        Pattern::TypeAnnotated { ty, .. }
            if ty.generic_params.is_empty() && !ty.is_array && !ty.is_function =>
        {
            scalar_named(&ty.name)
        }
        _ => None,
    }
}

fn literal_scalar(literal: &Expr) -> Option<Type> {
    let name = match literal {
        Expr::Integer(_) => names::INT,
        Expr::Float(_) => names::FLOAT,
        Expr::Str(_) => names::STRING,
        Expr::Bool(_) => names::BOOL,
        _ => return None,
    };
    Some(Type::con(name, vec![]))
}

fn scalar_named(name: &str) -> Option<Type> {
    [names::INT, names::FLOAT, names::STRING, names::BOOL]
        .contains(&name)
        .then(|| Type::con(name, vec![]))
}
