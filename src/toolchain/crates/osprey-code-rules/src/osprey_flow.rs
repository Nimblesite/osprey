//! [CI-CODE-RULES] The steps of an Osprey function, in every flavor.

use crate::flow::{Claim, Step};
use crate::osprey::{field, path, Osprey};
use crate::term::{holds, same, Term};
use crate::tree::{children, list, text, Dialect, Lets};
use crate::tree_flow;
use serde_json::Value;

pub(super) struct Flow {
    lets: Lets,
}

impl Flow {
    /// `of_language`: whether the code stands among the language's own tests.
    pub(super) fn of(of_language: bool) -> Self {
        Self {
            lets: Lets::of(of_language),
        }
    }

    pub(super) fn lower(&mut self, node: &Value) -> Vec<Step> {
        match text(node, "kind") {
            "Function" => Vec::new(),
            "Lambda" => vec![Step::Closure(self.lower(field(node, "body")))],
            "Match" => self.choose(node),
            "Let" => self.bind(node),
            "Expr" => self.expression(node),
            "TypeConstructor" if text(node, "name") == "Fail" => vec![Step::Throw],
            "Call" | "MethodCall" => self.call(node),
            "Identifier" | "Path" | "FieldAccess" => {
                path(node).pop().map(Step::Call).into_iter().collect()
            }
            _ => tree_flow::all(children(node), |child| self.lower(child)),
        }
    }

    fn choose(&mut self, node: &Value) -> Vec<Step> {
        let mut steps = self.lower(field(node, "value"));
        if self.lets.term(&Osprey, field(node, "value")).is_literal() {
            return steps;
        }
        steps.push(Step::Either(
            list(node, "arms")
                .iter()
                .map(|arm| self.lower(field(arm, "body")))
                .collect(),
        ));
        steps
    }

    /// A statement that asks nothing may change what the next call answers.
    fn expression(&mut self, node: &Value) -> Vec<Step> {
        let steps = self.lower(field(node, "value"));
        if !matches!(
            steps.last(),
            Some(Step::Asks(_) | Step::Hollow | Step::Throw)
        ) {
            self.lets.act();
        }
        steps
    }

    fn bind(&mut self, node: &Value) -> Vec<Step> {
        let value = field(node, "value");
        let steps = self.lower(value);
        if field(node, "mutable") != &Value::Bool(true) {
            self.lets.bind(&Osprey, text(node, "name"), value);
        }
        steps
    }

    fn call(&mut self, node: &Value) -> Vec<Step> {
        let Some((path, args)) = Osprey.call(node) else {
            return Vec::new();
        };
        if walks_nothing(&path, &args) {
            return Vec::new();
        }
        let target = std::iter::once(field(node, "target"));
        let mut steps = tree_flow::all(args.iter().copied().chain(target), |arg| self.lower(arg));
        let terms = args.iter().map(|arg| self.lets.term(&Osprey, arg));
        steps.push(asked(&path, &terms.collect::<Vec<_>>()));
        self.lets.ran_all(&Osprey, args);
        steps
    }
}

/// What calls a function once for each thing in a list.
const WALKS: [&str; 6] = [
    "forEach",
    "forEachList",
    "map",
    "mapList",
    "filterList",
    "foldList",
];

fn walks_nothing(path: &[String], args: &[&Value]) -> bool {
    let walks = path
        .last()
        .is_some_and(|name| WALKS.contains(&name.as_str()));
    walks && args.iter().any(|arg| is_empty_list(arg))
}

fn is_empty_list(node: &Value) -> bool {
    text(node, "kind") == "List"
        && ["elements", "_0", "items"]
            .iter()
            .all(|key| list(node, key).is_empty())
}

/// What a call asks: Osprey's own assertions, and the ones of the testing package's module `Check`.
fn asked(path: &[String], terms: &[Term]) -> Step {
    let mut names = path.iter().rev().map(String::as_str);
    let name = names.next().unwrap_or_default();
    let checks = names.next() == Some("Check");
    match (name, terms) {
        ("Fail", _) => Step::Throw,
        ("truth", [_, held, ..]) if checks => holds(held),
        ("expectTrue" | "checkTrue", [.., held]) => holds(held),
        ("expectFalse" | "checkFalse", [.., held]) => holds(&Term::Not(Box::new(held.clone()))),
        ("equal" | "close" | "close_all" | "ints_equal" | "near", [_, a, b, ..]) if checks => {
            same(a, b)
        }
        ("expect" | "check", [.., a, b]) => same(a, b),
        ("expectAll" | "checkAll" | "expectError", _) => {
            Step::Asks(Claim::of(&terms.iter().collect::<Vec<_>>(), false))
        }
        _ => Step::Call(name.to_owned()),
    }
}
