//! A parameter a closure or a `try` writes ([FLAVOR-DART-LOCAL-CELLS]). Such a
//! write must reach every later read, so the body starts by copying the
//! parameter into a local of its name, which then becomes a cell.
use super::ast::{DartExpr, DartFnBody, DartParam, DartStmt, DartVar, ParamFormal};
use osprey_ast::Position;

/// The `body` of a function that takes `params`, starting with their copies.
pub(super) fn own_written(params: &[DartParam], body: DartFnBody) -> DartFnBody {
    match body {
        DartFnBody::Block(stmts, pos) => DartFnBody::Block(with_copies(params, stmts, pos), pos),
        body @ DartFnBody::Expr(_) => body,
    }
}

/// `stmts`, after a copy of each of `params` that they write so.
pub(super) fn with_copies<'a>(
    params: impl IntoIterator<Item = &'a DartParam>,
    mut stmts: Vec<DartStmt>,
    pos: Position,
) -> Vec<DartStmt> {
    let copies: Vec<DartVar> = params
        .into_iter()
        .filter(|param| param.formal == ParamFormal::Plain)
        .filter(|param| super::static_cells::needs_cell(&stmts, &param.name, param.ty.as_ref()))
        .map(|param| DartVar {
            name: param.name.clone(),
            ty: param.ty.clone(),
            init: Some(DartExpr::Ident(param.name.clone())),
            pos,
            start: 0,
        })
        .collect();
    if !copies.is_empty() {
        stmts.insert(0, DartStmt::Vars(copies));
    }
    stmts
}
