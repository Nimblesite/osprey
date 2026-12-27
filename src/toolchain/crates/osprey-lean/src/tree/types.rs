//! What type a term has, and how Rust holds the value a name stands for.

use super::{Def, Module, Op, Pattern, Term, TreeStyle, Ty};
use crate::rust_names::spelled;

/// How Rust holds what a name stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Held {
    /// The value itself.
    Value,
    /// A parameter's borrow: `&[T]`, `&str`, `&T`.
    Param,
    /// A borrow of a field or an item: `&Vec<T>`, `&String`, `&T`, `&u32`.
    Part,
    /// A borrow of a field that stands in a `Box`.
    Boxed,
    /// The value itself, which something beside this place reads too.
    Shared,
}

/// The names in scope, innermost last.
#[derive(Debug, Clone, Default)]
pub(super) struct Scope(Vec<(String, Ty, Held)>);

impl Scope {
    pub(super) fn with(&self, name: &str, ty: Ty, held: Held) -> Self {
        let mut all = self.clone();
        all.0.push((name.to_owned(), ty, held));
        all
    }

    /// This scope where `terms` stand side by side: none of them may take a value that another one reads.
    pub(super) fn beside<'t>(&self, terms: impl IntoIterator<Item = &'t Term>) -> Self {
        let terms: Vec<&Term> = terms.into_iter().collect();
        let mut all = self.clone();
        for (name, ty, held) in &mut all.0 {
            let readers = terms.iter().filter(|term| mentions(term, name)).count();
            if *held == Held::Value && !ty.copied() && readers > 1 {
                *held = Held::Shared;
            }
        }
        all
    }

    /// This scope inside a closure, which may run again: it takes no value from around it.
    pub(super) fn captured(&self) -> Self {
        let mut all = self.clone();
        for (_, ty, held) in &mut all.0 {
            if *held == Held::Value && !ty.copied() {
                *held = Held::Shared;
            }
        }
        all
    }

    /// This scope where `pattern` borrows from the value of `name`, so nothing may take that value.
    pub(super) fn borrowing(mut self, name: &Term, pattern: &Pattern) -> Self {
        for (known, ty, held) in &mut self.0 {
            let taken = matches!(name, Term::Name(name) if name == known) && !ty.copied();
            if taken && *held == Held::Value && binds(pattern) {
                *held = Held::Shared;
            }
        }
        self
    }

    pub(super) fn find(&self, name: &str) -> Option<(&Ty, Held)> {
        let found = self.0.iter().rev().find(|(known, _, _)| known == name);
        found.map(|(_, ty, held)| (ty, *held))
    }
}

/// One definition being written.
pub(super) struct Cx<'a> {
    pub(super) module: &'a Module,
    pub(super) def: &'a Def,
    pub(super) style: TreeStyle<'a>,
    /// The parameters that take their value, by definition and place.
    pub(super) owned: &'a [(String, usize)],
    /// Whether nothing around the term says its type to Rust, so an empty list and a large number have to.
    pub(super) alone: bool,
}

impl Cx<'_> {
    /// This definition where Rust learns the type of a term only from the term.
    pub(super) fn alone(&self) -> Self {
        self.with(true)
    }

    /// This definition where Rust knows the type of a term, as it does of what a definition is given.
    pub(super) fn known(&self) -> Self {
        self.with(false)
    }

    fn with(&self, alone: bool) -> Self {
        Self { alone, ..*self }
    }

    /// The Rust name of Lean's inductive type `name`.
    pub(super) fn type_name<'a>(&'a self, name: &'a str) -> &'a str {
        let given = self.style.names.iter().find(|(lean, _)| *lean == name);
        given.map_or(name, |(_, rust)| rust)
    }

    pub(super) fn is_owned(&self, def: &str, place: usize) -> bool {
        self.owned
            .iter()
            .any(|(name, index)| name == def && *index == place)
    }

    /// `ty` as an owned Rust type.
    pub(super) fn owned_type(&self, ty: &Ty) -> String {
        match ty {
            Ty::Word => "u32".to_owned(),
            Ty::Number => "i64".to_owned(),
            Ty::Bool => "bool".to_owned(),
            Ty::Text => "String".to_owned(),
            Ty::List(item) => format!("Vec<{}>", self.owned_type(item)),
            Ty::Option(item) => format!("Option<{}>", self.owned_type(item)),
            Ty::Pair(first, second) => {
                format!("({}, {})", self.owned_type(first), self.owned_type(second))
            }
            Ty::Map(value) => format!("BTreeMap<String, {}>", self.owned_type(value)),
            Ty::Named(name) => self.type_name(name).to_owned(),
            Ty::Function(params, result) => {
                let params: Vec<String> = params.iter().map(|ty| self.param_type(ty)).collect();
                let result = self.owned_type(result);
                format!("&mut impl FnMut({}) -> {result}", params.join(", "))
            }
        }
    }

    /// `ty` as the type of a parameter that borrows.
    pub(super) fn param_type(&self, ty: &Ty) -> String {
        match ty {
            Ty::Text => "&str".to_owned(),
            Ty::List(item) => {
                format!("&[{}]", self.owned_type(item))
            }
            Ty::Pair(..) | Ty::Map(_) | Ty::Option(_) | Ty::Named(_) => {
                format!("&{}", self.owned_type(ty))
            }
            Ty::Word | Ty::Number | Ty::Bool | Ty::Function(..) => self.owned_type(ty),
        }
    }

    /// The type of `term`, where the term itself says it.
    pub(super) fn type_of(&self, scope: &Scope, term: &Term) -> Option<Ty> {
        match term {
            Term::Name(name) => scope.find(name).map(|(ty, _)| ty.clone()),
            Term::Text(_) => Some(Ty::Text),
            Term::Word(_) => Some(Ty::Word),
            Term::Call(name, arguments) if name == "lookup" => {
                let map = self.type_of(scope, arguments.first()?)?;
                Some(Ty::Option(Box::new(map.named_values()?.clone())))
            }
            Term::Call(name, _) => self.result_of(scope, name),
            Term::List(items) => {
                let item = self.type_of(scope, items.first()?)?;
                Some(Ty::List(Box::new(item)))
            }
            Term::Pair(first, second) => Some(Ty::Pair(
                Box::new(self.type_of(scope, first)?),
                Box::new(self.type_of(scope, second)?),
            )),
            Term::Binary(Op::Append, left, right) => self
                .type_of(scope, left)
                .or_else(|| self.type_of(scope, right)),
            Term::Binary(Op::Cons, _, rest) => self.type_of(scope, rest),
            Term::Bool(_) | Term::Not(_) | Term::Binary(..) => Some(Ty::Bool),
            Term::If(_, yes, no) => self.type_of(scope, yes).or_else(|| self.type_of(scope, no)),
            Term::Make(..) | Term::Let(..) | Term::Match(..) | Term::Function(..) => None,
        }
    }

    fn result_of(&self, scope: &Scope, name: &str) -> Option<Ty> {
        if let Some((Ty::Function(_, result), _)) = scope.find(name) {
            return Some(result.as_ref().clone());
        }
        match name {
            "contains" | "isEmpty" => Some(Ty::Bool),
            "toString" | "decimal" => Some(Ty::Text),
            _ => self.module.def(name).map(|def| def.result.clone()),
        }
    }
}

/// How a name bound inside a value that is held as `held` holds its part of type `ty`.
pub(super) fn part(held: Held, ty: &Ty, boxed: bool) -> Held {
    match (held, ty) {
        (Held::Value | Held::Shared, _) => Held::Value,
        (_, Ty::Named(_)) if boxed => Held::Boxed,
        _ => Held::Part,
    }
}

/// Whether `term` mentions `name`.
pub(super) fn mentions(term: &Term, name: &str) -> bool {
    let any = |terms: &[Term]| terms.iter().any(|term| mentions(term, name));
    match term {
        Term::Name(found) => found == name,
        Term::Text(_) | Term::Word(_) | Term::Bool(_) => false,
        Term::Call(callee, arguments) => callee == name || any(arguments),
        Term::Make(_, terms) | Term::List(terms) => any(terms),
        Term::Not(inner) | Term::Function(_, inner) => mentions(inner, name),
        Term::Pair(first, second)
        | Term::Binary(_, first, second)
        | Term::Let(_, first, second) => mentions(first, name) || mentions(second, name),
        Term::If(test, yes, no) => [test, yes, no].into_iter().any(|term| mentions(term, name)),
        Term::Match(value, arms) => {
            mentions(value, name) || arms.iter().any(|(_, arm)| mentions(arm, name))
        }
    }
}

/// Whether `pattern` gives a part of the value a name.
fn binds(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Name(_) => true,
        Pattern::Make(_, parts) => parts.iter().any(binds),
        Pattern::Cons(first, second) | Pattern::Pair(first, second) => {
            binds(first) || binds(second)
        }
        _ => false,
    }
}

/// A pattern's name in Rust, `_` when nothing reads it.
pub(super) fn binder(pattern: &Pattern, body: &Term) -> Option<String> {
    match pattern {
        Pattern::Name(name) if mentions(body, name) => Some(spelled(name)),
        Pattern::Name(_) | Pattern::Any => Some("_".to_owned()),
        _ => None,
    }
}
