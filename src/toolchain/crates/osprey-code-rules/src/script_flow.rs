//! [CI-CODE-RULES] The steps of a JavaScript or TypeScript function.

use crate::flow::{self, Claim, Step};
use crate::limits::Given;
use crate::script::{field, is_function, kind, property, Script};
use crate::term::{differ, holds, same, Term};
use crate::tree::{children, list, Dialect, Lets};
use crate::tree_flow;
use serde_json::Value;
use std::collections::HashMap;

/// The steps of a function's body.
pub(super) fn body(function: &Value) -> Vec<Step> {
    Flow::default().lower(field(function, "body"))
}

#[derive(Default)]
struct Flow {
    lets: Lets,
    /// The lengths of the lists that names stand for.
    sizes: HashMap<String, u64>,
}

impl Flow {
    fn lower(&mut self, node: &Value) -> Vec<Step> {
        match kind(node) {
            "FunctionDeclaration" => vec![Step::Owns(property(field(node, "id")))],
            "ClassDeclaration" => Vec::new(),
            "FunctionExpression" | "ArrowFunctionExpression" => {
                vec![Step::Closure(self.lower(field(node, "body")))]
            }
            "IfStatement" | "ConditionalExpression" => self.branch(node),
            "LogicalExpression" => self.connective(node),
            "ReturnStatement" => self.then(node, Step::Exit),
            "ThrowStatement" => self.then(node, Step::Throw),
            "TryStatement" => self.attempt(node),
            "SwitchStatement" => self.switch(node),
            "VariableDeclarator" => self.bind(node),
            "ExpressionStatement" => self.statement(node),
            "CallExpression" => self.call(node),
            "BreakStatement" | "ContinueStatement" => vec![Step::Next],
            "ForOfStatement" | "ForInStatement" | "WhileStatement" | "ForStatement" => {
                self.repeated(node)
            }
            _ => self.inside(node),
        }
    }

    fn connective(&mut self, node: &Value) -> Vec<Step> {
        let mut steps = self.lower(field(node, "left"));
        steps.push(Step::When(self.lower(field(node, "right"))));
        steps
    }

    fn repeated(&mut self, node: &Value) -> Vec<Step> {
        let times = match kind(node) {
            "WhileStatement" | "ForStatement" => self.never(node).then_some(0),
            _ => self.cases(field(node, "right")),
        };
        let mut steps = tree_flow::all(
            ["init", "right", "test"]
                .map(|key| field(node, key))
                .into_iter(),
            |own| self.lower(own),
        );
        steps.push(Step::Loop(times, self.lower(field(node, "body"))));
        steps
    }

    /// How many things a list written out has, or none when nobody can say.
    fn cases(&self, list_of: &Value) -> Option<u64> {
        let known = Script
            .name(list_of)
            .and_then(|name| self.sizes.get(name))
            .copied();
        known.or_else(|| written(list_of))
    }

    fn never(&self, node: &Value) -> bool {
        self.lets
            .term(&Script, field(node, "test"))
            .negated()
            .holds()
    }

    fn switch(&mut self, node: &Value) -> Vec<Step> {
        let cases = list(node, "cases").iter();
        vec![Step::Either(cases.map(|case| self.inside(case)).collect())]
    }

    fn inside(&mut self, node: &Value) -> Vec<Step> {
        tree_flow::all(children(node), |child| self.lower(child))
    }

    fn then(&mut self, node: &Value, last: Step) -> Vec<Step> {
        let mut steps = self.inside(node);
        steps.push(last);
        steps
    }

    fn statement(&mut self, node: &Value) -> Vec<Step> {
        let steps = self.inside(node);
        if !matches!(steps.last(), Some(Step::Asks(_) | Step::Hollow)) {
            self.lets.act();
        }
        if is_unawaited(field(node, "expression")) {
            vec![Step::Dropped(steps)]
        } else {
            steps
        }
    }

    fn branch(&mut self, node: &Value) -> Vec<Step> {
        let mut steps = self.lower(field(node, "test"));
        if self.never(node) {
            return steps;
        }
        let then = self.lower(field(node, "consequent"));
        steps.push(match field(node, "alternate") {
            Value::Null => Step::When(then),
            other => Step::Either(vec![then, self.lower(other)]),
        });
        steps
    }

    /// A `catch` that neither throws nor asserts drops what the block found.
    fn attempt(&mut self, node: &Value) -> Vec<Step> {
        let tried = self.lower(field(node, "block"));
        let handler = self.lower(field(node, "handler"));
        let caught =
            field(node, "handler").is_object() && !flow::can_fail(&handler, &flow::Askers::new());
        let mut steps = if caught {
            vec![Step::Dropped(tried)]
        } else {
            vec![Step::Closure(tried)]
        };
        steps.push(Step::When(handler));
        steps.extend(self.lower(field(node, "finalizer")));
        steps
    }

    /// A named function is no step: calling it is.
    fn bind(&mut self, node: &Value) -> Vec<Step> {
        let value = field(node, "init");
        if is_function(value) {
            return vec![Step::Owns(property(field(node, "id")))];
        }
        let steps = self.lower(value);
        if let (Some(name), true) = (Script.name(field(node, "id")), value.is_object()) {
            self.lets.bind(&Script, name, value);
            self.sizes
                .extend(written(value).map(|size| (name.to_owned(), size)));
        }
        steps
    }

    fn call(&mut self, node: &Value) -> Vec<Step> {
        let (path, args) = Script.call(node).unwrap_or_default();
        let list = field(field(node, "callee"), "object");
        let mut steps = self.lower(field(node, "callee"));
        let given = tree_flow::all(args.iter().copied(), |arg| self.lower(arg));
        let quiet = || !flow::can_fail(&given, &flow::Askers::new());
        match path.last().map_or("", String::as_str) {
            "exit" if path.len() > 1 => return vec![Step::Exit],
            "catch" if quiet() => return vec![Step::Dropped(steps)],
            name if TIMERS.contains(&name) => return vec![Step::Dropped(given)],
            name if WALKS.contains(&name) => {
                steps.push(Step::Loop(self.cases(list), given));
            }
            _ => steps.extend(given),
        }
        steps.extend(self.asked(node, &path, &args));
        steps
    }

    fn asked(&mut self, node: &Value, path: &[String], args: &[&Value]) -> Vec<Step> {
        let step = self.asks(node, path, args);
        let given = |name: &String| {
            let args = args.iter().map(|arg| self.lets.term(&Script, arg));
            Step::Gives(Given::of(name.clone(), args.collect()))
        };
        let called = [&step].into_iter().filter_map(|step| match step {
            Step::Call(name) => Some(given(name)),
            _ => None,
        });
        let steps = called
            .collect::<Vec<_>>()
            .into_iter()
            .chain([step.clone()])
            .collect();
        let values = args.iter().copied().chain(expected_of(node));
        self.lets.ran_all(&Script, values);
        steps
    }

    fn asks(&self, node: &Value, path: &[String], args: &[&Value]) -> Step {
        let name = path.last().map_or("", String::as_str);
        let term = |value: &Value| self.lets.term(&Script, value);
        let terms: Vec<Term> = args.iter().map(|arg| term(arg)).collect();
        if let Some(actual) = expected_of(node) {
            let negated = path.iter().any(|part| part == "not");
            return matched(name, negated, &term(actual), terms.first());
        }
        if path.iter().any(|part| part.starts_with("assert")) {
            asserted(name, &terms)
        } else {
            Step::Call(name.to_owned())
        }
    }
}

/// What runs after the test is over.
const TIMERS: [&str; 5] = [
    "setTimeout",
    "setInterval",
    "setImmediate",
    "queueMicrotask",
    "nextTick",
];

/// What calls a function once for each thing in a list.
const WALKS: [&str; 5] = ["forEach", "map", "every", "some", "filter"];

/// `expect(f()).resolves.toBe(2);` by itself, whose answer nobody waits for.
fn is_unawaited(node: &Value) -> bool {
    let path = Script.call(node).map_or_else(Vec::new, |(path, _)| path);
    kind(node) == "CallExpression"
        && path
            .iter()
            .any(|part| matches!(part.as_str(), "resolves" | "rejects"))
}

/// The length of a list that is written out.
fn written(node: &Value) -> Option<u64> {
    (kind(node) == "ArrayExpression")
        .then(|| u64::try_from(list(node, "elements").len()).unwrap_or(u64::MAX))
}

/// What `assert.name(…)` asks.
fn asserted(name: &str, terms: &[Term]) -> Step {
    match (name, terms) {
        ("fail", _) => Step::Throw,
        ("ok" | "assert" | "isTrue", [first, ..]) if truthy(first) => Step::Hollow,
        ("ok" | "assert" | "isTrue", [first, ..]) => holds(first),
        ("closeTo" | "approximately", [a, b, off, ..]) => {
            Step::Asks(Claim::of(&[a, b, off], true).within(a, true, off))
        }
        (name, [a, b, ..]) if name.starts_with("not") => differ(a, b),
        (_, [a, b, ..]) => same(a, b),
        _ => Step::Asks(Claim::of(&terms.iter().collect::<Vec<_>>(), false)),
    }
}

fn truthy(term: &Term) -> bool {
    matches!(term, Term::Literal(text) if !matches!(text.as_str(), "" | "0" | "null"))
}

/// The value inside `expect(value).not.toBe(…)`; none for `expect(value)` alone, which asks nothing.
fn expected_of(node: &Value) -> Option<&Value> {
    let mut object = field(field(node, "callee"), "object");
    while kind(object) == "MemberExpression" {
        object = field(object, "object");
    }
    let (path, args) = Script.call(object)?;
    let expects = path.first().is_some_and(|name| name.starts_with("expect"));
    if expects {
        args.first().copied()
    } else {
        expected_of(object)
    }
}

/// The operator that a matcher stands for.
fn compared(matcher: &str) -> Option<&'static str> {
    match matcher {
        "toBeLessThan" => Some("<"),
        "toBeLessThanOrEqual" => Some("<="),
        "toBeGreaterThan" => Some(">"),
        "toBeGreaterThanOrEqual" => Some(">="),
        _ => None,
    }
}

/// What `expect(actual).matcher(wanted)` asks.
fn matched(matcher: &str, negated: bool, actual: &Term, wanted: Option<&Term>) -> Step {
    match wanted {
        Some(wanted) if negated => differ(actual, wanted),
        Some(wanted) if matches!(matcher, "toBe" | "toEqual" | "toStrictEqual") => {
            same(actual, wanted)
        }
        _ if actual.is_closed() || actual.holds() => Step::Hollow,
        Some(wanted) if compared(matcher).is_some() => {
            let sides = (actual.clone(), wanted.clone());
            let term = compared(matcher).and_then(|op| Term::between(op, sides.0, sides.1));
            holds(&term.unwrap_or(Term::Bool(false)))
        }
        _ => {
            let matcher = Term::Literal(matcher.to_owned());
            let all: Vec<&Term> = [actual, &matcher].into_iter().chain(wanted).collect();
            Step::Asks(Claim::of(&all, false))
        }
    }
}
