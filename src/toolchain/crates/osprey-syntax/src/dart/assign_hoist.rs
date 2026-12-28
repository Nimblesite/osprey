//! [FLAVOR-DART-CHAINED-ASSIGN] An assignment that a statement evaluates
//! first, such as the receiver of `(cache ??= make()).value` or the whole
//! value of `return last = next;`, is hoisted into a statement of its own
//! before the rest, which reads the target back. Evaluation order is kept:
//! nothing in the statement runs before its leading receiver. The target must
//! read back without side effects: a variable, a field of one, or an index of
//! one by a variable. That variable is read once, before anything is stored, so
//! `xs[i] = i = 2` writes where `i` was. After `??=` the read is `target!`,
//! since Dart types `a ??= b` as non-null and the store just made the target
//! non-null.
use super::ast::{DartExpr, DartStmt, DartVar};
use osprey_ast::Position;

/// `stmt`'s leading assignment, hoisted ahead of it, or `stmt` unchanged.
pub(super) fn hoist_leading_assign(
    expr: DartExpr,
    pos: Position,
    rest: impl FnOnce(DartExpr) -> DartStmt,
) -> DartStmt {
    let mut hoisted = Vec::new();
    let expr = take_leading(expr, &mut hoisted, pos);
    if hoisted.is_empty() {
        return rest(expr);
    }
    hoisted.push(rest(expr));
    DartStmt::Block(hoisted, pos)
}

/// `expr` with its first-evaluated assignment replaced by a read of its target.
fn take_leading(expr: DartExpr, hoisted: &mut Vec<DartStmt>, pos: Position) -> DartExpr {
    let lead = |inner: Box<DartExpr>, hoisted: &mut Vec<DartStmt>| {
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
            let target = Box::new(read_once(*target, hoisted));
            let read = match op.as_deref() {
                Some("??") => DartExpr::NullCheck(target.clone(), pos),
                _ => *target.clone(),
            };
            hoisted.push(super::parser_stmt::assignment_stmt(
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

/// [FLAVOR-DART-CHAINED-ASSIGN] `target = inner = value;` where both read back:
/// `{ inner = value; target = inner; }`, or, where `inner` is the variable that
/// `target` is a member of, `{ final v = value; target = v; inner = v; }`.
pub(super) fn chained(
    target: DartExpr,
    inner: DartExpr,
    value: DartExpr,
    pos: Position,
) -> DartStmt {
    let assign = |target, value| super::parser_stmt::assignment_stmt(target, None, value, pos);
    let mut stmts = Vec::new();
    let target = read_once(target, &mut stmts);
    let inner = read_once(inner, &mut stmts);
    if matches!((&inner, holder(&target)), (DartExpr::Ident(name), Some(of)) if name == of) {
        let value = kept(value, pos, &mut stmts);
        stmts.extend([assign(target, value.clone()), assign(inner, value)]);
    } else {
        stmts.extend([assign(inner.clone(), value), assign(target, inner)]);
    }
    DartStmt::Block(stmts, pos)
}

/// The variable whose member `target` is.
fn holder(target: &DartExpr) -> Option<&str> {
    match target {
        DartExpr::Field { target, .. } | DartExpr::Index { target, .. } => match target.as_ref() {
            DartExpr::Ident(name) => Some(name),
            of => holder(of),
        },
        _ => None,
    }
}

/// `target`, which reads back, with the variables it is indexed by bound ahead.
fn read_once(target: DartExpr, stmts: &mut Vec<DartStmt>) -> DartExpr {
    match target {
        DartExpr::Index { target, index, pos } => DartExpr::Index {
            target: Box::new(read_once(*target, stmts)),
            index: Box::new(kept(*index, pos, stmts)),
            pos,
        },
        other => other,
    }
}

/// `value` bound to a name of its own, which its place in the source and in
/// `stmts` tells apart from every other one.
fn kept(value: DartExpr, pos: Position, stmts: &mut Vec<DartStmt>) -> DartExpr {
    let name = format!("__dart#chain{}_{}_{}", pos.line, pos.column, stmts.len());
    stmts.push(DartStmt::Vars(vec![DartVar {
        name: name.clone(),
        ty: None,
        init: Some(value),
        late: false,
        pos,
        start: 0,
    }]));
    DartExpr::Ident(name)
}
