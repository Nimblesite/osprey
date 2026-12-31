//! [CI-CODE-RULES] The steps of an Osprey function, in every flavor.

use crate::flow::{judged, Claim, Names, Step};
use crate::limits::Given;
use crate::osprey::{field, path, Osprey};
use crate::osprey_shape;
use crate::shape::{Shapes, Shows};
use crate::term::{holds, same, Term};
use crate::tree::{children, list, names, text, Dialect, Lets};
use crate::tree_flow::{self, all_names};
use serde_json::Value;
use std::collections::BTreeMap;
use std::rc::Rc;

pub(super) struct Flow {
    lets: Lets,
    shapes: Shapes,
    /// The lengths of the lists that names stand for.
    sizes: BTreeMap<String, u64>,
    /// The names that the file makes itself.
    own: Rc<Names>,
}

impl Flow {
    /// `of_language`: whether the code stands among the language's own tests. `own`: the names that its file makes.
    pub(super) fn of(of_language: bool, own: &Rc<Names>) -> Self {
        Self {
            lets: Lets::of(of_language),
            shapes: Shapes::default(),
            sizes: BTreeMap::new(),
            own: Rc::clone(own),
        }
    }

    /// What a function ends with, once its steps are known.
    pub(super) fn yields(&self, body: &Value) -> Step {
        Step::Yields(osprey_shape::of(&self.shapes, last(body)))
    }

    pub(super) fn lower(&mut self, node: &Value) -> Vec<Step> {
        match text(node, "kind") {
            "Function" => vec![Step::Owns(text(node, "name").to_owned())],
            "Lambda" => vec![Step::Closure(self.lower(field(node, "body")))],
            "Match" => self.choose(node),
            "Let" => self.bind(node),
            "Assignment" => self.assign(node),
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
        let from = names(&Osprey, field(node, "value"));
        let arms = list(node, "arms").iter();
        let taken = arms.clone().map(|arm| texts(field(arm, "pattern")));
        steps.extend(taken.map(|to| Step::Sets(to, from.clone())));
        let shape = osprey_shape::of(&self.shapes, field(node, "value"));
        for arm in arms.clone() {
            self.shapes.bind(texts(field(arm, "pattern")), &shape);
        }
        let ways: Vec<_> = arms.map(|arm| self.lower(field(arm, "body"))).collect();
        steps.extend(judged(from, &ways));
        steps.push(Step::Either(ways));
        steps
    }

    fn assign(&mut self, node: &Value) -> Vec<Step> {
        let mut steps = self.lower(field(node, "value"));
        steps.push(named(node));
        let shape = osprey_shape::of(&self.shapes, field(node, "value"));
        self.shapes.change(Names::from([called(node)]), &shape);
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
        let mut steps = tree_flow::handed(self.lower(value));
        steps.push(named(node));
        let name = text(node, "name");
        let shape = osprey_shape::of(&self.shapes, value);
        self.shapes.bind(Names::from([called(node)]), &shape);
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
        let mut steps = self.given(node, &path, &args);
        let terms = self.terms(&args);
        let about = all_names(&Osprey, args.iter().copied());
        let step = self.asks(&path, &terms);
        steps.extend(self.shown(&step, &args));
        if let Step::Call(name) = &step {
            steps.push(Step::Feeds(name.clone(), about));
            steps.push(Step::Gives(Given::of(name.clone(), terms)));
        } else {
            steps.push(Step::Aims(about));
        }
        steps.push(step);
        self.lets.ran_all(&Osprey, args);
        steps
    }

    /// What the call by `path` is: one of a function of the file's own, or of the language's.
    fn asks(&self, path: &[String], terms: &[Term]) -> Step {
        let is_own = path.first().is_some_and(|name| self.own.contains(name));
        match path.last() {
            Some(name) if is_own => Step::Call(name.clone()),
            _ => asked(path, terms),
        }
    }

    fn terms(&self, args: &[&Value]) -> Vec<Term> {
        let terms = args.iter().map(|arg| self.lets.term(&Osprey, arg));
        terms.collect()
    }

    /// What the call that `step` stands for asks about.
    fn shown(&self, step: &Step, args: &[&Value]) -> Option<Step> {
        let places = args.iter().map(|arg| osprey_shape::of(&self.shapes, arg));
        match step {
            Step::Call(name) => Some(Step::Shows(Shows::through(name, places))),
            Step::Asks(_) => Some(Step::Shows(Shows::of(places))),
            _ => None,
        }
    }

    /// The steps of what a call is given. A function in it runs for each thing in a list, or is only handed on.
    fn given(&mut self, node: &Value, path: &[String], args: &[&Value]) -> Vec<Step> {
        let target = field(node, "target");
        let all = || args.iter().copied().chain([target]);
        let steps = tree_flow::all(all(), |arg| self.lower(arg));
        let lambdas = args.iter().filter(|arg| text(arg, "kind") == "Lambda");
        let from = names(&Osprey, node);
        let taken = lambdas.map(|own| list(own, "parameters").iter().map(called).collect());
        let taken = taken.map(|to| Step::Sets(to, from.clone()));
        let walks = path.last().is_some_and(|own| WALKS.contains(&&**own));
        let steps = if walks {
            let mut cases = all().filter(|arg| text(arg, "kind") != "Lambda");
            vec![Step::Loop(cases.find_map(|arg| self.cases(arg)), steps)]
        } else {
            tree_flow::handed(steps)
        };
        taken.chain(steps).collect()
    }

    /// How many things a list has that is written out, or none when nobody can say.
    fn cases(&self, node: &Value) -> Option<u64> {
        let known = Osprey.name(node).and_then(|name| self.sizes.get(name));
        known.copied().or_else(|| written(node))
    }
}

fn called(node: &Value) -> String {
    text(node, "name").to_owned()
}

/// What the name that `node` declares or changes is made of.
fn named(node: &Value) -> Step {
    let from = names(&Osprey, field(node, "value"));
    Step::Sets(Names::from([called(node)]), from)
}

/// The names of the functions, values, parameters, types and modules that `node` makes.
pub(super) fn made(node: &Value) -> Names {
    let makes = matches!(text(node, "kind"), "Function" | "Let" | "Type");
    let params = list(node, "parameters").iter().map(called);
    let inner = children(node).flat_map(made);
    let own = makes.then(|| called(node));
    let path = texts(field(node, "path"));
    own.into_iter()
        .chain(path)
        .chain(params)
        .chain(inner)
        .collect()
}

/// Every text in a pattern: the names that it gives to what it takes are among them.
pub(super) fn texts(pattern: &Value) -> Names {
    let own = pattern.as_str().map(str::to_owned);
    let inner = children(pattern).flat_map(texts);
    own.into_iter().chain(inner).collect()
}

/// The names in what a function ends with.
pub(super) fn answers(body: &Value) -> Step {
    Step::Answers(names(&Osprey, last(body)))
}

fn last(body: &Value) -> &Value {
    let last = field(body, "value");
    if last.is_object() {
        last
    } else {
        body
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

/// What the module `Check` compares two answers with.
const PAIRS: [&str; 5] = ["equal", "close", "close_all", "ints_equal", "near"];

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
        (name, [_, a, b, off @ ..]) if checks && PAIRS.contains(&name) => near(a, b, off),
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
