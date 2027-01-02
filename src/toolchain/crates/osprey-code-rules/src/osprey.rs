//! [CI-CODE-RULES] Osprey in every flavor, read by its own parser as the canonical tree.

use crate::flow::{self, Names, Step};
use crate::lines::code_lines;
use crate::osprey_flow::{answers, made, Flow};
use crate::term::Term;
use crate::tree::{children, list, text, Dialect};
use crate::{limits, tree_flow, Rule, Source};
use osprey_ast::to_json::rendered;
use serde_json::Value;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

/// Osprey, whose operators and built-in functions say nothing about the code of a package.
pub(super) struct Osprey;

/// What `source`, the file at `path`, holds.
pub(super) fn read(path: &str, source: &str) -> Result<Source, String> {
    let tree = parsed(path, source)?;
    let supports = path.contains("/testing");
    let own = if supports { Names::new() } else { made(&tree) };
    let mut reader = Reader {
        lines: code(source),
        own: Rc::new(own),
        out: Source::default(),
        testing: is_test_file(path),
        of_language: path.starts_with(LANGUAGE_TESTS),
        supports,
    };
    reader.statements(list(&tree, "statements"), reader.lines.len());
    if !reader.testing {
        reader.out.probes("the file", written_probes(path, &tree)?);
    }
    Ok(reader.out)
}

/// The probes that the file itself has. The parser gives every Dart program Dart's own library, which reads texts.
fn written_probes(path: &str, tree: &Value) -> Result<u64, String> {
    let empty = if Path::new(path)
        .extension()
        .is_some_and(|kind| kind == "dart")
    {
        parsed(path, "void main() {}\n")?
    } else {
        Value::Null
    };
    let library = list(&empty, "statements");
    let written = list(tree, "statements").iter();
    Ok(written
        .filter(|statement| !library.contains(statement))
        .map(|statement| tree_flow::probes(&Osprey, statement))
        .fold(0, u64::saturating_add))
}

fn parsed(path: &str, source: &str) -> Result<Value, String> {
    let parsed = osprey_syntax::parse_program_for_path(path, source);
    match parsed.errors.first() {
        Some(error) => Err(error.message.clone()),
        None => serde_json::from_str(&rendered(&parsed.program)).map_err(|e| e.to_string()),
    }
}

fn is_test_file(path: &str) -> bool {
    path.split(['/', '.', '-', '_'])
        .any(|part| matches!(part, "test" | "tests"))
}

/// The lines of the source, those of comments alone blanked.
fn code(source: &str) -> Vec<String> {
    let comment = |line: &str| {
        line.trim_start().starts_with(['#', ';']) || line.trim_start().starts_with("//")
    };
    source
        .lines()
        .map(|line| {
            if comment(line) {
                String::new()
            } else {
                line.to_owned()
            }
        })
        .collect()
}

pub(super) fn field<'v>(node: &'v Value, key: &str) -> &'v Value {
    node.get(key).unwrap_or(&Value::Null)
}

pub(super) fn path(node: &Value) -> Vec<String> {
    match text(node, "kind") {
        "Identifier" => vec![text(node, "_0").to_owned()],
        "Path" => list(field(node, "_0"), "segments")
            .iter()
            .filter_map(|part| Some(part.as_str()?.to_owned()))
            .collect(),
        "TypeApply" => path(field(node, "function")),
        "FieldAccess" => {
            let mut whole = path(field(node, "target"));
            whole.push(text(node, "field").to_owned());
            whole
        }
        _ => vec![String::new()],
    }
}

impl Dialect for Osprey {
    fn call<'v>(&self, node: &'v Value) -> Option<(Vec<String>, Vec<&'v Value>)> {
        let mut whole = match text(node, "kind") {
            "Call" => path(field(node, "function")),
            "MethodCall" => path(field(node, "target")),
            _ => return None,
        };
        if let Some(method) = node.get("method").and_then(Value::as_str) {
            whole.push(method.to_owned());
        }
        let named = list(node, "named_arguments")
            .iter()
            .map(|one| field(one, "value"));
        Some((whole, list(node, "arguments").iter().chain(named).collect()))
    }

    fn name<'v>(&self, node: &'v Value) -> Option<&'v str> {
        (text(node, "kind") == "Identifier").then(|| text(node, "_0"))
    }

    fn literal(&self, node: &Value) -> Option<Term> {
        match (text(node, "kind"), field(node, "_0")) {
            ("Bool", Value::Bool(value)) => Some(Term::Bool(*value)),
            ("Str", Value::String(value)) => Some(Term::Literal(value.clone())),
            ("Integer" | "Float", value) => Some(Term::Literal(value.to_string())),
            _ => None,
        }
    }

    fn binary<'v>(&self, node: &'v Value) -> Option<(&'v str, &'v Value, &'v Value)> {
        (text(node, "kind") == "Binary")
            .then(|| (text(node, "op"), field(node, "left"), field(node, "right")))
    }

    fn negated<'v>(&self, node: &'v Value) -> Option<&'v Value> {
        let not = text(node, "kind") == "Unary" && matches!(text(node, "op"), "!" | "not");
        not.then(|| field(node, "operand"))
    }

    fn measured<'v>(&self, node: &'v Value) -> Option<&'v Value> {
        let (path, args) = self.call(node)?;
        let measures = matches!(
            path.last()?.as_str(),
            "length" | "listLength" | "len" | "mapLength"
        );
        measures.then(|| args.first().copied()).flatten()
    }

    fn names(&self, node: &Value) -> Vec<String> {
        match text(node, "kind") {
            "Identifier" | "Path" => path(node),
            "MethodCall" => vec![text(node, "method").to_owned()],
            "FieldAccess" => vec![text(node, "field").to_owned()],
            _ => Vec::new(),
        }
    }

    fn is_standard(&self, name: &str) -> bool {
        matches!(
            name,
            "length" | "listLength" | "len" | "toString" | "str" | "abs"
        )
    }
}

/// The language's own tests, where `expect(1 + 2 * 3, 7)` asks the compiler something.
const LANGUAGE_TESTS: &str = "src/osprey/tests/";

struct Reader {
    lines: Vec<String>,
    own: Rc<Names>,
    out: Source,
    testing: bool,
    of_language: bool,
    /// Whether the file is the testing library's, whose functions tests ask through.
    supports: bool,
}

/// A statement as it stands in a module: with its visibility around it, or bare.
fn bare(node: &Value) -> &Value {
    node.get("declaration").unwrap_or(node)
}

fn line(node: &Value) -> usize {
    let at = bare(node).pointer("/position/line").and_then(Value::as_u64);
    at.and_then(|at| usize::try_from(at).ok()).unwrap_or(0)
}

/// Where the statements of `node` start when others of the file stand between them, which start at `lines`.
fn scattered(node: &Value, lines: &[usize]) -> Vec<usize> {
    let body = list(field(bare(node), "body"), "statements");
    let mut inner: Vec<usize> = body.iter().map(line).filter(|at| *at > 0).collect();
    inner.dedup();
    let last = inner.iter().max().copied().unwrap_or(0);
    let between = |at: &usize| *at > line(node) && *at < last;
    if lines.iter().any(between) {
        inner
    } else {
        Vec::new()
    }
}

impl Reader {
    /// Reads the statements of a file, a module or a block that ends before the line `end`. Each ends where the next
    /// one below it starts, be it a statement of the `main` that a script's flavor makes of what stands around.
    fn statements(&mut self, all: &[Value], end: usize) {
        let lines: Vec<usize> = all.iter().map(line).collect();
        let inner: Vec<Vec<usize>> = all.iter().map(|node| scattered(node, &lines)).collect();
        let starts = [lines.clone(), inner.concat()].concat();
        let span = |from: usize| {
            let next = starts.iter().filter(|at| **at > from).min();
            from.saturating_sub(1)..next.map_or(end, |next| next.saturating_sub(1))
        };
        for ((node, from), inner) in all.iter().zip(&lines).zip(inner) {
            let whole = if inner.is_empty() { vec![*from] } else { inner };
            let own: Vec<_> = whole.into_iter().map(span).collect();
            self.statement(bare(node), &own, end);
        }
    }

    fn statement(&mut self, node: &Value, own: &[Range<usize>], end: usize) {
        match text(node, "kind") {
            "Function" => self.function(node, field(node, "body"), own),
            "Let" if text(field(node, "value"), "kind") == "Lambda" => {
                self.function(node, field(node, "value"), own);
            }
            "Import" => self.takes(node),
            "Namespace" | "Module" => {
                let end = own.last().map_or(end, |own| own.end);
                self.statements(list(node, "body"), end);
            }
            _ => {
                self.constant(node);
                self.expression(node, own);
            }
        }
    }

    fn function(&mut self, node: &Value, body: &Value, own: &[Range<usize>]) {
        let name = text(node, "name");
        self.out.measure(name, self.length(own));
        let mut flow = Flow::of(self.of_language, &self.own);
        let mut steps = flow.lower(body);
        steps.extend([answers(body), flow.yields(body)]);
        if !self.testing {
            let own: Vec<&str> = self.owned(own).collect();
            let own = own.join(" ").replacen(name, "", 1);
            let parts = own.split_once('=').unwrap_or(("", &own));
            self.out.ship(name, parts, &steps);
        }
        if self.testing || self.supports {
            let given = [list(node, "parameters"), list(body, "parameters")].concat();
            let params = given.iter().map(|one| text(one, "name").to_owned());
            self.out.helper(name, params.collect(), steps);
        }
        self.calls(body);
    }

    /// `import copy`, whose names the file takes in.
    fn takes(&mut self, node: &Value) {
        let modules = crate::osprey_flow::texts(field(field(node, "_0"), "target"));
        self.out.scopes.whole.extend(modules);
    }

    /// `let tolerance = 0.001` at the top of a file.
    fn constant(&mut self, node: &Value) {
        if let Some(Term::Literal(value)) = Osprey.literal(field(node, "value")) {
            let number = limits::number(&value);
            let name = text(node, "name").to_owned();
            self.out.numbers.extend(number.map(|number| (name, number)));
        }
    }

    fn owned(&self, own: &[Range<usize>]) -> impl Iterator<Item = &str> {
        let lines = own.iter().filter_map(|own| self.lines.get(own.clone()));
        lines.flatten().map(String::as_str)
    }

    /// The lines of `own` that hold code, without the braces that close what stands around them.
    fn length(&self, own: &[Range<usize>]) -> u64 {
        code_lines(self.owned(own))
    }

    /// A statement at the top of a file: `test("adds", fn() => { … })`.
    fn expression(&mut self, node: &Value, own: &[Range<usize>]) {
        if let Some((name, _)) = test(field(node, "value")) {
            self.out.measure(&name, self.length(own));
        } else if self.testing {
            let steps = Flow::of(self.of_language, &self.own).lower(node);
            self.out
                .note(Rule::HollowAssertion, "the file", flow::hollow(&steps));
        }
        self.calls(node);
    }

    /// Every test that `node` declares, wherever it stands.
    fn calls(&mut self, node: &Value) {
        if let Some((name, body)) = test(node) {
            let steps = Flow::of(self.of_language, &self.own).lower(body);
            self.out
                .note(Rule::HollowAssertion, &name, flow::hollow(&steps));
            self.out.note(Rule::SkippedTest, &name, skipped(body));
            self.out.test(name, vec![Step::Closure(steps)]);
        }
        children(node).for_each(|child| self.calls(child));
    }
}

/// The name and the body of a test, when the node declares one.
fn test(node: &Value) -> Option<(String, &Value)> {
    let (path, args) = Osprey.call(node)?;
    match (path.as_slice(), args.as_slice()) {
        ([name, ..], [title, .., body]) if name == "test" => {
            let title = match Osprey.literal(title) {
                Some(Term::Literal(title)) => title,
                _ => "…".to_owned(),
            };
            Some((format!("test: {title}"), body))
        }
        _ => None,
    }
}

/// How often the body answers `Skip`, or `assume`s its way out.
fn skipped(node: &Value) -> u64 {
    let named = text(node, "name") == "Skip" && text(node, "kind") == "TypeConstructor";
    let answers = path(node)
        .last()
        .is_some_and(|name| matches!(name.as_str(), "Skip" | "assume" | "skip"));
    children(node)
        .map(skipped)
        .fold(u64::from(named || answers), u64::saturating_add)
}
