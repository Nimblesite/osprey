//! The code around a point of a program that may still run after it
//! ([FLAVOR-DART-COLLECTION-ALIASES]): what it declares, and what it reads.
use super::alias_caches::Cache;
use super::alias_later::{of_expr, Uses};
use super::ast::{
    DartCatch, DartExpr, DartFnBody, DartForIn, DartLoop, DartParam, DartStmt, DartVar,
};
use super::static_cells::mentions_but;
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
    /// The exception parameter of `catch (e)` (#1013).
    Catch(&'p DartCatch),
    /// The stack-trace parameter of `catch (e, st)` (#1013).
    Stack,
}

impl Declared<'_> {
    /// AST address of the declaration, so an inner variable of the same name
    /// never shares a type narrowing with an outer one (#973).
    pub(super) fn id(self) -> Option<usize> {
        match self {
            Self::Param(param) | Self::Each(param, _) => Some(std::ptr::from_ref(param).addr()),
            Self::Var(var) => Some(std::ptr::from_ref(var).addr()),
            Self::Catch(clause) => Some(std::ptr::from_ref(clause).addr()),
            Self::Index | Self::Stack => None,
        }
    }
}

/// Code around a point that may still run after it.
#[derive(Clone)]
pub(super) enum Frame<'p> {
    /// The statements of a block, and how many have started.
    Block(&'p [DartStmt], usize),
    Each(&'p DartForIn),
    Loop(&'p DartLoop),
    Catch(&'p DartCatch),
    Function(&'p [DartParam]),
    /// What an expression evaluates next.
    Rest(Vec<&'p DartExpr>),
    /// Bodies of which one may run next: the branches of an `if` while its
    /// condition runs, the clauses of a `try` while its body does.
    Next(Vec<&'p [DartStmt]>),
}

impl<'p> Frame<'p> {
    /// Another turn of a function literal.
    pub(super) fn again(body: &'p DartFnBody) -> Self {
        match body {
            DartFnBody::Expr(expr) => Self::Rest(vec![expr]),
            DartFnBody::Block(stmts, _) => Self::Block(stmts, 0),
        }
    }

    /// Whether this may declare names.
    pub(super) fn is_scope(&self) -> bool {
        !matches!(self, Self::Rest(_) | Self::Next(_))
    }

    /// What this declares `name` as.
    pub(super) fn declares(&self, name: &str) -> Option<Declared<'p>> {
        match self {
            Self::Block(stmts, started) => {
                declares_var(stmts.get(..*started).unwrap_or(stmts), name)
            }
            Self::Loop(lp) => declares_var(&lp.init, name),
            Self::Each(each) => declares_each(each, name),
            Self::Catch(clause) => declares_catch(clause, name),
            Self::Function(params) => params
                .iter()
                .find(|param| param.name == name && !param.initializes_field())
                .map(Declared::Param),
            Self::Rest(_) | Self::Next(_) => None,
        }
    }

    /// Whether what may still run of this uses `name`, but as the map of
    /// `cache`.
    pub(super) fn uses(&self, name: &str, cache: Option<Cache<'_>>, known: &Uses) -> bool {
        if cache.is_some() {
            return self.finds(name, cache);
        }
        let find = || self.finds(name, None);
        match self {
            Self::Block(stmts, started) => known.of((stmts.as_ptr().addr(), *started), name, find),
            Self::Rest(exprs) => exprs.iter().any(|expr| {
                known.of(of_expr(expr), name, || {
                    Self::Rest(vec![expr]).finds(name, None)
                })
            }),
            _ => find(),
        }
    }

    fn finds(&self, name: &str, cache: Option<Cache<'_>>) -> bool {
        let used = |stmts: &[DartStmt]| mentions_but(stmts, name, cache);
        // What stands behind `name = value;` reads another value.
        let read = |stmts: &[DartStmt]| {
            let before = |(before, value)| used(before) || used(&[evaluated(value)]);
            used(stmts) && given_anew(stmts, name).is_none_or(before)
        };
        match self {
            Self::Block(stmts, started) => read(stmts.get(*started..).unwrap_or(&[])),
            Self::Each(each) => used(&each.body),
            Self::Loop(lp) => used(&[DartStmt::Loop((*lp).clone())]),
            Self::Function(_) | Self::Catch(_) => false,
            Self::Rest(exprs) => exprs.iter().any(|expr| used(&[evaluated(expr)])),
            Self::Next(bodies) => bodies.iter().any(|body| read(body)),
        }
    }
}

/// The value that the first of `stmts` to do so gives `name`, and those before.
fn given_anew<'s>(stmts: &'s [DartStmt], name: &str) -> Option<(&'s [DartStmt], &'s DartExpr)> {
    stmts.iter().enumerate().find_map(|(at, stmt)| match stmt {
        DartStmt::Assign {
            name: to,
            op: None,
            value,
            ..
        } if to == name => Some((stmts.get(..at)?, value)),
        _ => None,
    })
}

fn evaluated(expr: &DartExpr) -> DartStmt {
    DartStmt::Expr(expr.clone(), Position::default())
}

/// Whether `var` is the copy of a parameter that a function starts with when a
/// closure writes that. It is the parameter under its own name: a program can't
/// start a local from itself.
pub(super) fn is_copy(var: &DartVar) -> bool {
    matches!(&var.init, Some(DartExpr::Ident(from)) if *from == var.name)
}

pub(super) fn declared_by(stmt: &DartStmt) -> &[DartVar] {
    match stmt {
        DartStmt::Vars(vars) => vars,
        _ => &[],
    }
}

fn declares_var<'p>(stmts: &'p [DartStmt], name: &str) -> Option<Declared<'p>> {
    stmts
        .iter()
        .flat_map(declared_by)
        .rfind(|var| var.name == name && !is_copy(var))
        .map(Declared::Var)
}

fn declares_each<'p>(each: &'p DartForIn, name: &str) -> Option<Declared<'p>> {
    if each.index.iter().any(|index| index.name == name) {
        Some(Declared::Index)
    } else {
        (each.variable.name == name).then_some(Declared::Each(&each.variable, &each.iterable))
    }
}

fn declares_catch<'p>(clause: &'p DartCatch, name: &str) -> Option<Declared<'p>> {
    if clause.exception.as_deref() == Some(name) {
        Some(Declared::Catch(clause))
    } else if clause.stack.as_deref() == Some(name) {
        Some(Declared::Stack)
    } else {
        None
    }
}
