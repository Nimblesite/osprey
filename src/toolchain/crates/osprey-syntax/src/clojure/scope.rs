//! What a Clojure name stands for: a local, a `def`, a function or nothing.
//! Implements [FLAVOR-CLOJURE-NAMES].
use super::emit;
use osprey_ast::{Expr, Position};

/// The arguments a function is called with as a value. No program can write it.
const ARGS: &str = "__clojure#args";

/// The argument counts a function takes, and where each body was put.
#[derive(Debug, Clone)]
pub(super) struct Arities {
    /// The name Clojure's own errors call it by.
    pub(super) label: String,
    /// The namespace its bodies are in, and its name there.
    pub(super) space: String,
    pub(super) name: String,
    /// Argument counts with a body of their own.
    pub(super) fixed: Vec<usize>,
    /// How many arguments come before `& rest`, if it takes any number.
    pub(super) rest: Option<usize>,
    /// Outer locals every body takes first.
    pub(super) captures: Vec<String>,
}

impl Arities {
    fn call_body(&self, suffix: &str, arguments: Vec<Expr>) -> Expr {
        let mut all: Vec<_> = self.captures.iter().map(|name| emit::name(name)).collect();
        all.extend(arguments);
        Expr::call(emit::name(&body_name(&self.space, &self.name, suffix)), all)
    }

    /// A call with `arguments`, or `None` when no body takes that many.
    pub(super) fn call(&self, mut arguments: Vec<Expr>) -> Option<Expr> {
        if self.fixed.contains(&arguments.len()) {
            return Some(self.call_body(&arguments.len().to_string(), arguments));
        }
        let first = self.rest.filter(|first| *first <= arguments.len())?;
        let rest = arguments.split_off(first);
        arguments.push(if rest.is_empty() {
            emit::nil()
        } else {
            emit::kernel("sequence", vec![emit::list(rest)])
        });
        Some(self.call_body("&", arguments))
    }

    /// The function as a value.
    pub(super) fn value(&self, position: Position) -> Expr {
        if self.space == super::BUNDLED_NAMESPACE && self.captures.is_empty() {
            return Expr::call(emit::name(&self.value_name()), Vec::new());
        }
        self.closure(position)
    }

    /// The bundled function that answers this one as a value, so a program that
    /// passes `+` around does not write it out each time.
    pub(super) fn value_name(&self) -> String {
        body_name(&self.space, &self.name, "value")
    }

    /// A closure that picks the body by how many arguments come.
    pub(super) fn closure(&self, position: Position) -> Expr {
        let args = || emit::name(ARGS);
        let at = |index: usize| {
            let index = Expr::Integer(i64::try_from(index).unwrap_or(i64::MAX));
            emit::kernel("at", vec![args(), index])
        };
        let count = |count: usize| Expr::Integer(i64::try_from(count).unwrap_or(i64::MAX));
        let wrong = emit::kernel("arity", vec![emit::text(&self.label), args()]);
        let otherwise = self.rest.map_or(wrong.clone(), |first| {
            let mut arguments: Vec<_> = (0..first).map(at).collect();
            arguments.push(emit::kernel("restFrom", vec![args(), count(first)]));
            let enough = emit::kernel("hasAtLeast", vec![args(), count(first)]);
            emit::branch(enough, self.call_body("&", arguments), wrong)
        });
        let mut arms: Vec<_> = self
            .fixed
            .iter()
            .map(|taken| {
                let arguments = (0..*taken).map(at).collect();
                emit::literal_arm(count(*taken), self.call_body(&taken.to_string(), arguments))
            })
            .collect();
        arms.push(osprey_ast::MatchArm {
            pattern: osprey_ast::Pattern::Wildcard,
            body: otherwise,
        });
        let chosen = Expr::Match {
            value: Box::new(emit::kernel("argCount", vec![args()])),
            arms,
        };
        emit::kernel(
            "function",
            vec![emit::over_arguments(ARGS, chosen, position)],
        )
    }

    /// The argument counts it takes, in words.
    pub(super) fn wanted(&self) -> String {
        let mut counts: Vec<_> = self.fixed.iter().map(ToString::to_string).collect();
        if let Some(first) = self.rest {
            counts.push(format!("{first} or more"));
        }
        let last = counts.pop().unwrap_or_default();
        if counts.is_empty() {
            return last;
        }
        format!("{} or {last}", counts.join(", "))
    }
}

/// The linkage name of one body of the function `name`.
pub(super) fn body_name(space: &str, name: &str, suffix: &str) -> String {
    emit::linked(space, &format!("{name}/{suffix}"))
}

/// What a name defined at the top level stands for.
#[derive(Debug, Clone)]
pub(super) enum Global {
    /// `(def name value)`.
    Value(String),
    /// `(defn name …)`.
    Function(Arities),
    /// `(declare name)`, not defined yet.
    Declared,
}

/// The locals in reach, innermost last. A Clojure program may bind a name
/// again; each binding gets an Osprey name of its own, so none is hidden.
#[derive(Debug, Clone, Default)]
pub(super) struct Locals(Vec<(String, String)>);

impl Locals {
    /// The Osprey name of the local `name`.
    pub(super) fn find(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .rev()
            .find(|(own, _)| own == name)
            .map(|(_, held)| held.as_str())
    }

    pub(super) fn is_taken(&self, held: &str) -> bool {
        self.0.iter().any(|(_, taken)| taken == held)
    }

    pub(super) fn add(&mut self, name: &str, held: &str) {
        self.0.push((name.to_owned(), held.to_owned()));
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn cut(&mut self, len: usize) {
        self.0.truncate(len);
    }

    /// The locals among `names`, each once: what a function lifted out of this
    /// scope has to be given.
    pub(super) fn among(&self, names: &[&str]) -> Self {
        let mut kept = Self::default();
        for name in names {
            if let Some(held) = self.find(name)
                && !kept.is_taken(held)
            {
                kept.add(name, held);
            }
        }
        kept
    }

    pub(super) fn held(&self) -> Vec<String> {
        self.0.iter().map(|(_, held)| held.clone()).collect()
    }
}
