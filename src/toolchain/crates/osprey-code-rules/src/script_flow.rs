//! [CI-CODE-RULES] The steps of a JavaScript or TypeScript function.

use crate::flow::{self, judged, Claim, Step};
use crate::limits::Given;
use crate::script::{field, is_function, kind, property, Script};
use crate::script_shape;
use crate::shape::{Shape, Shapes, Shows};
use crate::term::{differ, holds, same, Term};
use crate::tree::{children, list, names, text, Dialect, Lets};
use crate::tree_flow::{self, all_names, sets};
use serde_json::Value;
use std::collections::HashMap;

/// The steps of a function's body.
pub(super) fn body(function: &Value) -> Vec<Step> {
    let own = field(function, "body");
    let mut flow = Flow::default();
    let mut steps = Vec::new();
    if is_generator(function) {
        steps.push(Step::Later);
    }
    steps.extend(flow.awaiting(kind(own) != "BlockStatement", own));
    if kind(own) != "BlockStatement" {
        steps.push(Step::Answers(names(&Script, own)));
        steps.push(Step::Yields(script_shape::of(&flow.shapes, own)));
    }
    steps
}

#[derive(Default)]
struct Flow {
    lets: Lets,
    shapes: Shapes,
    /// The lengths of the lists that names stand for.
    sizes: HashMap<String, u64>,
    /// Whether the names that are declared here keep their values.
    constant: bool,
    /// Whether the test waits for the call that comes next.
    awaited: bool,
}

impl Flow {
    fn lower(&mut self, node: &Value) -> Vec<Step> {
        match kind(node) {
            "FunctionDeclaration" => vec![Step::Owns(property(field(node, "id")))],
            "ClassDeclaration" => Vec::new(),
            "FunctionExpression" | "ArrowFunctionExpression" => vec![self.function(node)],
            "AwaitExpression" => self.waited(node),
            "IfStatement" | "ConditionalExpression" => self.branch(node),
            "LogicalExpression" => self.connective(node),
            "BreakStatement" | "ContinueStatement" => vec![Step::Next],
            "ForOfStatement" | "ForInStatement" | "WhileStatement" | "ForStatement" => {
                self.repeated(node)
            }
            "VariableDeclaration" => self.declare(node),
            "VariableDeclarator" => self.bind(node),
            "AssignmentExpression" => self.assign(node),
            _ => self.leave(node),
        }
    }

    fn function(&mut self, node: &Value) -> Step {
        self.awaited = false;
        let inner = self.lower(field(node, "body"));
        if is_generator(node) {
            Step::Handed(inner)
        } else {
            Step::Closure(inner)
        }
    }

    /// The steps of what calls a function, leaves this one, or is nothing special.
    fn leave(&mut self, node: &Value) -> Vec<Step> {
        match kind(node) {
            "ReturnStatement" => self.returned(node),
            "ThrowStatement" => self.then(node, vec![Step::Throw]),
            "TryStatement" => self.attempt(node),
            "SwitchStatement" => self.switch(node),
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

    fn repeated(&mut self, node: &Value) -> Vec<Step> {
        let times = match kind(node) {
            "WhileStatement" | "ForStatement" => self.never(node).then_some(0),
            _ => self.cases(field(node, "right")),
        };
        let head = ["init", "right", "test"].map(|key| field(node, key));
        let mut steps = tree_flow::all(head.into_iter(), |own| self.lower(own));
        self.shape(field(node, "left"), field(node, "right"));
        steps.push(sets(&Script, field(node, "left"), field(node, "right")));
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
        let ways: Vec<_> = cases.map(|case| self.inside(case)).collect();
        let asked = judged(names(&Script, field(node, "discriminant")), &ways);
        asked.into_iter().chain([Step::Either(ways)]).collect()
    }

    fn inside(&mut self, node: &Value) -> Vec<Step> {
        tree_flow::all(children(node), |child| self.lower(child))
    }

    /// The steps of what `await` or `return` stands before.
    fn waited(&mut self, node: &Value) -> Vec<Step> {
        self.awaiting(true, field(node, "argument"))
    }

    /// The steps of `node`, whose call the test waits for where it is `awaited`.
    fn awaiting(&mut self, awaited: bool, node: &Value) -> Vec<Step> {
        self.awaited = awaited;
        let steps = self.lower(node);
        self.awaited = false;
        steps
    }

    fn returned(&mut self, node: &Value) -> Vec<Step> {
        let inner = self.waited(node);
        let shape = script_shape::of(&self.shapes, field(node, "argument"));
        let ends = [answers(node), Step::Yields(shape), Step::Exit];
        inner.into_iter().chain(ends).collect()
    }

    /// Gives the names in `to` a part of what `from` is.
    fn shape(&mut self, to: &Value, from: &Value) {
        let shape = script_shape::of(&self.shapes, from);
        self.shapes.bind(names(&Script, to), &shape);
    }

    fn then(&mut self, node: &Value, last: Vec<Step>) -> Vec<Step> {
        let mut steps = self.inside(node);
        steps.extend(last);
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
        let ways = ["consequent", "alternate"].map(|key| self.lower(field(node, key)));
        steps.extend(judged(names(&Script, field(node, "test")), &ways));
        let [then, other] = ways;
        steps.push(match field(node, "alternate") {
            Value::Null => Step::When(then),
            _ => Step::Either(vec![then, other]),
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

    fn declare(&mut self, node: &Value) -> Vec<Step> {
        self.constant = text(node, "kind") == "const";
        self.inside(node)
    }

    fn assign(&mut self, node: &Value) -> Vec<Step> {
        let own = field(node, "left");
        self.lets.forget(&names(&Script, own));
        let shape = script_shape::of(&self.shapes, field(node, "right"));
        self.shapes.change(names(&Script, own), &shape);
        self.then(node, vec![sets(&Script, own, field(node, "right"))])
    }

    /// A named function is no step: calling it is.
    fn bind(&mut self, node: &Value) -> Vec<Step> {
        let value = field(node, "init");
        let made = sets(&Script, field(node, "id"), value);
        if is_function(value) {
            self.shape(field(node, "id"), value);
            return vec![made, Step::Owns(property(field(node, "id")))];
        }
        let constant = self.constant && value.is_object();
        let steps = self.lower(value).into_iter().chain([made]).collect();
        self.shape(field(node, "id"), value);
        if let (Some(name), true) = (Script.name(field(node, "id")), constant) {
            self.lets.bind(&Script, name, value);
            self.sizes
                .extend(written(value).map(|size| (name.to_owned(), size)));
        }
        steps
    }

    fn call(&mut self, node: &Value) -> Vec<Step> {
        let (path, args) = Script.call(node).unwrap_or_default();
        let name = path.last().map_or("", String::as_str);
        let awaited = std::mem::take(&mut self.awaited);
        let mut steps = self.awaiting(awaited && CHAINS.contains(&name), field(node, "callee"));
        let every = awaited && path == ["Promise", "all"];
        let given = tree_flow::all(args.iter().copied(), |arg| self.awaiting(every, arg));
        match name {
            "exit" if path.len() > 1 => return vec![Step::Exit],
            "catch" if is_quiet(&given) => return vec![Step::Dropped(steps)],
            name if TIMERS.contains(&name) => return vec![Step::Dropped(given)],
            name if WALKS.contains(&name) => steps.push(Step::Loop(self.walked(node), given)),
            "then" if awaited => steps.extend(settled(given, args.len())),
            _ => steps.extend(tree_flow::handed(given)),
        }
        steps.extend(self.passes(node, &args));
        steps.extend(self.asked(node, &path, &args));
        steps
    }

    /// How many things the list has that a method goes over.
    fn walked(&self, call: &Value) -> Option<u64> {
        self.cases(field(field(call, "callee"), "object"))
    }

    /// What a method is given ends up in its object, and all of it in what the functions among it take.
    fn passes(&mut self, node: &Value, args: &[&Value]) -> Vec<Step> {
        let callee = field(node, "callee");
        let name = property(field(callee, "property"));
        let object = names(&Script, field(callee, "object"));
        if CHANGES.contains(&name.as_str()) {
            self.lets.forget(&object);
            self.shapes.change(object.clone(), &Shape::default());
        }
        let from = names(&Script, node);
        let taken = args.iter().filter(|arg| is_function(arg));
        let taken = taken.map(|arg| all_names(&Script, list(arg, "params")));
        let to = taken.chain([object]).filter(|to| !to.is_empty());
        to.map(|to| Step::Sets(to, from.clone())).collect()
    }

    fn asked(&mut self, node: &Value, path: &[String], args: &[&Value]) -> Vec<Step> {
        let step = self.asks(node, path, args);
        let values: Vec<&Value> = args.iter().copied().chain(expected_of(node)).collect();
        let about = all_names(&Script, values.iter().copied());
        let mut steps = match &step {
            Step::Call(name) => {
                let [gives, shows] = self.gives(name, args);
                vec![Step::Feeds(name.clone(), about), gives, shows]
            }
            Step::Asks(_) => vec![Step::Aims(about), self.shown(node, path, args)],
            _ => vec![Step::Aims(about)],
        };
        steps.push(step);
        self.lets.ran_all(&Script, values);
        steps
    }

    /// What the function `name` is given, as numbers and as answers.
    fn gives(&self, name: &str, args: &[&Value]) -> [Step; 2] {
        let terms = args.iter().map(|arg| self.lets.term(&Script, arg));
        let given = Given::of(name.to_owned(), terms.collect());
        let places = args.iter().map(|arg| script_shape::of(&self.shapes, arg));
        [
            Step::Gives(given),
            Step::Shows(Shows::through(name, places)),
        ]
    }

    /// What an assertion of the language asks about. The text that it fails with is no part of that.
    fn shown(&self, node: &Value, path: &[String], args: &[&Value]) -> Step {
        let name = path.last().map_or("", String::as_str);
        let places = if expected_of(node).is_none() && ALONE.contains(&name) {
            1
        } else {
            2
        };
        let asked = expected_of(node).into_iter().chain(args.iter().copied());
        let shapes = asked.take(places);
        Step::Shows(Shows::of(
            shapes.map(|one| script_shape::of(&self.shapes, one)),
        ))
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

/// The steps of what an awaited `then` is given. With a second function for the error, only one of the two runs.
fn settled(given: Vec<Step>, functions: usize) -> Vec<Step> {
    if functions > 1 {
        vec![Step::When(given)]
    } else {
        given
    }
}

/// Whether nothing in the function runs until somebody takes its items.
fn is_generator(node: &Value) -> bool {
    field(node, "generator") == &Value::Bool(true)
}

/// Methods of a promise whose answer waits for it.
const CHAINS: [&str; 3] = ["then", "catch", "finally"];

/// Whether nothing in the steps can fail by itself.
fn is_quiet(steps: &[Step]) -> bool {
    !flow::can_fail(steps, &flow::Askers::new())
}

/// What a function's answer is made of.
fn answers(node: &Value) -> Step {
    Step::Answers(names(&Script, node))
}

/// The assertions that ask about their first argument alone.
const ALONE: [&str; 3] = ["ok", "assert", "isTrue"];

/// What changes the object that it is called on.
const CHANGES: [&str; 13] = [
    "push",
    "unshift",
    "splice",
    "pop",
    "shift",
    "sort",
    "reverse",
    "fill",
    "set",
    "add",
    "delete",
    "clear",
    "copyWithin",
];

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
