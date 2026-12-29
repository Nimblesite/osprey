//! [CI-CODE-RULES] The steps of an Osprey function, in every flavor.

use crate::flow::{Claim, Step};
use crate::limits::Given;
use crate::osprey::{field, path, Osprey};
use crate::term::{holds, same, Term};
use crate::tree::{children, list, text, Dialect, Lets};
use crate::tree_flow;
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) struct Flow {
    lets: Lets,
    /// The lengths of the lists that names stand for.
    sizes: BTreeMap<String, u64>,
}

impl Flow {
    /// `of_language`: whether the code stands among the language's own tests.
    pub(super) fn of(of_language: bool) -> Self {
        Self {
            lets: Lets::of(of_language),
            sizes: BTreeMap::new(),
        }
    }

    pub(super) fn lower(&mut self, node: &Value) -> Vec<Step> {
        match text(node, "kind") {
            "Function" => vec![Step::Owns(text(node, "name").to_owned())],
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
        let mut steps = self.lower(value);
        let name = text(node, "name");
        if text(value, "kind") == "Lambda" {
            steps.push(Step::Owns(name.to_owned()));
        }
        if field(node, "mutable") != &Value::Bool(true) {
            self.lets.bind(&Osprey, name, value);
            self.sizes
                .extend(written(value).map(|size| (name.to_owned(), size)));
        }
        steps
    }

    fn call(&mut self, node: &Value) -> Vec<Step> {
        let Some((path, args)) = Osprey.call(node) else {
            return Vec::new();
        };
        let target = std::iter::once(field(node, "target"));
        let mut steps = tree_flow::all(args.iter().copied().chain(target), |arg| self.lower(arg));
        if path
            .last()
            .is_some_and(|name| WALKS.contains(&name.as_str()))
        {
            let cases = args.iter().copied().chain([field(node, "target")]);
            let mut cases = cases.filter(|arg| text(arg, "kind") != "Lambda");
            steps = vec![Step::Loop(cases.find_map(|arg| self.cases(arg)), steps)];
        }
        let terms: Vec<Term> = args
            .iter()
            .map(|arg| self.lets.term(&Osprey, arg))
            .collect();
        let step = asked(&path, &terms);
        if let Step::Call(name) = &step {
            steps.push(Step::Gives(Given::of(name.clone(), terms)));
        }
        steps.push(step);
        self.lets.ran_all(&Osprey, args);
        steps
    }

    /// How many things a list has that is written out, or none when nobody can say.
    fn cases(&self, node: &Value) -> Option<u64> {
        let known = Osprey.name(node).and_then(|name| self.sizes.get(name));
        known.copied().or_else(|| written(node))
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

/// The length of a list that is written out.
fn written(node: &Value) -> Option<u64> {
    let items = ["elements", "_0", "items"]
        .iter()
        .map(|key| list(node, key).len());
    (text(node, "kind") == "List")
        .then(|| u64::try_from(items.max().unwrap_or(0)).unwrap_or(u64::MAX))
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
        ("equal" | "close" | "close_all" | "ints_equal" | "near", [_, a, b, off @ ..])
            if checks =>
        {
            near(a, b, off)
        }
        ("expect" | "check", [.., a, b]) => same(a, b),
        ("expectAll" | "checkAll" | "expectError", _) => {
            Step::Asks(Claim::of(&terms.iter().collect::<Vec<_>>(), false))
        }
        _ => Step::Call(name.to_owned()),
    }
}

/// Whether `a` is `b`, but for what it may be `off`.
fn near(a: &Term, b: &Term, off: &[Term]) -> Step {
    match same(a, b) {
        Step::Asks(claim) => Step::Asks(
            off.iter()
                .fold(claim, |claim, off| claim.within(a, true, off)),
        ),
        other => other,
    }
}
