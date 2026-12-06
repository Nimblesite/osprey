//! [FLAVOR-DART-CHAINED-ASSIGN] An assignment that a statement evaluates
//! first, such as the receiver of `(cache ??= make()).value` or the whole
//! value of `return last = next;`, is hoisted into a statement of its own
//! before the rest, which reads the target back. Evaluation order is kept:
//! nothing in the statement runs before its leading receiver. The target must
//! read back without side effects: a variable, a field of one, or an index of
//! one by a variable. After `??=` the read is `target!`, since Dart types
//! `a ??= b` as non-null and the store just made the target non-null.
use super::ast::{DartExpr, DartStmt};
use osprey_ast::Position;

/// `stmt`'s leading assignment, hoisted ahead of it, or `stmt` unchanged.
pub(super) fn hoist_leading_assign(
    expr: DartExpr,
    pos: Position,
    rest: impl FnOnce(DartExpr) -> DartStmt,
) -> DartStmt {
    let mut hoisted = None;
    let expr = take_leading(expr, &mut hoisted, pos);
    match hoisted {
        Some(first) => DartStmt::Block(vec![first, rest(expr)], pos),
        None => rest(expr),
    }
}

/// `expr` with its first-evaluated assignment replaced by a read of its target.
fn take_leading(expr: DartExpr, hoisted: &mut Option<DartStmt>, pos: Position) -> DartExpr {
    let lead = |inner: Box<DartExpr>, hoisted: &mut Option<DartStmt>| {
        Box::new(take_leading(*inner, hoisted, pos))
    };
    match expr {
        DartExpr::Assign {
            target,
            op,
            value,
            postfix: false,
            ..
        } if reads_back(&target) => {
            let read = match op.as_deref() {
                Some("??") => DartExpr::NullCheck(target.clone(), pos),
                _ => *target.clone(),
            };
            *hoisted = Some(super::parser_stmt::assignment_stmt(
                *target, op, *value, pos,
            ));
            read
        }
        DartExpr::Field { target, field } => DartExpr::Field {
            target: lead(target, hoisted),
            field,
        },
        DartExpr::Cast { expr, ty, pos } => DartExpr::Cast {
            expr: lead(expr, hoisted),
            ty,
            pos,
        },
        DartExpr::NullCheck(inner, at) => DartExpr::NullCheck(lead(inner, hoisted), at),
        DartExpr::Call {
            callee,
            type_args,
            args,
            pos,
        } => DartExpr::Call {
            callee: lead(callee, hoisted),
            type_args,
            args,
            pos,
        },
        other => other,
    }
}

/// Whether reading `target` again yields what was just stored in it.
pub(super) fn reads_back(target: &DartExpr) -> bool {
    match target {
        DartExpr::Ident(_) => true,
        DartExpr::Field { target, .. } => matches!(target.as_ref(), DartExpr::Ident(_)),
        DartExpr::Index { target, index, .. } => {
            reads_back(target) && matches!(index.as_ref(), DartExpr::Ident(_))
        }
        _ => false,
    }
}
