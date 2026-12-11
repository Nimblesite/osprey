//! Effect row reachability.
use super::{expression_name, Expr, Stmt};

/// Apply `visit` to every identifier and path mentioned in `expression`.
pub(super) fn named_references<'a>(expression: &'a Expr, visit: &mut impl FnMut(&'a str)) {
    if let Some(name) = expression_name(expression) {
        visit(name);
    }
    walk_children(expression, |child| named_references(child, visit));
}

pub(super) fn walk_children<'a>(expression: &'a Expr, mut visit: impl FnMut(&'a Expr)) {
    osprey_ast::AstNode::Expression(expression).for_each_child(|node| match node {
        osprey_ast::AstNode::Expression(child) => visit(child),
        osprey_ast::AstNode::Statement(
            Stmt::Let { value, .. } | Stmt::Assignment { value, .. } | Stmt::Expr { value, .. },
        ) => visit(value),
        osprey_ast::AstNode::Statement(_) => {}
    });
}
