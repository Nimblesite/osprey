//! [CI-CODE-RULES] A syntax tree as JSON, which JavaScript's and Osprey's parsers both write.

use super::term::Term;
use serde_json::Value;
use std::collections::HashMap;

/// A language whose trees are read as JSON.
pub(super) trait Dialect {
    /// The path of a call (`["assert", "equal"]`) and its arguments.
    fn call<'v>(&self, node: &'v Value) -> Option<(Vec<String>, Vec<&'v Value>)>;
    /// The name that a node is, when it is one.
    fn name<'v>(&self, node: &'v Value) -> Option<&'v str>;
    /// The literal that a node is, when it is one.
    fn literal(&self, node: &Value) -> Option<Term>;
    /// The operator and the sides of a comparison or a connective.
    fn binary<'v>(&self, node: &'v Value) -> Option<(&'v str, &'v Value, &'v Value)>;
    /// What a negation negates.
    fn negated<'v>(&self, node: &'v Value) -> Option<&'v Value>;
}

/// The field `key` of a node as text.
pub(super) fn text<'v>(node: &'v Value, key: &str) -> &'v str {
    node.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The list in the field `key`.
pub(super) fn list<'v>(node: &'v Value, key: &str) -> &'v [Value] {
    node.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Every node directly inside `node`.
pub(super) fn children(node: &Value) -> Box<dyn Iterator<Item = &Value> + '_> {
    match node {
        Value::Object(fields) => Box::new(fields.values()),
        Value::Array(items) => Box::new(items.iter()),
        _ => Box::new(std::iter::empty()),
    }
}

/// The immutable names of a test and what they stand for, as in `rust_term`.
#[derive(Debug, Default)]
pub(super) struct Lets {
    known: HashMap<String, (Term, bool)>,
}

impl Lets {
    /// Something happened that may change what a call answers.
    pub(super) fn act(&mut self) {
        self.known.retain(|_, (_, called)| !*called);
    }

    /// `const name = value`
    pub(super) fn bind(&mut self, dialect: &impl Dialect, name: &str, value: &Value) {
        let term = self.term(dialect, value);
        let called = calls(dialect, value);
        if called && !self.known.values().any(|(other, _)| *other == term) {
            self.act();
        }
        drop(self.known.insert(name.to_owned(), (term, called)));
    }

    /// The node as a term.
    pub(super) fn term(&self, dialect: &impl Dialect, node: &Value) -> Term {
        let term = |node| self.term(dialect, node);
        let negated = || Some(Term::Not(Box::new(term(dialect.negated(node)?))));
        let known = || Some(self.known.get(dialect.name(node)?)?.0.clone());
        let binary = || {
            let (op, left, right) = dialect.binary(node)?;
            Term::between(op, term(left), term(right))
        };
        dialect
            .literal(node)
            .or_else(negated)
            .or_else(known)
            .or_else(binary)
            .unwrap_or_else(|| Term::Text(self.written(dialect, node)))
    }

    /// The node as text, without its place, and with every known name replaced by what it stands for.
    fn written(&self, dialect: &impl Dialect, node: &Value) -> String {
        let name = dialect.name(node);
        if let Some((term, _)) = name.and_then(|name| self.known.get(name)) {
            return format!("{term:?}");
        }
        let parts: Vec<String> = match node {
            Value::Object(fields) => fields
                .iter()
                .filter(|(key, _)| !is_place(key))
                .map(|(key, value)| format!("{key}({})", self.written(dialect, value)))
                .collect(),
            Value::Array(items) => items
                .iter()
                .map(|item| self.written(dialect, item))
                .collect(),
            other => vec![other.to_string()],
        };
        parts.join(",")
    }
}

/// Fields that say where a node stands, which two equal expressions differ in.
fn is_place(key: &str) -> bool {
    matches!(key, "start" | "end" | "position" | "range" | "loc" | "raw")
}

fn calls(dialect: &impl Dialect, node: &Value) -> bool {
    dialect.call(node).is_some() || children(node).any(|child| calls(dialect, child))
}
