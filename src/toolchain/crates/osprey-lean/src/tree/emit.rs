//! Writes the enums and functions of a tree source.

use super::types::{binder, part, Cx, Held, Scope};
use super::{lists, owned, refused, Inductive, Module, Pattern, Term, TreeStyle, Ty};
use crate::refusal::Refusal;
use crate::rust_names::spelled;

/// Lines of Rust, indented when they are joined.
#[derive(Debug, Default)]
pub(super) struct Lines(pub(super) Vec<String>);

impl Lines {
    pub(super) fn push(&mut self, text: impl AsRef<str>) {
        self.0.extend(text.as_ref().lines().map(str::to_owned));
    }

    /// The lines, each as deep as the brackets open before it.
    fn joined(&self) -> String {
        let mut out = String::new();
        let mut depth = 0_usize;
        for line in &self.0 {
            let closes = usize::from(line.starts_with(['}', ')']));
            let opens = usize::from(line.ends_with(['{', '(']));
            if !line.is_empty() {
                out.push_str(&"    ".repeat(depth.saturating_sub(closes)));
            }
            out.push_str(line);
            out.push('\n');
            depth = (depth + opens).saturating_sub(closes);
        }
        out
    }
}

/// The Rust source of `module`.
pub(super) fn rust(file: &str, module: &Module, style: TreeStyle<'_>) -> Result<String, Refusal> {
    let owned = owned::parameters(module);
    let mut out = Lines::default();
    out.push(format!("// Generated from {file} by osprey-lean [MATH-CODE-TREE]. Do not edit: change the Lean source."));
    let Some(first) = module.defs.first() else {
        return Ok(out.joined());
    };
    let cx = |def| Cx {
        module,
        def,
        style,
        owned: &owned,
    };
    for ty in &module.types {
        enumeration(&cx(first), ty, &mut out);
    }
    for def in &module.defs {
        function(&cx(def), &mut out)?;
    }
    Ok(out.joined())
}

fn documented(doc: Option<&String>, otherwise: &str, out: &mut Lines) {
    let doc = doc.map_or(otherwise, String::as_str);
    for line in doc.lines() {
        out.push(format!("/// {line}").trim_end());
    }
}

/// `con` is `Con`.
fn variant(name: &str) -> String {
    let mut letters = name.chars();
    let first = letters.next().map(|letter| letter.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

fn enumeration(cx: &Cx<'_>, ty: &Inductive, out: &mut Lines) {
    out.push("\n");
    documented(ty.doc.as_ref(), &ty.name, out);
    out.push("#[derive(Debug, Clone, PartialEq)]");
    out.push(format!("pub enum {} {{", cx.type_name(&ty.name)));
    for constructor in &ty.constructors {
        let name = variant(&constructor.name);
        documented(constructor.doc.as_ref(), &format!("`{name}`."), out);
        match constructor.fields.as_slice() {
            [] => out.push(format!("{name},")),
            [(_, field)] => out.push(format!("{name}({}),", field_type(cx, field))),
            fields => {
                out.push(format!("{name} {{"));
                for (field, ty) in fields {
                    let field = spelled(field);
                    out.push(format!("/// Its `{field}`."));
                    out.push(format!("{field}: {},", field_type(cx, ty)));
                }
                out.push("},");
            }
        }
    }
    out.push("}");
}

/// A field that is itself a tree stands in a `Box`.
fn field_type(cx: &Cx<'_>, ty: &Ty) -> String {
    let own = cx.owned_type(ty);
    match ty {
        Ty::Named(_) => format!("Box<{own}>"),
        _ => own,
    }
}

fn function(cx: &Cx<'_>, out: &mut Lines) -> Result<(), Refusal> {
    let def = cx.def;
    let walk = lists::walk(cx);
    let changing = walk
        .as_ref()
        .map_or_else(Vec::new, |walk| lists::changing(cx, walk));
    let mut scope = Scope::default();
    let mut params = Vec::with_capacity(def.params.len());
    for (place, (name, ty)) in def.params.iter().enumerate() {
        let owned = cx.is_owned(&def.name, place);
        let held = if owned || ty.copied() {
            Held::Value
        } else {
            Held::Param
        };
        scope = scope.with(name, ty.clone(), held);
        let written = if owned {
            cx.owned_type(ty)
        } else {
            cx.param_type(ty)
        };
        let mutable = if changing.contains(&place) {
            "mut "
        } else {
            ""
        };
        params.push((ty, format!("{mutable}{}: {written}", spelled(name))));
    }
    out.push("\n");
    documented(def.doc.as_ref(), &format!("`{}`.", def.name), out);
    let visible = if cx.style.public.contains(&def.name.as_str()) {
        "#[must_use]
pub"
    } else {
        "pub(crate)"
    };
    out.push(format!(
        "{visible} fn {}({}) -> {} {{",
        spelled(&def.name),
        functions_last(params).join(", "),
        cx.owned_type(&def.result)
    ));
    match &walk {
        Some(walk) => lists::body(cx, walk, &scope, out)?,
        None => cx.answer(&scope, &def.body, out)?,
    }
    out.push("}");
    Ok(())
}

/// Lean recursion wants a function parameter first; Rust style puts a closure last.
pub(super) fn functions_last(all: Vec<(&Ty, String)>) -> Vec<String> {
    let (last, first): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|(ty, _)| matches!(ty, Ty::Function(..)));
    let ordered = first.into_iter().chain(last);
    ordered.map(|(_, text)| text).collect()
}

/// What writes the body of one arm.
type Arm<'a> = dyn FnMut(&Scope, &Term, &mut Lines) -> Result<(), Refusal> + 'a;

impl Cx<'_> {
    /// The statements that end in the value of `term`.
    pub(super) fn answer(
        &self,
        scope: &Scope,
        term: &Term,
        out: &mut Lines,
    ) -> Result<(), Refusal> {
        match term {
            Term::Let(name, value, body) => {
                let (line, scope) = self.bound(scope, name, value)?;
                out.push(line);
                self.answer(&scope, body, out)
            }
            Term::If(test, yes, no) => {
                out.push(format!("if {} {{", self.own(scope, test, &Ty::Bool)?));
                self.answer(scope, yes, out)?;
                out.push("} else {");
                self.answer(scope, no, out)?;
                out.push("}");
                Ok(())
            }
            Term::Match(value, arms) => {
                self.arms(scope, value, arms, out, &mut |scope, arm, out| {
                    self.answer(scope, arm, out)
                })
            }
            other => {
                out.push(self.own(scope, other, &self.def.result)?);
                Ok(())
            }
        }
    }

    /// `let name = value;` and the scope behind it.
    pub(super) fn bound(
        &self,
        scope: &Scope,
        name: &str,
        value: &Term,
    ) -> Result<(String, Scope), Refusal> {
        let ty = self.type_of(scope, value).ok_or_else(|| {
            refused(
                self.def,
                format_args!("the value of `{name}` does not say its type"),
            )
        })?;
        let line = format!("let {} = {};", spelled(name), self.own(scope, value, &ty)?);
        Ok((line, scope.with(name, ty, Held::Value)))
    }

    /// A `match`, with each arm's body written by `body`.
    pub(super) fn arms(
        &self,
        scope: &Scope,
        value: &Term,
        arms: &[(Pattern, Term)],
        out: &mut Lines,
        body: &mut Arm<'_>,
    ) -> Result<(), Refusal> {
        let ty = self
            .type_of(scope, value)
            .ok_or_else(|| refused(self.def, "a `match` takes apart what does not say its type"))?;
        let named = matches!(value, Term::Name(_));
        let held = if named && !ty.copied() {
            Held::Part
        } else {
            Held::Value
        };
        let text = match (&ty, held) {
            (Ty::Text, _) => format!("{}.as_str()", self.own(scope, value, &ty)?),
            (_, Held::Part) => self.borrow(scope, value, &ty)?,
            _ => self.own(scope, value, &ty)?,
        };
        if let [(pattern @ Pattern::Pair(..), arm)] = arms {
            let (pattern, inner) = self.pattern(scope, pattern, &ty, held, arm)?;
            out.push(format!("let {pattern} = {text};"));
            return body(&inner, arm, out);
        }
        out.push(format!("match {text} {{"));
        for (pattern, arm) in arms {
            let (pattern, inner) = self.pattern(scope, pattern, &ty, held, arm)?;
            out.push(format!("{pattern} => {{"));
            body(&inner, arm, out)?;
            out.push("}");
        }
        out.push("}");
        Ok(())
    }

    /// `pattern` in Rust, and the names it binds for `body`.
    pub(super) fn pattern(
        &self,
        scope: &Scope,
        pattern: &Pattern,
        ty: &Ty,
        held: Held,
        body: &Term,
    ) -> Result<(String, Scope), Refusal> {
        if let Some(rust) = binder(pattern, body) {
            let inner = match pattern {
                Pattern::Name(name) => scope.with(name, ty.clone(), held),
                _ => scope.clone(),
            };
            return Ok((rust, inner));
        }
        match (pattern, ty) {
            (Pattern::Word(value), Ty::Word) => Ok((value.to_string(), scope.clone())),
            (Pattern::Bool(value), Ty::Bool) => Ok((value.to_string(), scope.clone())),
            (Pattern::Text(value), Ty::Text) => Ok((format!("{value:?}"), scope.clone())),
            (Pattern::Pair(first, second), Ty::Pair(left, right)) => {
                let (first, scope) =
                    self.pattern(scope, first, left, part(held, left, false), body)?;
                let (second, scope) =
                    self.pattern(&scope, second, right, part(held, right, false), body)?;
                Ok((format!("({first}, {second})"), scope))
            }
            (Pattern::Make(name, parts), Ty::Option(item)) => {
                match (name.as_str(), parts.as_slice()) {
                    ("none", []) => Ok(("None".to_owned(), scope.clone())),
                    ("some", [inner]) => {
                        let (inner, scope) =
                            self.pattern(scope, inner, item, part(held, item, false), body)?;
                        Ok((format!("Some({inner})"), scope))
                    }
                    _ => Err(refused(self.def, "an `Option` is `none` or `some x`")),
                }
            }
            (Pattern::Make(name, parts), Ty::Named(_)) => {
                self.made_pattern(scope, (name, parts), ty, held, body)
            }
            _ => Err(refused(
                self.def,
                "a pattern does not fit the value it takes apart",
            )),
        }
    }

    fn made_pattern(
        &self,
        scope: &Scope,
        (name, parts): (&str, &[Pattern]),
        ty: &Ty,
        held: Held,
        body: &Term,
    ) -> Result<(String, Scope), Refusal> {
        let made = self.module.constructor(ty, name);
        let Some(made) = made.filter(|made| made.fields.len() == parts.len()) else {
            let why = format!(
                "`.{name}` with {} parts is no constructor here",
                parts.len()
            );
            return Err(refused(self.def, why));
        };
        let path = self.made(ty, name);
        let mut scope = scope.clone();
        let mut fields = Vec::with_capacity(parts.len());
        let mut unread = false;
        for ((field, ty), pattern) in made.fields.iter().zip(parts) {
            let held = part(held, ty, true);
            let (rust, inner) = self.pattern(&scope, pattern, ty, held, body)?;
            scope = inner;
            let field = spelled(field);
            match rust.as_str() {
                "_" if parts.len() > 1 => unread = true,
                _ if parts.len() == 1 => fields.push(rust),
                same if same == field => fields.push(field),
                _ => fields.push(format!("{field}: {rust}")),
            }
        }
        if unread {
            fields.push("..".to_owned());
        }
        let fields = fields.join(", ");
        let rust = match parts {
            [] => path,
            [_] => format!("{path}({fields})"),
            _ => format!("{path} {{ {fields} }}"),
        };
        Ok((rust, scope))
    }

    /// The Rust path of constructor `name` of `ty`.
    pub(super) fn made(&self, ty: &Ty, name: &str) -> String {
        let Ty::Named(ty) = ty else {
            return variant(name);
        };
        format!("{}::{}", self.type_name(ty), variant(name))
    }
}
