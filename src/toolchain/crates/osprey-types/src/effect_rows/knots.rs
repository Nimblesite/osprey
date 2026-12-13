//! Landin's knot carries `div` [ERR-DEADLINE] (OF-12, #549). A handler arm may
//! reassign a `mut` cell to a lambda that reads the cell, so a call through
//! the cell can recurse forever without any named function recursing. A
//! lambda's row is modelled when it is built, before the cell changes, so it
//! cannot see that loop. Every lambda that captures a cell some assignment
//! gives a lambda therefore carries `div`. Any such cycle passes through one.
//! An arm may also store a function it was handed (`set g => { cell = g }`)
//! or a lambda that performs, and that function can reach the cell again
//! through an operation without capturing it. A call through a value read
//! from such an opaque cell carries `div` too.
use super::{BTreeSet, Callable, Expr, Stmt, Value};
use osprey_ast::{freevars::free_idents, AstNode, Program};

/// The cells some assignment writes a lambda into, by name.
pub(super) fn knot_cells(program: &Program) -> BTreeSet<String> {
    let mut cells = BTreeSet::new();
    for statement in &program.statements {
        visit(AstNode::Statement(statement), &mut cells);
    }
    cells
}

fn visit(node: AstNode<'_>, cells: &mut BTreeSet<String>) {
    if let AstNode::Statement(Stmt::Assignment { name, value, .. }) = node
        && builds_lambda(AstNode::Expression(value))
    {
        let _ = cells.insert(name.clone());
    }
    node.for_each_child(|child| visit(child, cells));
}

/// The cells some assignment gives a value whose calls the checker cannot
/// follow back to the cell: anything but a lambda that performs nothing.
pub(super) fn opaque_cells(program: &Program) -> BTreeSet<String> {
    let mut cells = BTreeSet::new();
    for statement in &program.statements {
        visit_opaque(AstNode::Statement(statement), &mut cells);
    }
    cells
}

fn visit_opaque(node: AstNode<'_>, cells: &mut BTreeSet<String>) {
    if let AstNode::Statement(Stmt::Assignment { name, value, .. }) = node
        && !is_plain_lambda(value)
    {
        let _ = cells.insert(name.clone());
    }
    node.for_each_child(|child| visit_opaque(child, cells));
}

fn is_plain_lambda(value: &Expr) -> bool {
    matches!(value, Expr::Lambda { .. }) && !performs(AstNode::Expression(value))
}

fn performs(node: AstNode<'_>) -> bool {
    if matches!(node, AstNode::Expression(Expr::Perform { .. })) {
        return true;
    }
    let mut found = false;
    node.for_each_child(|child| found |= performs(child));
    found
}

fn builds_lambda(node: AstNode<'_>) -> bool {
    if matches!(node, AstNode::Expression(Expr::Lambda { .. })) {
        return true;
    }
    let mut found = false;
    node.for_each_child(|child| found |= builds_lambda(child));
    found
}

/// Whether `lambda` captures one of the knot `cells`.
pub(super) fn captures_cell(lambda: &Expr, cells: &BTreeSet<String>) -> bool {
    if cells.is_empty() {
        return false;
    }
    let mut free = BTreeSet::new();
    free_idents(lambda, &mut free);
    !free.is_disjoint(cells)
}

/// `value` with every call through it, or through anything it holds, carrying `div`.
pub(super) fn diverging(mut value: Value) -> Value {
    value.callable = value.callable.map(diverging_callable);
    for field in value.fields.values_mut() {
        *field = diverging(std::mem::take(field));
    }
    for nested in [
        &mut value.element,
        &mut value.result_payload,
        &mut value.fiber_payload,
    ]
    .into_iter()
    .flatten()
    {
        **nested = diverging(std::mem::take(&mut **nested));
    }
    value
}

fn diverging_callable(callable: Callable) -> Callable {
    match callable {
        Callable::Known(mut known) => {
            known.summary.diverges = true;
            Callable::Known(known)
        }
        Callable::Alternatives(alternatives) => {
            Callable::Alternatives(alternatives.into_iter().map(diverging_callable).collect())
        }
        other => other,
    }
}
