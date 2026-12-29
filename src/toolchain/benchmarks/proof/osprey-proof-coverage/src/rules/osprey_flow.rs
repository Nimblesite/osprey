//! [CI-CODE-RULES] The steps of an Osprey function, in every flavor.

use super::flow::Step;
use super::osprey::{field, path, Osprey};
use super::term::{holds, same, Term};
use super::tree::{children, list, text, Dialect, Lets};
use super::tree_flow;
use serde_json::Value;

#[derive(Default)]
pub(super) struct Flow {
    lets: Lets,
}

impl Flow {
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
        if !matches!(steps.last(), Some(Step::Assert(_) | Step::Throw)) {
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
        let target = std::iter::once(field(node, "target"));
        let mut steps = tree_flow::all(args.iter().copied().chain(target), |arg| self.lower(arg));
        let terms = args.iter().map(|arg| self.lets.term(&Osprey, arg));
        steps.push(asked(&path, &terms.collect::<Vec<_>>()));
        steps
    }
}

/// What a call asks: Osprey's own assertions, and the ones of the testing package's module `Check`.
fn asked(path: &[String], terms: &[Term]) -> Step {
    let name = path.last().map_or("", String::as_str);
    let checks = path
        .iter()
        .rev()
        .nth(1)
        .is_some_and(|module| module == "Check");
    match (name, terms) {
        ("Fail", _) => Step::Throw,
        ("truth", [_, held, ..]) if checks => holds(held),
        ("expectTrue" | "checkTrue", [.., held]) => holds(held),
        ("expectFalse" | "checkFalse", [.., held]) => holds(&Term::Not(Box::new(held.clone()))),
        ("equal" | "close" | "close_all" | "ints_equal" | "near", [_, a, b, ..]) if checks => {
            same(a, b)
        }
        ("expect" | "check", [.., a, b]) => same(a, b),
        ("expectAll" | "checkAll" | "expectError", _) => Step::Assert(true),
        _ => Step::Call(name.to_owned()),
    }
}
