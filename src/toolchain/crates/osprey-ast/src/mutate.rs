//! In-place child traversal.
//!
//! [`visit`](crate::visit) walks the tree by shared reference, which is all a
//! collector needs and all a borrow checker allows one walker to offer. A
//! rewriting pass — [`stage`](crate::stage) discharging a static handler — must
//! *replace* nodes, so it needs the same traversal by unique reference. The two
//! cannot share one implementation without interior mutability, so this module
//! is the mutable half of the same shape: it hands each direct child to a
//! callback and lets the caller decide whether to recurse.

use crate::{Expr, InterpolatedPart, NamedArgument, Stmt};

/// Apply `visit` to every direct child expression of `expression`.
///
/// Only one level deep: a rewriter recurses by calling this again from inside
/// `visit`, which is what lets it choose pre- or post-order.
pub fn children_mut<'a>(expression: &'a mut Expr, visit: &mut impl FnMut(&'a mut Expr)) {
    match expression {
        Expr::InterpolatedStr(parts) => {
            for part in &mut *parts {
                if let InterpolatedPart::Expr(value) = part {
                    visit(value);
                }
            }
        }
        Expr::List(values, _) => {
            for value in &mut *values {
                visit(value);
            }
        }
        Expr::Map(entries) => {
            for entry in &mut *entries {
                visit(&mut entry.key);
                visit(&mut entry.value);
            }
        }
        Expr::Object(fields)
        | Expr::TypeConstructor { fields, .. }
        | Expr::Update { fields, .. } => {
            for field in &mut *fields {
                visit(&mut field.value);
            }
        }
        Expr::Binary { left, right, .. } => {
            visit(left);
            visit(right);
        }
        Expr::TypeApply {
            function: operand, ..
        }
        | Expr::Unary { operand, .. }
        | Expr::Await(operand)
        | Expr::Recv(operand)
        | Expr::Lambda { body: operand, .. } => visit(operand),
        Expr::Spawn { body, deadline } => {
            if let Some(budget) = deadline {
                visit(budget);
            }
            visit(body);
        }
        Expr::Call {
            function: target,
            arguments,
            named_arguments,
        }
        | Expr::MethodCall {
            target,
            arguments,
            named_arguments,
            ..
        } => {
            visit(target);
            visit_arguments(arguments, named_arguments, visit);
        }
        Expr::FieldAccess { target, .. } => visit(target),
        Expr::Index { target, index } => {
            visit(target);
            visit(index);
        }
        Expr::Match { value, arms } => {
            visit(value);
            for arm in &mut *arms {
                visit(&mut arm.body);
            }
        }
        other => effect_children_mut(other, visit),
    }
}

/// Visit every positional and named argument of a call-like form, in source
/// order.
fn visit_arguments<'a>(
    arguments: &'a mut [Expr],
    named_arguments: &'a mut [NamedArgument],
    visit: &mut impl FnMut(&'a mut Expr),
) {
    for argument in arguments {
        visit(argument);
    }
    for argument in named_arguments {
        visit(&mut argument.value);
    }
}

/// The concurrency, block, and effect forms — split out so neither half of the
/// traversal exceeds one screen.
fn effect_children_mut<'a>(expression: &'a mut Expr, visit: &mut impl FnMut(&'a mut Expr)) {
    match expression {
        Expr::Block {
            statements, value, ..
        } => {
            for statement in &mut *statements {
                statement_children_mut(statement, visit);
            }
            if let Some(value) = value {
                visit(value);
            }
        }
        Expr::Yield(value) | Expr::Resume(value) => {
            if let Some(value) = value {
                visit(value);
            }
        }
        Expr::Mask { body, .. } => visit(body),
        Expr::Send { channel, value } => {
            visit(channel);
            visit(value);
        }
        Expr::Select { operations, arms } => {
            for operand in operations
                .iter_mut()
                .flat_map(crate::SelectOperation::operands_mut)
            {
                visit(operand);
            }
            for arm in &mut *arms {
                visit(&mut arm.body);
            }
        }
        Expr::Perform {
            arguments,
            named_arguments,
            ..
        } => {
            visit_arguments(arguments, named_arguments, visit);
        }
        Expr::Handler {
            arms,
            body,
            return_clause,
            finally,
            ..
        } => {
            for arm in &mut *arms {
                visit(&mut arm.body);
            }
            visit(body);
            for clause in return_clause.iter_mut().chain(finally.iter_mut()) {
                visit(clause);
            }
        }
        // Leaves, and every form the first half already covered.
        _ => {}
    }
}

/// Apply `visit` to every direct child expression of `statement`.
pub fn statement_children_mut<'a>(statement: &'a mut Stmt, visit: &mut impl FnMut(&'a mut Expr)) {
    match statement {
        Stmt::Namespace { body, .. } => {
            for nested in &mut *body {
                statement_children_mut(nested, visit);
            }
        }
        Stmt::Module { body, .. } => {
            for item in &mut *body {
                statement_children_mut(&mut item.declaration, visit);
            }
        }
        Stmt::Let { value, .. }
        | Stmt::Assignment { value, .. }
        | Stmt::Expr { value, .. }
        | Stmt::Function { body: value, .. } => visit(value),
        Stmt::Type { variants, .. } => {
            for variant in &mut *variants {
                for field in &mut variant.fields {
                    if let Some(constraint) = &mut field.constraint {
                        visit(constraint);
                    }
                }
            }
        }
        Stmt::Import(_) | Stmt::Extern { .. } | Stmt::Effect { .. } | Stmt::Signature { .. } => {}
    }
}
