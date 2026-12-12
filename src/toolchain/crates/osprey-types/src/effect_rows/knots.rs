//! Landin's knot carries `div` [ERR-DEADLINE] (OF-12, #549). A handler arm may
//! reassign a `mut` cell to a lambda that reads the cell, so a call through
//! the cell can recurse forever without any named function recursing. A
//! lambda's row is modelled when it is built, before the cell changes, so it
//! cannot see that loop. Every lambda that captures a cell some assignment
//! gives a lambda therefore carries `div`. Any such cycle passes through one.
use super::{BTreeSet, Expr, Stmt};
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
