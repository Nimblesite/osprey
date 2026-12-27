//! Writes the operators of a tree source: truth, comparisons, `++` and what a text is made of.

use super::types::{Cx, Held, Scope};
use super::{lists, refused, Op, Term, Ty};
use crate::refusal::Refusal;
use crate::rust_names::spelled;

impl Cx<'_> {
    /// The type of what `toString` reads, when Rust writes it as Lean does.
    pub(super) fn shown(&self, scope: &Scope, term: &Term) -> Result<Ty, Refusal> {
        self.type_of(scope, term)
            .filter(|ty| matches!(ty, Ty::Word | Ty::Bool | Ty::Text))
            .ok_or_else(|| {
                refused(
                    self.def,
                    "`toString` reads what is no `UInt32`, `Bool` or `String`",
                )
            })
    }

    pub(super) fn binary(
        &self,
        scope: &Scope,
        op: Op,
        left: &Term,
        right: &Term,
        ty: &Ty,
    ) -> Result<String, Refusal> {
        match op {
            Op::Or | Op::And => {
                let symbol = if op == Op::Or { "||" } else { "&&" };
                let side = |term: &Term| {
                    let text = self.own(scope, term, &Ty::Bool)?;
                    Ok(match term {
                        Term::Binary(Op::Or | Op::And, ..) => format!("({text})"),
                        _ => operand(term, text),
                    })
                };
                Ok(format!("{} {symbol} {}", side(left)?, side(right)?))
            }
            Op::Eq | Op::Ne => self.compared(scope, op, left, right),
            Op::Append if *ty == Ty::Text => {
                let (mut shape, mut rest) = (String::new(), Vec::new());
                self.pieces(scope, left, &mut shape, &mut rest)?;
                self.pieces(scope, right, &mut shape, &mut rest)?;
                let given: Vec<String> = std::iter::once(format!("\"{shape}\""))
                    .chain(rest)
                    .collect();
                Ok(format!("format!({})", given.join(", ")))
            }
            Op::Append if lists::nothing(right) => self.own(scope, left, ty),
            Op::Append => {
                let scope = &scope.beside([left, right]);
                let start = self.own(scope, left, ty)?;
                let more = match right {
                    Term::List(items) if items.len() == 1 => {
                        let Ty::List(item) = ty else {
                            return Err(refused(self.def, "`++` joins what is no list"));
                        };
                        let one = items.first().map(|one| self.own(scope, one, item));
                        format!("push({})", one.transpose()?.unwrap_or_default())
                    }
                    _ => format!("extend({})", self.own(scope, right, ty)?),
                };
                Ok(format!(
                    "{{\nlet mut longer = {start};\nlonger.{more};\nlonger\n}}"
                ))
            }
            Op::Cons => match ty.item() {
                Some(entry) if ty.named_values().is_some() && lists::nothing(right) => {
                    let entry = self.own(scope, left, &entry)?;
                    Ok(format!("BTreeMap::from([{entry}])"))
                }
                _ => Err(refused(self.def, "`::` stands only in a walk along a list")),
            },
        }
    }

    /// The pieces of a text, as the shape of a `format!` and what fills it.
    fn pieces(
        &self,
        scope: &Scope,
        term: &Term,
        shape: &mut String,
        rest: &mut Vec<String>,
    ) -> Result<(), Refusal> {
        match term {
            Term::Text(text) => {
                let braces = text.replace('{', "{{").replace('}', "}}");
                shape.push_str(&braces.escape_debug().to_string());
            }
            Term::Binary(Op::Append, left, right) => {
                self.pieces(scope, left, shape, rest)?;
                self.pieces(scope, right, shape, rest)?;
            }
            Term::Call(name, arguments) if name == "toString" && arguments.len() == 1 => {
                for argument in arguments {
                    match self.shown(scope, argument)? {
                        Ty::Text => self.pieces(scope, argument, shape, rest)?,
                        ty => self.piece(scope, argument, &ty, shape, rest)?,
                    }
                }
            }
            Term::Call(name, arguments) if name == "decimal" && arguments.len() == 1 => {
                for argument in arguments {
                    self.piece(scope, argument, &Ty::Number, shape, rest)?;
                }
            }
            other => self.piece(scope, other, &Ty::Text, shape, rest)?,
        }
        Ok(())
    }

    /// One piece of a text, of type `ty`, which Rust writes as Lean does.
    fn piece(
        &self,
        scope: &Scope,
        term: &Term,
        ty: &Ty,
        shape: &mut String,
        rest: &mut Vec<String>,
    ) -> Result<(), Refusal> {
        match term {
            Term::Name(name) if scope.find(name).is_some_and(|(found, _)| found == ty) => {
                shape.push_str(&["{", &spelled(name), "}"].concat());
            }
            other => {
                shape.push_str("{}");
                rest.push(self.own(scope, other, ty)?);
            }
        }
        Ok(())
    }

    fn compared(
        &self,
        scope: &Scope,
        op: Op,
        left: &Term,
        right: &Term,
    ) -> Result<String, Refusal> {
        let ty = self
            .type_of(scope, left)
            .or_else(|| self.type_of(scope, right))
            .ok_or_else(|| refused(self.def, "a comparison does not say its type"))?;
        let symbol = if op == Op::Eq { "==" } else { "!=" };
        let part = |term: &Term| {
            let text = self.alone().bare(scope, term, &ty)?;
            let held = matches!(term, Term::Name(name) if scope.find(name).is_some_and(|(_, held)| held != Held::Param));
            Ok(if ty == Ty::Text && held {
                format!("{}.as_str()", text.trim_start_matches('&'))
            } else {
                side(term, text)
            })
        };
        Ok(format!("{} {symbol} {}", part(left)?, part(right)?))
    }
}

/// `text`, which says `term`, beside a comparison or in front of a method. Rust reads no comparison beside another one,
/// and binds both tighter than `&&` and `||`.
pub(super) fn side(term: &Term, text: String) -> String {
    match term {
        Term::Binary(Op::Or | Op::And | Op::Eq | Op::Ne, ..) => format!("({text})"),
        _ => operand(term, text),
    }
}

/// `text`, which says `term`, beside an operator or in front of a method: an `if` there would end the statement.
fn operand(term: &Term, text: String) -> String {
    match term {
        Term::If(..) | Term::Let(..) | Term::Match(..) => format!("({text})"),
        _ => text,
    }
}
