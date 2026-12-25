//! The code around a point of a program that may still run after it
//! ([FLAVOR-DART-COLLECTION-ALIASES]): what it declares, and what it reads.
use super::ast::{DartExpr, DartForIn, DartLoop, DartParam, DartStmt};
use super::static_cells::mentions;

/// What a name is declared as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Declared {
    /// A local function, or a variable that starts as a function literal.
    Function,
    Variable,
}

impl Declared {
    fn of(init: Option<&DartExpr>) -> Self {
        match init {
            Some(DartExpr::Lambda { .. }) => Self::Function,
            _ => Self::Variable,
        }
    }
}

/// Code around a point that may still run after it.
#[derive(Clone, Copy)]
pub(super) enum Frame<'p> {
    /// The statements of a block, and how many have started.
    Block(&'p [DartStmt], usize),
    Each(&'p DartForIn),
    Loop(&'p DartLoop),
    Function(&'p [DartParam]),
}

impl<'p> Frame<'p> {
    /// What this declares `name` as.
    pub(super) fn declares(self, name: &str) -> Option<Declared> {
        let declared = |stmts: &'p [DartStmt]| {
            let vars = stmts.iter().filter_map(|stmt| match stmt {
                DartStmt::Vars(vars) => Some(vars),
                _ => None,
            });
            let mut vars = vars.flatten();
            vars.find(|var| var.name == name)
                .map(|var| Declared::of(var.init.as_ref()))
        };
        match self {
            Self::Block(stmts, started) => declared(stmts.get(..started).unwrap_or(stmts)),
            Self::Loop(lp) => declared(&lp.init),
            Self::Each(each) => (each.variable.name == name).then_some(Declared::Variable),
            Self::Function(params) => params
                .iter()
                .any(|param| param.name == name)
                .then_some(Declared::Variable),
        }
    }

    /// Whether what may still run of this uses `name`.
    pub(super) fn uses(self, name: &str) -> bool {
        match self {
            Self::Block(stmts, started) => mentions(stmts.get(started..).unwrap_or(&[]), name),
            Self::Each(each) => mentions(&each.body, name),
            Self::Loop(lp) => mentions(&[DartStmt::Loop(lp.clone())], name),
            Self::Function(_) => false,
        }
    }
}
