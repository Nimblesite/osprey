//! [CI-CODE-RULES] The steps of a JavaScript or TypeScript function.

use super::flow::{self, Step};
use super::script::{field, is_function, kind, Script};
use super::term::{differ, holds, same, Term};
use super::tree::{children, list, Dialect, Lets};
use super::tree_flow;
use serde_json::Value;

/// The steps of a function's body.
pub(super) fn body(function: &Value) -> Vec<Step> {
    Flow::default().lower(field(function, "body"))
}

#[derive(Default)]
struct Flow {
    lets: Lets,
}

impl Flow {
    fn lower(&mut self, node: &Value) -> Vec<Step> {
        match kind(node) {
            "FunctionDeclaration" | "ClassDeclaration" => Vec::new(),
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
            _ => self.inside(node),
        }
    }

    fn connective(&mut self, node: &Value) -> Vec<Step> {
        let mut steps = self.lower(field(node, "left"));
        steps.push(Step::When(self.lower(field(node, "right"))));
        steps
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
        if !matches!(steps.last(), Some(Step::Assert(_))) {
            self.lets.act();
        }
        steps
    }

    fn branch(&mut self, node: &Value) -> Vec<Step> {
        let mut steps = self.lower(field(node, "test"));
        if Term::Not(Box::new(self.lets.term(&Script, field(node, "test")))).holds() {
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
            return Vec::new();
        }
        let steps = self.lower(value);
        if let (Some(name), true) = (Script.name(field(node, "id")), value.is_object()) {
            self.lets.bind(&Script, name, value);
        }
        steps
    }

    fn call(&mut self, node: &Value) -> Vec<Step> {
        let Some((path, args)) = Script.call(node) else {
            return Vec::new();
        };
        let mut steps = self.lower(field(node, "callee"));
        let given = tree_flow::all(args.iter().copied(), |arg| self.lower(arg));
        if path.last().is_some_and(|name| name == "catch")
            && !flow::can_fail(&given, &flow::Askers::new())
        {
            return vec![Step::Dropped(steps)];
        }
        steps.extend(given);
        steps.push(self.asked(node, &path, &args));
        steps
    }

    fn asked(&self, node: &Value, path: &[String], args: &[&Value]) -> Step {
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

/// What `assert.name(…)` asks.
fn asserted(name: &str, terms: &[Term]) -> Step {
    match (name, terms) {
        ("fail", _) => Step::Throw,
        ("ok" | "assert" | "isTrue", [first, ..]) if truthy(first) => Step::Assert(false),
        ("ok" | "assert" | "isTrue", [first, ..]) => holds(first),
        (name, [a, b, ..]) if name.starts_with("not") => differ(a, b),
        (_, [a, b, ..]) => same(a, b),
        _ => Step::Assert(true),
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

/// What `expect(actual).matcher(wanted)` asks.
fn matched(matcher: &str, negated: bool, actual: &Term, wanted: Option<&Term>) -> Step {
    match wanted {
        Some(wanted) if negated => differ(actual, wanted),
        Some(wanted) if matches!(matcher, "toBe" | "toEqual" | "toStrictEqual") => {
            same(actual, wanted)
        }
        _ => Step::Assert(!actual.is_literal() && !actual.holds()),
    }
}
