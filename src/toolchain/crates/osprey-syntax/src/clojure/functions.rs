//! Functions of one or several argument counts, and what they capture.
//! Implements [FLAVOR-CLOJURE-FUNCTIONS].
use super::emit;
use super::form::{Form, Shape};
use super::lower::{Lowerer, Recur};
use super::scope::{body_name, Arities, Locals};
use osprey_ast::{Expr, Position, Stmt};

/// One `([parameters] body…)` of a function.
#[derive(Debug, Clone)]
pub(super) struct Arity {
    pub(super) parameters: Vec<Form>,
    pub(super) rest: Option<Form>,
    pub(super) body: Vec<Form>,
    pub(super) pos: Position,
}

impl Arity {
    fn read(items: &[Form], pos: Position) -> Option<Self> {
        let (written, body) = items.split_first()?;
        let written = written.as_vector()?;
        let is_rest = |form: &Form| form.as_symbol() == Some("&");
        let fixed = written.iter().position(is_rest).unwrap_or(written.len());
        let rest = match written.get(fixed..)? {
            [] => None,
            [_, rest] => Some(rest.clone()),
            _ => return None,
        };
        Some(Self {
            parameters: written.get(..fixed)?.to_vec(),
            rest,
            body: body.to_vec(),
            pos,
        })
    }

    /// `[x] body` is one arity, `([x] body) ([x y] body)` are two.
    pub(super) fn read_all(items: &[Form], pos: Position) -> Option<Vec<Self>> {
        if items.first()?.as_vector().is_some() {
            return Self::read(items, pos).map(|only| vec![only]);
        }
        items
            .iter()
            .map(|form| match &form.shape {
                Shape::List(items) => Self::read(items, form.pos),
                _ => None,
            })
            .collect()
    }

    pub(super) fn suffix(&self) -> String {
        match self.rest {
            Some(_) => "&".to_owned(),
            None => self.parameters.len().to_string(),
        }
    }
}

/// The counts `arities` take, or what is wrong with them together.
pub(super) fn counts(arities: &[Arity]) -> Result<(Vec<usize>, Option<usize>), &'static str> {
    let mut fixed: Vec<usize> = Vec::new();
    let mut rest = None;
    for arity in arities {
        let taken = arity.parameters.len();
        if arity.rest.is_some() {
            if rest.replace(taken).is_some() {
                return Err("This function has two bodies with `&`. Keep one.");
            }
        } else if fixed.contains(&taken) {
            return Err("This function has two bodies for the same number of arguments. Keep one.");
        } else {
            fixed.push(taken);
        }
    }
    if rest.is_some_and(|first| fixed.iter().any(|taken| *taken > first)) {
        return Err("This function has a body with more arguments than its body with `&`. Give the one with `&` the most.");
    }
    Ok((fixed, rest))
}

impl Lowerer<'_> {
    /// `(fn name? [parameters] body)`, lifted to the top level with the locals
    /// it uses as its first parameters.
    pub(super) fn function(&mut self, args: &[Form], pos: Position) -> Expr {
        let (own, items) = match args.split_first() {
            Some((first, rest)) if first.as_symbol().is_some() => (first.as_symbol(), rest),
            _ => (None, args),
        };
        let Some(arities) = Arity::read_all(items, pos) else {
            return self.usage("(fn [parameters] body)", pos);
        };
        let (fixed, rest) = match counts(&arities) {
            Ok(counts) => counts,
            Err(message) => return self.refuse(pos, message),
        };
        let label = self.lifted_name(own.unwrap_or("fn"));
        let written = Form::list(items.to_vec(), pos);
        let captures = self.captured(&[&written]);
        let shape = Arities {
            label: format!("{}/{}", self.space, own.unwrap_or("fn")),
            space: self.home.to_owned(),
            name: label.clone(),
            fixed,
            rest,
            captures: captures.held(),
        };
        for arity in &arities {
            let function = body_name(self.home, &label, &arity.suffix());
            let itself = own.map(|name| (name, shape.closure(pos)));
            let lifted = self.lower_body(&function, &label, &captures, arity, itself);
            self.statements.push(lifted);
        }
        shape.closure(pos)
    }

    /// The locals `forms` may use. A name one of them binds again is among them
    /// too, which costs a parameter and nothing else.
    pub(super) fn captured(&self, forms: &[&Form]) -> Locals {
        let mut found = Vec::new();
        for form in forms {
            form.symbols(&mut found);
        }
        self.locals.among(&found)
    }

    pub(super) fn lifted_name(&mut self, kind: &str) -> String {
        self.names.fresh(&format!("{}.{kind}", self.owner))
    }

    /// One body as a top-level function. `itself` is the name a function gives
    /// itself, and its value.
    pub(super) fn lower_body(
        &mut self,
        function: &str,
        owner: &str,
        captures: &Locals,
        arity: &Arity,
        itself: Option<(&str, Expr)>,
    ) -> Stmt {
        let outer_locals = std::mem::replace(&mut self.locals, captures.clone());
        let outer_owner = std::mem::replace(&mut self.owner, owner.to_owned());
        let mut statements = Vec::new();
        if let Some((name, value)) = itself
            && uses(&arity.body, name)
        {
            let held = self.add_local(name);
            statements.push(emit::binding(&held, value, arity.pos));
        }
        let mut parameters: Vec<_> = captures
            .held()
            .iter()
            .map(|name| emit::parameter(name, None))
            .collect();
        for pattern in arity.parameters.iter().chain(&arity.rest) {
            let held = self.take_parameter(pattern, &mut statements);
            parameters.push(emit::parameter(&held, Some(pattern.pos)));
        }
        let outer_recur = self.recur.replace(Recur {
            function: function.to_owned(),
            captures: captures.held(),
            takes: arity.parameters.len() + usize::from(arity.rest.is_some()),
        });
        let value = self.body(&arity.body, arity.pos);
        self.recur = outer_recur;
        self.locals = outer_locals;
        self.owner = outer_owner;
        let body = emit::block(statements, value);
        emit::function(function.to_owned(), parameters, body, Some(arity.pos))
    }

    /// The parameter that holds `pattern`, which is taken apart in the body.
    fn take_parameter(&mut self, pattern: &Form, statements: &mut Vec<Stmt>) -> String {
        match pattern.as_symbol() {
            Some(name) if name.starts_with('_') => {
                let held = self.names.fresh("_");
                self.locals.add(name, &held);
                held
            }
            Some(name) => self.add_local(name),
            None => {
                let held = self.names.fresh("_argument");
                self.bind(pattern, emit::name(&held), statements);
                held
            }
        }
    }
}

pub(super) fn uses(forms: &[Form], name: &str) -> bool {
    let mut found = Vec::new();
    for form in forms {
        form.symbols(&mut found);
    }
    found.contains(&name)
}

/// Whether `forms` may use a name that `pattern` binds.
pub(super) fn mentions(forms: &[Form], pattern: &Form) -> bool {
    let mut bound = Vec::new();
    pattern.symbols(&mut bound);
    bound.iter().any(|name| uses(forms, name))
}
