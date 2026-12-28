//! When the C reads a cell [MATH-CODE-CELLS]. Lean's row has a word for every
//! number and C's only as many as were allocated, so a read that Lean writes
//! behind a test must stay behind it in C.
//!
//! C works out a local and an argument before anything that uses them. One
//! that reads a cell is worked out early only when every path needs it.
//! Otherwise its text stands wherever the name does, and a rule it is handed
//! to is written in place of the call, so each read stays behind its test.

use crate::c::{refused, show, value_of, Cx};
use crate::model::{Def, Expr, Module, Op, Tail, Ty};
use crate::refusal::Refusal;

/// A name that stands for C text: a `let` or a parameter worked out where it is used.
#[derive(Clone)]
pub(crate) struct Bound<'a> {
    pub(crate) name: &'a str,
    pub(crate) text: String,
    /// Whether working it out reads a cell.
    reads: bool,
}

impl<'a> Cx<'a> {
    /// The text `name` stands for, when it has no C local of its own.
    pub(crate) fn bound(&self, name: &str) -> Option<&Bound<'a>> {
        self.bound.iter().rev().find(|bound| bound.name == name)
    }

    /// This definition with `name` standing for `value`.
    pub(crate) fn with(&self, name: &'a str, value: &Tail) -> Result<Self, Refusal> {
        let bound = Bound {
            name,
            text: value_of(self, value)?,
            reads: self.tail_reads(value),
        };
        let bound = self.bound.iter().cloned().chain([bound]).collect();
        Ok(Self { bound, ..*self })
    }

    fn def_named(&self, name: &str) -> Option<&'a Def> {
        self.module.defs.iter().find(|def| def.name == name)
    }

    /// Whether working out `expr` may read a cell, in it or in a rule it calls.
    pub(crate) fn reads(&self, expr: &Expr) -> bool {
        expr.any(&|part| match part {
            Expr::Read(..) => true,
            Expr::Name(name) => self.bound(name).is_some_and(|bound| bound.reads),
            Expr::Call(callee, _) => def_reads(self.module, callee),
            _ => false,
        })
    }

    pub(crate) fn tail_reads(&self, tail: &Tail) -> bool {
        tail.any(&|expr| self.reads(expr))
    }

    /// Whether `value` must wait until `body` uses `name`: it reads a cell that some path of `body` never needs.
    pub(crate) fn waits(&self, name: &str, value: &Tail, body: &Tail) -> bool {
        self.tail_reads(value) && !tail_needs(self.module, body, name)
    }

    /// The body of `callee` in place of a call that would read a cell which the rule may not need.
    pub(crate) fn in_place(
        &self,
        callee: &str,
        arguments: &[Expr],
    ) -> Result<Option<String>, Refusal> {
        let Some(rule) = self.def_named(callee) else {
            return Ok(None);
        };
        let mut given = rule.params.iter().zip(arguments);
        let early = given.any(|((name, _), argument)| {
            self.reads(argument) && !tail_needs(self.module, &rule.body, name)
        });
        if !early {
            return Ok(None);
        }
        let mut bound = Vec::with_capacity(arguments.len());
        for ((name, _), argument) in rule.params.iter().zip(arguments) {
            bound.push(Bound {
                name,
                text: show(self, argument)?,
                reads: self.reads(argument),
            });
        }
        value_of(&Cx { bound, ..*self }, &rule.body).map(Some)
    }

    /// Refuses a use of what `callee` answers when only a definition's whole answer may be that call: C changes the
    /// cells in place, so nothing may read the row that Lean still holds, and it reads a cell for a record's field
    /// whether or not that field is used.
    pub(crate) fn only_whole(&self, callee: &str) -> Result<(), Refusal> {
        let Some(rule) = self.def_named(callee) else {
            return Ok(());
        };
        let why = if def_any(self.module, callee, &|part| matches!(part, Expr::Store(..))) {
            "changes a cell in place"
        } else if matches!(rule.result, Ty::Record(_)) && def_reads(self.module, callee) {
            "reads a cell for a record"
        } else {
            return Ok(());
        };
        let why = format!(
            "it goes on with what `{callee}` answers, which {why}; make that call the whole answer"
        );
        Err(refused(self.def, &why))
    }
}

/// Whether some term of `callee`, or of a rule it calls, is `wanted`.
fn def_any(module: &Module, callee: &str, wanted: &dyn Fn(&Expr) -> bool) -> bool {
    let def = module.defs.iter().find(|def| def.name == callee);
    def.is_some_and(|def| {
        def.body.any(&|part| {
            wanted(part) || matches!(part, Expr::Call(inner, _) if def_any(module, inner, wanted))
        })
    })
}

fn def_reads(module: &Module, callee: &str) -> bool {
    def_any(module, callee, &|part| matches!(part, Expr::Read(..)))
}

/// Whether every path through `tail` needs the value of `name`.
fn tail_needs(module: &Module, tail: &Tail, name: &str) -> bool {
    let needs = |tail: &Tail| tail_needs(module, tail, name);
    match tail {
        Tail::Expr(expr) => expr_needs(module, expr, name),
        Tail::If(test, yes, no) => expr_needs(module, test, name) || (needs(yes) && needs(no)),
        Tail::Let(local, value, body) => {
            needs(body) || (needs(value) && tail_needs(module, body, local))
        }
    }
}

/// Whether working out `expr` always needs the value of `name`. The right side of `&&` and `||` may not run, and
/// nothing may use a record's field.
fn expr_needs(module: &Module, expr: &Expr, name: &str) -> bool {
    let needs = |expr: &Expr| expr_needs(module, expr, name);
    match expr {
        Expr::Name(found) => found == name,
        Expr::Binary(Op::And | Op::Or, left, _) => needs(left),
        Expr::Record(..) => false,
        Expr::Call(callee, arguments) => {
            let Some(rule) = module.defs.iter().find(|def| def.name == *callee) else {
                return arguments.iter().any(needs);
            };
            let mut given = rule.params.iter().zip(arguments);
            given.any(|((param, _), argument)| {
                needs(argument) && tail_needs(module, &rule.body, param)
            })
        }
        other => other.parts().into_iter().any(needs),
    }
}
