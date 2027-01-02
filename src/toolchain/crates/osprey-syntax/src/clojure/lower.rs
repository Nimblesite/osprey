//! Clojure forms → the Osprey AST that every flavor shares.
//! Implements [FLAVOR-CLOJURE-LOWERING].
use super::emit;
use super::form::{Form, Shape};
use super::library::Library;
use super::macros::{self, Names};
use super::scope::{Arities, Global, Locals};
use crate::SyntaxError;
use osprey_ast::{Expr, Position, Stmt};
use std::collections::{BTreeSet, HashMap};

/// Where `recur` goes: the function to call again, and what it takes.
#[derive(Debug, Clone)]
pub(super) struct Recur {
    pub(super) function: String,
    pub(super) captures: Vec<String>,
    pub(super) takes: usize,
}

/// Lowers the top-level forms of one file.
pub(super) struct Lowerer<'a> {
    pub(super) errors: Vec<SyntaxError>,
    /// The functions of Clojure's own libraries, when they are lowered already.
    pub(super) library: Option<&'a Library>,
    pub(super) globals: HashMap<String, Global>,
    /// `:as` names and referred names → the library name they stand for.
    pub(super) aliases: HashMap<String, String>,
    pub(super) referred: HashMap<String, String>,
    /// The namespace `ns` gives the file.
    pub(super) space: String,
    /// The namespace its lowered functions are in.
    pub(super) home: &'static str,
    pub(super) statements: Vec<Stmt>,
    /// The library functions the current form uses.
    pub(super) uses: BTreeSet<String>,
    pub(super) names: Names,
    pub(super) locals: Locals,
    pub(super) recur: Option<Recur>,
    /// The function being lowered, which names what is lifted out of it.
    pub(super) owner: String,
    /// The last form that runs when the program starts.
    pub(super) last_step: Option<String>,
    /// Calls of a declared function made before its `defn`.
    pub(super) early_calls: Vec<(String, usize, Position)>,
}

impl<'a> Lowerer<'a> {
    pub(super) fn new(library: Option<&'a Library>, space: &str) -> Self {
        Self {
            errors: Vec::new(),
            library,
            globals: HashMap::new(),
            aliases: HashMap::new(),
            referred: HashMap::new(),
            space: space.to_owned(),
            home: if library.is_some() {
                super::PROGRAM_NAMESPACE
            } else {
                super::BUNDLED_NAMESPACE
            },
            statements: Vec::new(),
            uses: BTreeSet::new(),
            names: Names::default(),
            locals: Locals::default(),
            recur: None,
            owner: String::new(),
            last_step: None,
            early_calls: Vec::new(),
        }
    }

    /// Reports `message` at `pos`. The program does not build, so any value does.
    pub(super) fn refuse(&mut self, pos: Position, message: impl Into<String>) -> Expr {
        self.report(pos, message);
        emit::nil()
    }

    pub(super) fn report(&mut self, pos: Position, message: impl Into<String>) {
        self.errors.push(SyntaxError {
            message: message.into(),
            position: pos,
        });
    }

    pub(super) fn report_unsupported(&mut self, pos: Position, construct: &str) {
        self.report(pos, crate::unsupported("Clojure", construct));
    }

    pub(super) fn report_usage(&mut self, form: &str, pos: Position) {
        self.report(pos, macros::usage(form));
    }

    pub(super) fn usage(&mut self, form: &str, pos: Position) -> Expr {
        self.report_usage(form, pos);
        emit::nil()
    }

    pub(super) fn unsupported(&mut self, pos: Position, construct: &str) -> Expr {
        self.refuse(pos, crate::unsupported("Clojure", construct))
    }

    /// `form` where its value is used by something else, so no `recur` in it.
    pub(super) fn inner(&mut self, form: &Form) -> Expr {
        let recur = self.recur.take();
        let value = self.tail(form);
        self.recur = recur;
        value
    }

    pub(super) fn inners(&mut self, forms: &[Form]) -> Vec<Expr> {
        forms.iter().map(|form| self.inner(form)).collect()
    }

    /// `form` where its value is the value of the whole body.
    pub(super) fn tail(&mut self, form: &Form) -> Expr {
        match &form.shape {
            Shape::Symbol(name) => self.symbol(name, form.pos),
            Shape::List(items) => self.list(items, form.pos),
            Shape::Vector(items) => {
                let items = self.inners(items);
                emit::kernel("vector", vec![emit::list(items)])
            }
            Shape::Map(items) => {
                self.refuse_duplicates(items.iter().step_by(2), "key");
                let items = self.inners(items);
                emit::kernel("literalTable", vec![emit::list(items)])
            }
            Shape::Set(items) => {
                self.refuse_duplicates(items.iter(), "value");
                let items = self.inners(items);
                emit::kernel("literalSet", vec![emit::list(items)])
            }
            Shape::Regex(_) => self.unsupported(form.pos, "regular expressions here"),
            _ => literal(form),
        }
    }

    /// Duplicates that can be read off the page. The runtime refuses those that only the values show.
    fn refuse_duplicates<'f>(&mut self, items: impl Iterator<Item = &'f Form>, what: &str) {
        let mut seen: Vec<&Shape> = Vec::new();
        for item in items {
            if is_constant_throughout(&item.shape) && seen.contains(&&item.shape) {
                self.report(
                    item.pos,
                    format!("This {what} is written twice. Remove one of them."),
                );
            }
            seen.push(&item.shape);
        }
    }

    fn symbol(&mut self, name: &str, pos: Position) -> Expr {
        if let Some(held) = self.locals.find(name) {
            return emit::name(held);
        }
        match self.global(name) {
            Some(Global::Value(held)) => emit::name(&held),
            Some(Global::Function(arities)) => arities.value(pos),
            Some(Global::Declared) => self.refuse(
                pos,
                format!("`{name}` is declared here but not defined yet. Pass it only to code after its `defn`."),
            ),
            None => self.unknown(name, pos),
        }
    }

    /// What `name` stands for outside the locals: the file's own definitions
    /// hide the library's.
    pub(super) fn global(&mut self, name: &str) -> Option<Global> {
        let own = name
            .strip_prefix(&format!("{}/", self.space))
            .unwrap_or(name);
        if let Some(found) = self.globals.get(own) {
            if self.library.is_none() {
                let _ = self.uses.insert(own.to_owned());
            }
            return Some(found.clone());
        }
        let full = self.library_name(name);
        let arities = self.library?.function(&full)?;
        let _ = self.uses.insert(full);
        Some(Global::Function(arities.clone()))
    }

    /// The library's name for `name`, through `:refer` and `:as`.
    fn library_name(&self, name: &str) -> String {
        if let Some(full) = self.referred.get(name) {
            return full.clone();
        }
        match name.split_once('/') {
            Some(("clojure.core", own)) if !own.is_empty() => own.to_owned(),
            Some((alias, own)) if !own.is_empty() => {
                let space = self.aliases.get(alias).map_or(alias, String::as_str);
                format!("{space}/{own}")
            }
            _ => name.to_owned(),
        }
    }

    fn unknown(&mut self, name: &str, pos: Position) -> Expr {
        if name == "&" || name.starts_with('%') {
            return self.refuse(pos, crate::unreadable_near(name));
        }
        if super::library::is_refused(name)
            || name.contains('/')
            || name.starts_with('.')
            || name.ends_with('.')
        {
            return self.unsupported(pos, &format!("`{name}`"));
        }
        self.refuse(
            pos,
            format!("Clojure cannot find `{name}` here. Define it above this line, or check its spelling."),
        )
    }

    fn list(&mut self, items: &[Form], pos: Position) -> Expr {
        let [head, args @ ..] = items else {
            return emit::kernel("listOf", vec![emit::list(Vec::new())]);
        };
        if let Some(name) = head.as_symbol()
            && self.locals.find(name).is_none()
        {
            return self.named_call(name, args, pos);
        }
        if let Shape::Keyword(_) = &head.shape
            && let [_] | [_, _] = args
        {
            let mut args = args.to_vec();
            args.insert(1, head.clone());
            return self.named_call("clojure.core/get", &args, pos);
        }
        if matches!(
            head.shape,
            Shape::Nil | Shape::Int(_) | Shape::Float(_) | Shape::Text(_) | Shape::Bool(_)
        ) {
            return self.refuse(head.pos, "This value is called like a function, and it is not one. Remove the brackets around it, or write a function first.");
        }
        let function = self.inner(head);
        let args = self.inners(args);
        emit::kernel("call", vec![function, emit::list(args)])
    }

    fn named_call(&mut self, name: &str, args: &[Form], pos: Position) -> Expr {
        if let Some(value) = self.special(name, args, pos) {
            return value;
        }
        if !self.globals.contains_key(name)
            && let Some(expand) = macros::find(name.strip_prefix("clojure.core/").unwrap_or(name))
        {
            return match expand(args, &mut self.names, pos) {
                Ok(form) => self.tail(&form),
                Err(message) => self.refuse(pos, message),
            };
        }
        if self.library.is_none()
            && !self.globals.contains_key(name)
            && let Some(own) = name.strip_prefix("osprey/")
        {
            return self.kernel_call(own, args);
        }
        if self.global(name).is_none() && super::library::is_refused(name) {
            // What stands inside a form nobody can read says nothing more.
            return self.unknown(name, pos);
        }
        let args = self.inners(args);
        match self.global(name) {
            Some(Global::Function(arities)) => {
                let given = args.len();
                arities.call(args).unwrap_or_else(|| {
                    self.refuse(pos, format!("`{name}` is called with {given} argument{}, but it takes {}. Pass that many.", if given == 1 { "" } else { "s" }, arities.wanted()))
                })
            }
            Some(Global::Value(held)) => {
                emit::kernel("call", vec![emit::name(&held), emit::list(args)])
            }
            Some(Global::Declared) => self.declared_call(name, args, pos),
            None => self.unknown(name, pos),
        }
    }

    /// A call of a function a later `defn` gives its body.
    fn declared_call(&mut self, name: &str, args: Vec<Expr>, pos: Position) -> Expr {
        let label = format!("{}/{name}", self.space);
        self.early_calls.push((name.to_owned(), args.len(), pos));
        let later = Arities {
            label,
            space: self.home.to_owned(),
            name: name.to_owned(),
            fixed: vec![args.len()],
            rest: None,
            captures: Vec::new(),
        };
        later.call(args).unwrap_or_else(emit::nil)
    }

    /// `(osprey/name …)` in the bundled library calls the runtime directly.
    fn kernel_call(&mut self, name: &str, args: &[Form]) -> Expr {
        let args = self.inners(args);
        let value = emit::kernel(name, args);
        if super::kernel::ANSWERS_BOOL.contains(&name) {
            return emit::held(value);
        }
        value
    }

    pub(super) fn test(&mut self, form: &Form) -> Expr {
        let value = self.inner(form);
        emit::kernel("truthy", vec![value])
    }

    /// The values of `forms` in order, and the last one's value.
    pub(super) fn body(&mut self, forms: &[Form], pos: Position) -> Expr {
        let Some((last, before)) = forms.split_last() else {
            return emit::nil();
        };
        let statements = before
            .iter()
            .filter(|form| !is_constant(&form.shape))
            .map(|form| emit::binding("_", self.inner(form), form.pos))
            .collect();
        let _ = pos;
        emit::block(statements, self.tail(last))
    }

    /// An Osprey name for the local `name` that hides no other.
    pub(super) fn add_local(&mut self, name: &str) -> String {
        let plain = name.starts_with(|first: char| first.is_ascii_lowercase())
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
        let held = if plain && !self.locals.is_taken(name) && !self.globals.contains_key(name) {
            name.to_owned()
        } else {
            let readable: String = name
                .chars()
                .map(|letter| {
                    if letter.is_ascii_alphanumeric() {
                        letter
                    } else {
                        '_'
                    }
                })
                .collect();
            self.names.fresh(&format!("_{readable}"))
        };
        self.locals.add(name, &held);
        held
    }
}

fn is_constant(shape: &Shape) -> bool {
    !matches!(
        shape,
        Shape::Symbol(_)
            | Shape::List(_)
            | Shape::Vector(_)
            | Shape::Map(_)
            | Shape::Set(_)
            | Shape::Refused
            | Shape::Regex(_)
    )
}

/// A constant, or a collection of nothing else at any depth.
fn is_constant_throughout(shape: &Shape) -> bool {
    match shape {
        Shape::Vector(items) | Shape::Map(items) | Shape::Set(items) => {
            items.iter().all(|item| is_constant_throughout(&item.shape))
        }
        _ => is_constant(shape),
    }
}

/// A form that is its own value.
fn literal(form: &Form) -> Expr {
    match &form.shape {
        Shape::Bool(value) => emit::held(Expr::Bool(*value)),
        Shape::Int(value) => emit::held(Expr::Integer(*value)),
        Shape::Float(value) if value.is_finite() => emit::held(Expr::Float(*value)),
        Shape::Float(value) => emit::kernel("special", vec![emit::text(&value.to_string())]),
        Shape::Text(value) => emit::held(emit::text(value)),
        Shape::Char(value) => emit::kernel("character", vec![emit::text(value)]),
        Shape::Keyword(name) => emit::kernel("keyword", vec![emit::text(name)]),
        _ => emit::nil(),
    }
}

/// `'form`: the form itself as data.
pub(super) fn quoted(form: &Form) -> Expr {
    let all = |items: &[Form]| emit::list(items.iter().map(quoted).collect());
    match &form.shape {
        Shape::Symbol(name) => emit::kernel("symbol", vec![emit::text(name)]),
        Shape::List(items) => emit::kernel("listOf", vec![all(items)]),
        Shape::Vector(items) => emit::kernel("vector", vec![all(items)]),
        Shape::Map(items) => emit::kernel("literalTable", vec![all(items)]),
        Shape::Set(items) => emit::kernel("literalSet", vec![all(items)]),
        _ => literal(form),
    }
}
