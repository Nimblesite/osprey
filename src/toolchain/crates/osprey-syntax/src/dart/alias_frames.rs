//! The code around a point of a program that may still run after it
//! ([FLAVOR-DART-COLLECTION-ALIASES]): what it declares, and what it reads.
use super::ast::{DartExpr, DartForIn, DartLoop, DartParam, DartStmt, DartVar};
use super::static_cells::mentions;
use osprey_ast::Position;

/// What declares a local.
#[derive(Clone, Copy)]
pub(super) enum Declared<'p> {
    Param(&'p DartParam),
    Var(&'p DartVar),
    /// The variable of a `for` over the items of this.
    Each(&'p DartParam, &'p DartExpr),
    /// The index of `for (final (i, x) in xs.indexed)`.
    Index,
}

/// Code around a point that may still run after it.
#[derive(Clone)]
pub(super) enum Frame<'p> {
    /// The statements of a block, and how many have started.
    Block(&'p [DartStmt], usize),
    Each(&'p DartForIn),
    Loop(&'p DartLoop),
    Function(&'p [DartParam]),
    /// What an expression evaluates next.
    Rest(Vec<&'p DartExpr>),
}

impl<'p> Frame<'p> {
    /// What this declares `name` as.
    pub(super) fn declares(&self, name: &str) -> Option<Declared<'p>> {
        let declared = |stmts: &'p [DartStmt]| {
            let vars = stmts.iter().flat_map(declared_by);
            let mut vars = vars.filter(|var| var.name == name);
            vars.next_back().map(Declared::Var)
        };
        match self {
            Self::Block(stmts, started) => {
                let stmts: &'p [DartStmt] = stmts;
                declared(stmts.get(..*started).unwrap_or(stmts))
            }
            Self::Loop(lp) => declared(&lp.init),
            Self::Each(each) => {
                let index = each.index.iter().any(|index| index.name == name);
                if index {
                    Some(Declared::Index)
                } else {
                    (each.variable.name == name)
                        .then_some(Declared::Each(&each.variable, &each.iterable))
                }
            }
            Self::Function(params) => {
                let mut params = params.iter();
                params
                    .find(|param| param.name == name && !param.initializes_field())
                    .map(Declared::Param)
            }
            Self::Rest(_) => None,
        }
    }

    /// Whether what may still run of this uses `name`.
    pub(super) fn uses(&self, name: &str) -> bool {
        match self {
            Self::Block(stmts, started) => mentions(stmts.get(*started..).unwrap_or(&[]), name),
            Self::Each(each) => mentions(&each.body, name),
            Self::Loop(lp) => mentions(&[DartStmt::Loop((*lp).clone())], name),
            Self::Function(_) => false,
            Self::Rest(exprs) => exprs.iter().any(|expr| expression_uses(expr, name)),
        }
    }
}

/// Whether evaluating `expr` uses the variable `name`.
pub(super) fn expression_uses(expr: &DartExpr, name: &str) -> bool {
    mentions(&[DartStmt::Expr(expr.clone(), Position::default())], name)
}

pub(super) fn declared_by(stmt: &DartStmt) -> &[DartVar] {
    match stmt {
        DartStmt::Vars(vars) => vars,
        _ => &[],
    }
}
