//! Writes the enums and functions of a tree source.

use super::types::{binder, mentions, part, Cx, Held, Scope};
use super::{lists, loops, owned, refused, Def, Inductive, Module, Pattern, Term, TreeStyle, Ty};
use crate::refusal::Refusal;
use crate::rust_names::spelled;

/// Lines of Rust, indented when they are joined.
#[derive(Debug, Default)]
pub(super) struct Lines(pub(super) Vec<String>);

impl Lines {
    pub(super) fn push(&mut self, text: impl AsRef<str>) {
        self.0.extend(text.as_ref().lines().map(str::to_owned));
    }

    /// Go from the `if` branch that ends here to the other one: behind the `if` when the branch left, else in an
    /// `else`, whose place is the answer.
    pub(super) fn otherwise(&mut self) -> Option<usize> {
        let last = self.0.last();
        let left = last.is_some_and(|line| line.starts_with("return "));
        let place = self.0.len();
        self.push(if left { "}" } else { "} else {" });
        (!left).then_some(place)
    }

    /// Close the `else` at `place`, or take it back when it does nothing.
    pub(super) fn close(&mut self, place: Option<usize>) {
        if let Some(place) = place {
            if self.0.len() == place + 1 {
                self.0.truncate(place);
            }
            self.push("}");
        }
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
    // A type is written outside every definition, and a source may hold types alone.
    let outside = Def {
        name: String::new(),
        doc: None,
        params: Vec::new(),
        result: Ty::Bool,
        body: Term::Bool(false),
    };
    let cx = |def| Cx {
        module,
        def,
        style,
        owned: &owned,
        alone: false,
    };
    let (types, defs) = module.imported;
    for ty in module.types.iter().skip(types) {
        enumeration(&cx(&outside), ty, &mut out);
    }
    for def in module.defs.iter().skip(defs) {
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
    let visible = if cx.style.public.contains(&ty.name.as_str()) {
        "pub"
    } else {
        "pub(crate)"
    };
    out.push(format!("{visible} enum {} {{", cx.type_name(&ty.name)));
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
    let again = loops::changing(def);
    let walk = lists::walk(def).filter(|_| again.is_none());
    let walked = walk.as_ref().map(|walk| {
        let changes = walk.changes(def).into_iter();
        changes.map(|(place, _)| place).collect()
    });
    let changing = again.clone().or(walked).unwrap_or_default();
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
        None if again.is_some() => loops::body(cx, &scope, out)?,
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

/// Whether an arm gives the whole value a name that it reads.
fn names_whole((pattern, body): &(Pattern, Term)) -> bool {
    matches!(pattern, Pattern::Name(name) if mentions(body, name))
}

/// What writes the body of one arm.
pub(super) type Arm<'a> = dyn FnMut(&Scope, &Term, &mut Lines) -> Result<(), Refusal> + 'a;

impl Cx<'_> {
    /// The statements that end in the value of `term`.
    pub(super) fn answer(
        &self,
        scope: &Scope,
        term: &Term,
        out: &mut Lines,
    ) -> Result<(), Refusal> {
        self.branches(scope, term, out, &mut |scope, answer, out| {
            out.push(self.own(scope, answer, &self.def.result)?);
            Ok(())
        })
    }

    /// `term` as statements, with what ends each of its branches written by `end`.
    pub(super) fn branches(
        &self,
        scope: &Scope,
        term: &Term,
        out: &mut Lines,
        end: &mut Arm<'_>,
    ) -> Result<(), Refusal> {
        match term {
            Term::Let(name, value, body) => {
                let before = scope.beside([value.as_ref(), body.as_ref()]);
                let ty = self.type_of(scope, value).ok_or_else(|| {
                    let why = format!("the value of `{name}` does not say its type");
                    refused(self.def, why)
                })?;
                let value = self.alone().own(&before, value, &ty)?;
                out.push(format!("let {} = {value};", spelled(name)));
                self.branches(&scope.with(name, ty, Held::Value), body, out, end)
            }
            Term::If(test, yes, no) => {
                let before = scope.beside([test.as_ref(), yes.as_ref(), no.as_ref()]);
                out.push(format!("if {} {{", self.own(&before, test, &Ty::Bool)?));
                self.branches(scope, yes, out, end)?;
                let after = out.otherwise();
                self.branches(scope, no, out, end)?;
                out.close(after);
                Ok(())
            }
            Term::Match(value, arms) => {
                self.arms(scope, value, arms, out, &mut |scope, arm, out| {
                    self.branches(scope, arm, out, end)
                })
            }
            other => end(scope, other, out),
        }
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
        if let (Some(taken), Some(item)) = (self.takes(scope, value, &ty, arms), ty.item()) {
            return self.taking(scope, &taken, &item, out, body);
        }
        // An arm may read again what the value is worked out from.
        let before = scope.beside(std::iter::once(value).chain(arms.iter().map(|(_, arm)| arm)));
        let (text, held) = self.alone().taken_apart(&before, value, &ty, arms)?;
        if let [(shape @ Pattern::Pair(..), arm)] = arms {
            let (pattern, inner) = self.pattern(scope, shape, &ty, held, arm)?;
            out.push(format!("let {pattern} = {text};"));
            return body(&inner.borrowing(value, shape), arm, out);
        }
        out.push(format!("match {text} {{"));
        for (shape, arm) in arms {
            let (pattern, inner) = self.pattern(scope, shape, &ty, held, arm)?;
            out.push(format!("{pattern} => {{"));
            body(&inner.borrowing(value, shape), arm, out)?;
            out.push("}");
        }
        out.push("}");
        Ok(())
    }

    /// What a `match` takes apart, and how it holds the value: borrowed when the value stays where it is. Rust takes a
    /// text and a list apart as a `&str` and a slice, so a name for the whole of one is held as a parameter is.
    fn taken_apart(
        &self,
        scope: &Scope,
        value: &Term,
        ty: &Ty,
        arms: &[(Pattern, Term)],
    ) -> Result<(String, Held), Refusal> {
        let slice = match ty {
            Ty::Text => ".as_str()",
            Ty::List(_) => ".as_slice()",
            _ => "",
        };
        match value {
            // The map answers with a borrow of its value, which is no `Option` that an arm could hand on whole.
            Term::Call(name, arguments) if name == "lookup" && !arms.iter().any(names_whole) => {
                Ok((self.entry(scope, arguments)?, Held::Part))
            }
            Term::Name(name) if !slice.is_empty() && scope.find(name).is_some() => {
                let param = matches!(scope.find(name), Some((_, Held::Param)));
                let slice = if param { "" } else { slice };
                Ok((format!("{}{slice}", spelled(name)), Held::Param))
            }
            Term::Name(_) if !ty.copied() => Ok((self.bare(scope, value, ty)?, Held::Part)),
            // The fields of a tree that are trees stand in a `Box`, which no arm hands on.
            _ if matches!(ty, Ty::Named(_)) => {
                Ok((format!("&{}", self.receiver(scope, value, ty)?), Held::Part))
            }
            _ if slice.is_empty() => Ok((self.own(scope, value, ty)?, Held::Value)),
            _ => Ok((
                format!("{}{slice}", self.receiver(scope, value, ty)?),
                Held::Param,
            )),
        }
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
            (Pattern::Word(value), Ty::Word | Ty::Number) => Ok((value.to_string(), scope.clone())),
            (Pattern::Bool(value), Ty::Bool) => Ok((value.to_string(), scope.clone())),
            (Pattern::Text(value), Ty::Text) => Ok((format!("{value:?}"), scope.clone())),
            (Pattern::Empty, Ty::List(_)) => Ok(("[]".to_owned(), scope.clone())),
            (Pattern::Cons(first, rest), Ty::List(item)) => {
                let (first, scope) =
                    self.inner(scope, first, item, part(held, item, false), body)?;
                let (rest, scope) = self.pattern(&scope, rest, ty, Held::Param, body)?;
                // The rest is a name, or a pattern of its own whose items stand behind this one.
                let rest = match rest
                    .strip_prefix('[')
                    .and_then(|rest| rest.strip_suffix(']'))
                {
                    Some("") => String::new(),
                    Some(items) => format!(", {items}"),
                    None if rest == "_" => ", ..".to_owned(),
                    None => format!(", {rest} @ .."),
                };
                Ok((format!("[{first}{rest}]"), scope))
            }
            (Pattern::Pair(first, second), Ty::Pair(left, right)) => {
                let (first, scope) =
                    self.inner(scope, first, left, part(held, left, false), body)?;
                let (second, scope) =
                    self.inner(&scope, second, right, part(held, right, false), body)?;
                Ok((format!("({first}, {second})"), scope))
            }
            (Pattern::Make(name, parts), Ty::Option(item)) => {
                match (name.as_str(), parts.as_slice()) {
                    ("none", []) => Ok(("None".to_owned(), scope.clone())),
                    ("some", [inner]) => {
                        let (inner, scope) =
                            self.inner(scope, inner, item, part(held, item, false), body)?;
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

    /// [`Self::pattern`] for a part of a value. Rust holds a text, a list and a tree there in a `String`, a `Vec` and a
    /// `Box`, and no pattern looks into one of those.
    pub(super) fn inner(
        &self,
        scope: &Scope,
        pattern: &Pattern,
        ty: &Ty,
        held: Held,
        body: &Term,
    ) -> Result<(String, Scope), Refusal> {
        match pattern {
            Pattern::Text(_) => Err(self.inside("a text")),
            Pattern::Empty | Pattern::Cons(..) => Err(self.inside("a list")),
            _ => self.pattern(scope, pattern, ty, held, body),
        }
    }

    fn inside(&self, what: &str) -> Refusal {
        let why = format!("a pattern takes {what} apart inside another value; name it there and match it on its own");
        refused(self.def, why)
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
            if matches!((ty, pattern), (Ty::Named(_), Pattern::Make(..))) {
                return Err(self.inside("a tree"));
            }
            let (rust, inner) = self.inner(&scope, pattern, ty, held, body)?;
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
