//! Writes the terms of a tree source as Rust expressions.

use super::emit::{functions_last, Lines};
use super::types::{binder, mentions, Cx, Held, Scope};
use super::{lists, refused, Def, Op, Pattern, Term, Ty};
use crate::refusal::Refusal;
use crate::rust_names::spelled;

impl Cx<'_> {
    /// `term` as an expression that borrows a value of type `ty`, or copies one that Rust copies.
    pub(super) fn borrow(&self, scope: &Scope, term: &Term, ty: &Ty) -> Result<String, Refusal> {
        if ty.copied() {
            return self.own(scope, term, ty);
        }
        self.written_as(scope, term, ty)?;
        match term {
            Term::Name(name) => match scope.find(name) {
                Some((_, Held::Value | Held::Shared)) => Ok(format!("&{}", spelled(name))),
                Some(_) => Ok(spelled(name)),
                None => Err(refused(self.def, format_args!("`{name}` is not known"))),
            },
            Term::Text(text) => Ok(format!("{text:?}")),
            other => Ok(format!("&{}", self.own(scope, other, ty)?)),
        }
    }

    /// `term` as an expression whose value, of type `ty`, belongs to whoever reads it.
    pub(super) fn own(&self, scope: &Scope, term: &Term, ty: &Ty) -> Result<String, Refusal> {
        self.written_as(scope, term, ty)?;
        match term {
            Term::Name(name) => self.own_name(scope, name, ty),
            Term::Text(text) if text.is_empty() => Ok("String::new()".to_owned()),
            Term::Text(text) => Ok(format!("{text:?}.to_owned()")),
            // Rust takes a number for an `i32` where nothing says that it is another.
            Term::Word(value) if self.alone && i32::try_from(*value).is_err() => {
                Ok(format!("{value}_u32"))
            }
            Term::Word(value) => Ok(value.to_string()),
            Term::Bool(value) => Ok(value.to_string()),
            Term::Make(name, parts) => self.make(scope, name, parts, ty),
            Term::Call(name, arguments) => self.call(scope, name, arguments),
            Term::List(items) => self.list(scope, items, ty),
            Term::Pair(first, second) => {
                let Ty::Pair(left, right) = ty else {
                    return Err(refused(self.def, "a pair stands where none is expected"));
                };
                let scope = &scope.beside([first.as_ref(), second.as_ref()]);
                let first = self.own(scope, first, left)?;
                Ok(format!("({first}, {})", self.own(scope, second, right)?))
            }
            Term::Not(inner) => {
                let text = self.own(scope, inner, &Ty::Bool)?;
                Ok(match inner.as_ref() {
                    Term::Binary(..) => format!("!({text})"),
                    _ => format!("!{text}"),
                })
            }
            Term::Binary(op, left, right) => self.binary(scope, *op, left, right, ty),
            Term::If(..) | Term::Let(..) | Term::Match(..) => {
                let mut out = Lines::default();
                self.nested(scope, term, ty, &mut out)?;
                // A pair is taken apart by a `let` too.
                let several = match term {
                    Term::Match(_, arms) => matches!(arms.as_slice(), [(Pattern::Pair(..), _)]),
                    other => matches!(other, Term::Let(..)),
                };
                let text = out.0.join("\n");
                Ok(if several {
                    format!("{{\n{text}\n}}")
                } else {
                    text
                })
            }
            Term::Function(..) => Err(refused(self.def, "a function is only an argument")),
        }
    }

    /// Refuses a term of another type than `ty`. Lean takes one where it has a coercion, such as a list for a `Map` or an
    /// `x` for `some x`, and runs that; the Rust would have no conversion. A term that does not say its type is taken
    /// apart, and its parts come here ([MATH-CODE-TREE-TYPES]).
    fn written_as(&self, scope: &Scope, term: &Term, ty: &Ty) -> Result<(), Refusal> {
        let found = self.type_of(scope, term).or_else(|| match term {
            Term::Name(name) => self.module.def(name).map(|def| def.result.clone()),
            _ => None,
        });
        match found.filter(|found| found != ty) {
            Some(found) => Err(refused(
                self.def,
                format_args!("a {found:?} stands where a {ty:?} is expected"),
            )),
            None => Ok(()),
        }
    }

    /// `name` as a function that a definition takes. Rust has no conversion from a definition, or from a function that
    /// answers another type.
    fn function(&self, scope: &Scope, name: &str, ty: &Ty) -> Result<String, Refusal> {
        match scope.find(name) {
            Some((found, _)) if found == ty => Ok(spelled(name)),
            _ => Err(refused(
                self.def,
                format_args!("`{name}` is no function parameter of the type {ty:?}; write `fun`"),
            )),
        }
    }

    /// The type of what `toString` reads, when Rust writes it as Lean does.
    fn shown(&self, scope: &Scope, term: &Term) -> Result<Ty, Refusal> {
        self.type_of(scope, term)
            .filter(|ty| matches!(ty, Ty::Word | Ty::Bool | Ty::Text))
            .ok_or_else(|| {
                refused(
                    self.def,
                    "`toString` reads what is no `UInt32`, `Bool` or `String`",
                )
            })
    }

    /// [`Self::answer`] for a value that is not the definition's own.
    fn nested(&self, scope: &Scope, term: &Term, ty: &Ty, out: &mut Lines) -> Result<(), Refusal> {
        let def = Def {
            result: ty.clone(),
            ..self.def.clone()
        };
        let inner = Cx {
            def: &def,
            module: self.module,
            style: self.style,
            owned: self.owned,
            alone: self.alone,
        };
        inner.answer(scope, term, out)
    }

    fn own_name(&self, scope: &Scope, name: &str, ty: &Ty) -> Result<String, Refusal> {
        let rust = spelled(name);
        let Some((_, held)) = scope.find(name) else {
            let constant = self.module.def(name).filter(|def| def.params.is_empty());
            return constant
                .map(|_| format!("{rust}()"))
                .ok_or_else(|| refused(self.def, format_args!("`{name}` is not known")));
        };
        Ok(match (held, ty) {
            (Held::Value, _) => rust,
            (_, Ty::Word | Ty::Bool) => format!("*{rust}"),
            (Held::Boxed, _) => format!("(**{rust}).clone()"),
            (Held::Param, Ty::Text) => format!("{rust}.to_owned()"),
            (Held::Param, Ty::List(_)) => format!("{rust}.to_vec()"),
            _ => format!("{rust}.clone()"),
        })
    }

    fn list(&self, scope: &Scope, items: &[Term], ty: &Ty) -> Result<String, Refusal> {
        if let (Ty::Map(_), []) = (ty, items) {
            return Ok("BTreeMap::new()".to_owned());
        }
        let Ty::List(item) = ty else {
            return Err(refused(self.def, "a list stands where none is expected"));
        };
        let scope = &scope.beside(items);
        let owned = items.iter().map(|term| self.own(scope, term, item));
        let owned = owned.collect::<Result<Vec<_>, _>>()?.join(", ");
        Ok(match items {
            [] if self.alone => format!("Vec::<{}>::new()", self.owned_type(item)),
            [] => "Vec::new()".to_owned(),
            _ => format!("vec![{owned}]"),
        })
    }

    fn make(&self, scope: &Scope, name: &str, parts: &[Term], ty: &Ty) -> Result<String, Refusal> {
        if let Ty::Option(item) = ty {
            return match (name, parts) {
                ("none", []) => Ok("None".to_owned()),
                ("some", [value]) => Ok(format!("Some({})", self.own(scope, value, item)?)),
                _ => Err(refused(self.def, "an `Option` is `none` or `some x`")),
            };
        }
        let made = self.module.constructor(ty, name);
        let Some(made) = made.filter(|made| made.fields.len() == parts.len()) else {
            let why = format!(
                "`.{name}` with {} parts is no constructor here",
                parts.len()
            );
            return Err(refused(self.def, why));
        };
        let path = self.made(ty, name);
        let scope = &scope.beside(parts);
        let mut fields = Vec::with_capacity(parts.len());
        for ((field, ty), part) in made.fields.iter().zip(parts) {
            let value = self.own(scope, part, ty)?;
            let value = match ty {
                Ty::Named(_) => format!("Box::new({value})"),
                _ => value,
            };
            let field = spelled(field);
            fields.push(if parts.len() == 1 || value == field {
                value
            } else {
                format!("{field}: {value}")
            });
        }
        Ok(match parts {
            [] => path,
            [_] => format!("{path}({})", fields.join(", ")),
            _ => format!("{path} {{ {} }}", fields.join(", ")),
        })
    }

    fn call(&self, scope: &Scope, name: &str, arguments: &[Term]) -> Result<String, Refusal> {
        if let Some((Ty::Function(params, _), _)) = scope.find(name) {
            if arguments.iter().any(|argument| mentions(argument, name)) {
                let why = format!("it calls `{name}` while it works out what to give `{name}`; bind that with `let` first");
                return Err(refused(self.def, why));
            }
            let mut given = Vec::with_capacity(arguments.len());
            for (argument, ty) in arguments.iter().zip(params) {
                given.push(self.borrow(scope, argument, ty)?);
            }
            return Ok(format!("{}({})", spelled(name), given.join(", ")));
        }
        let Some(callee) = self.module.def(name) else {
            return self.built_in(scope, name, arguments);
        };
        if callee.params.len() != arguments.len() {
            let why = format!("it calls `{name}` with {} arguments", arguments.len());
            return Err(refused(self.def, why));
        }
        let scope = &scope.beside(arguments);
        let mut given = Vec::with_capacity(arguments.len());
        for (place, (argument, (_, ty))) in arguments.iter().zip(&callee.params).enumerate() {
            let text = match (ty, argument) {
                (Ty::Function(params, result), Term::Function(names, body)) => {
                    self.closure(scope, (names, body), params, result)?
                }
                (Ty::Function(..), Term::Name(name)) => self.function(scope, name, ty)?,
                (Ty::Function(..), _) => {
                    return Err(refused(
                        self.def,
                        "a function argument is a name or a `fun`",
                    ))
                }
                _ if self.is_owned(name, place) => self.own(scope, argument, ty)?,
                _ => self.borrow(scope, argument, ty)?,
            };
            given.push((ty, text));
        }
        let given = functions_last(given).join(", ");
        Ok(format!("{}({given})", spelled(name)))
    }

    fn closure(
        &self,
        scope: &Scope,
        (names, body): (&[String], &Term),
        params: &[Ty],
        result: &Ty,
    ) -> Result<String, Refusal> {
        let mut inner = scope.captured();
        let mut written = Vec::with_capacity(names.len());
        for (name, ty) in names.iter().zip(params) {
            let held = if ty.copied() {
                Held::Value
            } else {
                Held::Param
            };
            let pattern = Pattern::Name(name.clone());
            written.push(binder(&pattern, body).unwrap_or_default());
            inner = inner.with(name, ty.clone(), held);
        }
        let value = self.own(&inner, body, result)?;
        Ok(format!("&mut |{}| {value}", written.join(", ")))
    }

    fn built_in(&self, scope: &Scope, name: &str, arguments: &[Term]) -> Result<String, Refusal> {
        let typed = |term| {
            self.type_of(scope, term).ok_or_else(|| {
                refused(
                    self.def,
                    format_args!("`{name}` reads what does not say its type"),
                )
            })
        };
        match (name, arguments) {
            ("lookup", _) => Ok(format!("{}.cloned()", self.entry(scope, arguments)?)),
            ("contains", [list, item]) => {
                let list_ty = typed(list)?;
                let item_ty = list_ty
                    .item()
                    .ok_or_else(|| refused(self.def, "`contains` reads no list"))?;
                let list = self.receiver(scope, list, &list_ty)?;
                if item_ty.copied() {
                    let item = self.own(scope, item, &item_ty)?;
                    return Ok(format!("{list}.contains({})", borrowed(&item)));
                }
                let text = self.borrow(scope, item, &item_ty)?;
                // `contains` wants a `&String`, which a literal and a `&str` are not.
                let slice = matches!(item, Term::Text(_))
                    || matches!(item, Term::Name(name) if matches!(scope.find(name), Some((_, Held::Param))));
                Ok(if item_ty == Ty::Text && slice {
                    format!("{list}.iter().any(|one| one == {text})")
                } else {
                    format!("{list}.contains({text})")
                })
            }
            ("isEmpty", [list]) => {
                let list = self.receiver(scope, list, &typed(list)?)?;
                Ok(format!("{list}.is_empty()"))
            }
            ("toString", [value]) => {
                let value = self.receiver(scope, value, &self.shown(scope, value)?)?;
                Ok(format!("{value}.to_string()"))
            }
            _ => Err(refused(
                self.def,
                format_args!("it calls `{name}`, which is not here"),
            )),
        }
    }

    /// `entries.lookup name`: a borrow of what the map holds for `name`.
    pub(super) fn entry(&self, scope: &Scope, arguments: &[Term]) -> Result<String, Refusal> {
        let ty = arguments
            .first()
            .and_then(|entries| self.type_of(scope, entries));
        match (arguments, ty) {
            ([entries, name], Some(ty)) if ty.named_values().is_some() => {
                let entries = self.receiver(scope, entries, &ty)?;
                let name = self.borrow(scope, name, &Ty::Text)?;
                Ok(format!("{entries}.get({name})"))
            }
            _ => Err(refused(self.def, "`lookup` reads a map")),
        }
    }

    /// `term` in front of a method call.
    pub(super) fn receiver(&self, scope: &Scope, term: &Term, ty: &Ty) -> Result<String, Refusal> {
        if let Term::Name(name) = term {
            return Ok(spelled(name));
        }
        let text = self.alone().own(scope, term, ty)?;
        Ok(match term {
            Term::Not(_) => format!("({text})"),
            // A `{ … }` in front of a method would end the statement.
            Term::Binary(Op::Append, ..) if *ty != Ty::Text => format!("({text})"),
            _ => side(term, text),
        })
    }

    fn binary(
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
            let text = self.alone().borrow(scope, term, &ty)?;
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
fn side(term: &Term, text: String) -> String {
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

/// A borrow of `value`, which may itself be read through a borrow.
fn borrowed(value: &str) -> String {
    value
        .strip_prefix('*')
        .map_or_else(|| format!("&{value}"), str::to_owned)
}
