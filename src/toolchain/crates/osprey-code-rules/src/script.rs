//! [CI-CODE-RULES] JavaScript and TypeScript, read by oxc as an `ESTree`.

use crate::flow::Step;
use crate::lines::code_lines;
use crate::script_flow::body;
use crate::script_own::Own;
use crate::term::Term;
use crate::tree::{children, list, text, Dialect};
use crate::{limits, tree_flow, Rule, Source};
use serde_json::Value;
use std::rc::Rc;

pub(super) struct Script;

const FUNCTIONS: [&str; 3] = [
    "FunctionDeclaration",
    "FunctionExpression",
    "ArrowFunctionExpression",
];
pub(super) const SUITES: [&str; 5] = ["describe", "suite", "context", "xdescribe", "fdescribe"];
pub(super) const TESTS: [&str; 5] = ["it", "test", "specify", "xit", "fit"];
const MODIFIERS: [&str; 8] = [
    "skip", "only", "todo", "fixme", "skipIf", "runIf", "failing", "fails",
];

/// What keeps a test from running wherever it stands.
const SWITCHES: [&str; 4] = ["skip", "only", "todo", "fixme"];

/// What `source`, the file at `path`, holds.
pub(super) fn read(path: &str, source: &str) -> Result<Source, String> {
    let (tree, code) = parse(path, source)?;
    let mut reader = Reader {
        code,
        testing: is_test_file(path),
        own: Rc::new(Own::of(&tree)),
        out: Source::default(),
    };
    reader.visit(&tree, "");
    if reader.testing {
        for name in &reader.own.changed {
            reader.out.note(Rule::HollowAssertion, name, 1);
        }
    } else {
        let probes = tree_flow::probes(&Script, &tree);
        reader.out.probes("the file", probes);
    }
    Ok(reader.out)
}

/// The tree of `source` and its text without comments.
fn parse(path: &str, source: &str) -> Result<(Value, String), String> {
    let allocator = oxc_allocator::Allocator::default();
    let kind = oxc_span::SourceType::from_path(path).map_err(|e| e.to_string())?;
    let parsed = oxc_parser::Parser::new(&allocator, source, kind).parse();
    if let Some(error) = parsed.diagnostics.errors().next() {
        return Err(error.to_string());
    }
    let json = parsed.program.to_estree_json(false, false);
    let tree = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    let place = |at: u32| usize::try_from(at).unwrap_or(usize::MAX);
    let comments = parsed.program.comments.iter();
    let spans = comments.map(|c| place(c.span.start)..place(c.span.end));
    Ok((tree, without(source, spans)))
}

fn is_test_file(path: &str) -> bool {
    path.split(['/', '.', '-', '_'])
        .any(|part| matches!(part, "test" | "tests" | "spec" | "e2e"))
}

/// The source with its comments blanked, line by line and byte by byte.
fn without(source: &str, comments: impl Iterator<Item = std::ops::Range<usize>>) -> String {
    let mut bytes = source.as_bytes().to_vec();
    for span in comments {
        for byte in bytes.get_mut(span).unwrap_or_default() {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub(super) fn kind(node: &Value) -> &str {
    text(node, "type")
}

pub(super) fn field<'v>(node: &'v Value, key: &str) -> &'v Value {
    node.get(key).unwrap_or(&Value::Null)
}

pub(super) fn is_function(node: &Value) -> bool {
    FUNCTIONS.contains(&kind(node))
}

/// `a.b(c).d` as `["a", "b", "d"]`.
fn path(node: &Value) -> Vec<String> {
    match kind(node) {
        "Identifier" => vec![text(node, "name").to_owned()],
        "ThisExpression" => vec!["this".to_owned()],
        "ChainExpression" | "TSNonNullExpression" | "ParenthesizedExpression" => {
            path(field(node, "expression"))
        }
        "AwaitExpression" => path(field(node, "argument")),
        "CallExpression" => path(field(node, "callee")),
        "MemberExpression" => {
            let mut whole = path(field(node, "object"));
            whole.push(property(field(node, "property")));
            whole
        }
        _ => vec![String::new()],
    }
}

fn path_name(node: &Value) -> String {
    path(node).pop().unwrap_or_default()
}

pub(super) fn property(node: &Value) -> String {
    let name = text(node, "name");
    if name.is_empty() {
        text(node, "value").to_owned()
    } else {
        name.to_owned()
    }
}

impl Dialect for Script {
    fn call<'v>(&self, node: &'v Value) -> Option<(Vec<String>, Vec<&'v Value>)> {
        (kind(node) == "CallExpression").then(|| {
            (
                path(field(node, "callee")),
                list(node, "arguments").iter().collect(),
            )
        })
    }

    fn name<'v>(&self, node: &'v Value) -> Option<&'v str> {
        (kind(node) == "Identifier").then(|| text(node, "name"))
    }

    fn literal(&self, node: &Value) -> Option<Term> {
        match (kind(node), field(node, "value")) {
            ("Literal", Value::Bool(value)) => Some(Term::Bool(*value)),
            ("Literal", Value::String(value)) => Some(Term::Literal(value.clone())),
            ("Literal", other) if node.get("regex").is_none() => {
                Some(Term::Literal(other.to_string()))
            }
            ("TemplateLiteral", _) if list(node, "expressions").is_empty() => Some(Term::Literal(
                field(node, "quasis")
                    .pointer("/0/value/raw")
                    .and_then(Value::as_str)?
                    .to_owned(),
            )),
            _ => None,
        }
    }

    fn binary<'v>(&self, node: &'v Value) -> Option<(&'v str, &'v Value, &'v Value)> {
        matches!(kind(node), "BinaryExpression" | "LogicalExpression").then(|| {
            (
                text(node, "operator"),
                field(node, "left"),
                field(node, "right"),
            )
        })
    }

    fn negated<'v>(&self, node: &'v Value) -> Option<&'v Value> {
        (kind(node) == "UnaryExpression" && text(node, "operator") == "!")
            .then(|| field(node, "argument"))
    }

    fn measured<'v>(&self, node: &'v Value) -> Option<&'v Value> {
        (kind(node) == "MemberExpression" && property(field(node, "property")) == "length")
            .then(|| field(node, "object"))
    }

    fn names(&self, node: &Value) -> Vec<String> {
        self.name(node).map(str::to_owned).into_iter().collect()
    }

    fn is_standard(&self, name: &str) -> bool {
        STANDARD.contains(&name)
    }
}

/// What the language itself brings along.
const STANDARD: [&str; 16] = [
    "String",
    "Number",
    "Boolean",
    "Array",
    "Object",
    "Math",
    "JSON",
    "Map",
    "Set",
    "Date",
    "undefined",
    "NaN",
    "length",
    "toString",
    "stringify",
    "parse",
];

struct Reader {
    code: String,
    testing: bool,
    own: Rc<Own>,
    out: Source,
}

impl Reader {
    /// Visits `node`, which the code around it calls `name`.
    fn visit(&mut self, node: &Value, name: &str) {
        if is_function(node) {
            self.function(node, name);
        } else if let (true, Some((path, args))) = (self.testing, Script.call(node)) {
            self.call(node, &path, &args);
        } else if self.testing {
            self.switches(node);
        }
        let named = declared(node);
        self.value(&named, field(node, "init"));
        if kind(node) == "ImportDeclaration" {
            self.takes(node);
        }
        let title = title(node);
        for child in children(node) {
            self.visit_child(child, title.as_deref(), &named);
        }
    }

    /// Notes a switch that keeps tests from running.
    fn switches(&mut self, node: &Value) {
        let name = if is_switch(node) {
            path(node).join(".")
        } else {
            "a modifier under another name".to_owned()
        };
        let count = u64::from(is_switch(node) || takes_switch(node));
        self.out.note(Rule::SkippedTest, &name, count);
    }

    /// Notes the value that a file of tests gives a name.
    fn value(&mut self, named: &str, value: &Value) {
        if self.testing && !named.is_empty() && value.is_object() && !is_function(value) {
            let text = self.text(value).to_owned();
            self.out.value(named.to_owned(), &text);
            let number = limits::number(&text).map(|number| (named.to_owned(), number));
            self.out.numbers.extend(number);
        }
    }

    /// Notes what the names stand for that `import { adds as own } from "./sums.ts"` takes in.
    fn takes(&mut self, node: &Value) {
        let from = property(field(node, "source"));
        let from = from.rsplit('/').next().unwrap_or_default();
        let from = from.split('.').next().unwrap_or_default();
        for one in list(node, "specifiers") {
            if kind(one) == "ImportNamespaceSpecifier" {
                drop(self.out.scopes.whole.replace(from.to_owned()));
            }
            let [new, old] = ["local", "imported"].map(|key| property(field(one, key)));
            let old = if old.is_empty() { new.clone() } else { old };
            drop(self.out.aliases.insert(new, format!("{from}::{old}")));
        }
    }

    /// The arguments of `it("adds", …)` carry its title.
    fn visit_child(&mut self, child: &Value, title: Option<&str>, named: &str) {
        match (child, title) {
            (Value::Array(items), Some(title)) => {
                for item in items {
                    self.visit(item, title);
                }
            }
            _ => self.visit(child, named),
        }
    }

    fn function(&mut self, node: &Value, name: &str) {
        let own = property(field(node, "id"));
        let name = if own.is_empty() { name } else { &own };
        let suite = |suite: &&str| name.starts_with(&format!("{suite}: "));
        if name.is_empty() || SUITES.iter().any(suite) {
            return;
        }
        self.out.measure(name, self.length(node));
        let steps = body(node, &self.own);
        if self.testing {
            let params = list(node, "params").iter().map(property).collect();
            self.out.helper(name, params, steps);
        } else {
            let own = self.text(field(node, "body")).to_owned();
            let head = self.text(node).strip_suffix(&own).unwrap_or_default();
            let head = head.replacen(name, "", 1);
            self.out.ship(name, (&head, &own), &steps);
        }
    }

    fn length(&self, node: &Value) -> u64 {
        code_lines(self.text(node).lines())
    }

    fn text(&self, node: &Value) -> &str {
        let at = |key: &str| field(node, key).as_u64().map(usize::try_from);
        let place = |key: &str| at(key).and_then(Result::ok).unwrap_or(0);
        self.code
            .get(place("start")..place("end"))
            .unwrap_or_default()
    }

    fn call(&mut self, node: &Value, path: &[String], args: &[&Value]) {
        let Some((root, rest)) = path.split_first() else {
            return;
        };
        let root = root.as_str();
        let title = title(node).unwrap_or_else(|| path.join("."));
        let known = TESTS.contains(&root)
            || SUITES.contains(&root)
            || matches!(root, "this" | "t" | "ctx" | "context");
        let modified = rest.iter().any(|part| MODIFIERS.contains(&part.as_str()));
        let off = matches!(root, "xit" | "fit" | "xdescribe" | "fdescribe");
        if known && (modified || off || args.iter().any(|arg| switched_off(arg))) {
            self.out.note(Rule::SkippedTest, &title, 1);
        }
        let plain = |part: &String| MODIFIERS.contains(&part.as_str()) || part == "each";
        if TESTS.contains(&root) && rest.iter().all(plain) {
            self.test(title, args, rest.is_empty());
        }
    }

    /// `it("adds", body)`, or `it("adds")`, which is a promise and no test.
    fn test(&mut self, title: String, args: &[&Value], bare: bool) {
        let own = args.iter().rev().find(|arg| is_function(arg));
        match (own, args) {
            (Some(own), _) => self.out.test(title, body(own, &self.own)),
            (None, [_, .., handed]) => {
                let handed = path_name(handed);
                self.out.test(title, vec![Step::Call(handed)]);
            }
            (None, [_]) if bare => self.out.note(Rule::SkippedTest, &title, 1),
            _ => {}
        }
    }
}

/// `it.skip`, wherever it stands: also as a value that is called under another name.
fn is_switch(node: &Value) -> bool {
    let whole = path(node);
    let named =
        |all: &[&str], name: Option<&String>| name.is_some_and(|name| all.contains(&name.as_str()));
    kind(node) == "MemberExpression"
        && (named(&TESTS, whole.first()) || named(&SUITES, whole.first()))
        && named(&SWITCHES, whole.last())
}

/// `const { skip } = it;`
fn takes_switch(node: &Value) -> bool {
    let from = path_name(field(node, "init"));
    let keys = list(field(node, "id"), "properties").iter();
    kind(node) == "VariableDeclarator"
        && [&TESTS, &SUITES]
            .iter()
            .any(|all| all.contains(&from.as_str()))
        && keys
            .map(|one| property(field(one, "key")))
            .any(|key| SWITCHES.contains(&key.as_str()))
}

/// The name that `node` gives to what stands in it.
fn declared(node: &Value) -> String {
    match kind(node) {
        "VariableDeclarator" => property(field(node, "id")),
        "Property" | "MethodDefinition" | "PropertyDefinition" => property(field(node, "key")),
        _ => String::new(),
    }
}

/// `it("adds", …)` as `it: adds`, or none for any other node.
fn title(node: &Value) -> Option<String> {
    let (path, args) = Script.call(node)?;
    let root = path.first()?.as_str();
    let first = args.first()?;
    let known = TESTS.contains(&root) || SUITES.contains(&root);
    let said = match Script.literal(first) {
        Some(Term::Literal(said)) => said,
        _ => list(first, "quasis")
            .iter()
            .filter_map(|part| part.pointer("/value/raw")?.as_str())
            .collect::<Vec<_>>()
            .join("…"),
    };
    known.then(|| format!("{root}: {said}"))
}

/// `{ skip: true }`, `{ only: … }` or `{ todo: "later" }`.
fn switched_off(arg: &Value) -> bool {
    kind(arg) == "ObjectExpression"
        && list(arg, "properties").iter().any(|one| {
            let off = MODIFIERS.contains(&property(field(one, "key")).as_str());
            off && Script.literal(field(one, "value")) != Some(Term::Bool(false))
        })
}
