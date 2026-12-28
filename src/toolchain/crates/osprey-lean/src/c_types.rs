//! The type of a `let` value, which C has to be told and Lean infers
//! [MATH-CODE-C]. The reader has already checked every term, so this only
//! reads the type off: it never decides whether a term is well typed.

use crate::c::{refused, Cx};
use crate::model::{Def, Expr, Op, Tail, Ty};
use crate::refusal::Refusal;

/// The names in scope and their types.
#[derive(Clone)]
pub(crate) struct Scope<'a>(Vec<(&'a str, Ty)>);

impl<'a> Scope<'a> {
    /// The parameters of `def`.
    pub(crate) fn of(def: &'a Def) -> Self {
        Self(
            def.params
                .iter()
                .map(|(name, ty)| (name.as_str(), *ty))
                .collect(),
        )
    }

    /// Adds a `let` name.
    pub(crate) fn bind(&mut self, name: &'a str, ty: Ty) {
        self.0.push((name, ty));
    }

    fn find(&self, name: &str) -> Option<Ty> {
        self.0
            .iter()
            .rev()
            .find(|(bound, _)| *bound == name)
            .map(|(_, ty)| *ty)
    }
}

/// The type of `tail`: of its value, its first branch, or its body.
pub(crate) fn tail_type(cx: &Cx<'_>, scope: &Scope<'_>, tail: &Tail) -> Result<Ty, Refusal> {
    match tail {
        Tail::Expr(expr) => expr_type(cx, scope, expr),
        Tail::If(_, yes, _) => tail_type(cx, scope, yes),
        Tail::Let(..) => Err(refused(cx.def, "a `let` value binds a name of its own")),
    }
}

fn expr_type(cx: &Cx<'_>, scope: &Scope<'_>, expr: &Expr) -> Result<Ty, Refusal> {
    let integer = if cx.signed { Ty::Int64 } else { Ty::UInt64 };
    match expr {
        Expr::Num(_) => Err(refused(cx.def, "it holds a `Float` literal")),
        Expr::Int(_) | Expr::Read(..) => Ok(integer),
        Expr::Field(base, field) => match expr_type(cx, scope, base)? {
            Ty::Record(index) => cx
                .module
                .field(index, field)
                .ok_or_else(|| unknown(cx, field)),
            _ => Err(unknown(cx, field)),
        },
        Expr::Record(index, _) => Ok(Ty::Record(*index)),
        Expr::Store(..) => Ok(Ty::Cells),
        Expr::Name(name) => scope.find(name).ok_or_else(|| unknown(cx, name)),
        Expr::Call(callee, _) => Ok(result_of(cx, callee).unwrap_or(integer)),
        Expr::Binary(Op::Add | Op::Sub | Op::Mul | Op::Div, ..) => {
            Err(refused(cx.def, "it does `Float` arithmetic"))
        }
        Expr::Bool(_) | Expr::Not(_) | Expr::Binary(..) => Ok(Ty::Bool),
    }
}

/// What a definition of the module answers; the builtins all answer the integer.
fn result_of(cx: &Cx<'_>, callee: &str) -> Option<Ty> {
    cx.module
        .defs
        .iter()
        .find(|def| def.name == callee)
        .map(|def| def.result)
}

fn unknown(cx: &Cx<'_>, name: &str) -> Refusal {
    refused(cx.def, &format!("`{name}` has no type the target can find"))
}
