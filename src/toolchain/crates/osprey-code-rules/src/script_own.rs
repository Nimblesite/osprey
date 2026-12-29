//! [CI-CODE-RULES] The names that a file of tests makes, takes in or writes to itself. An assertion by one of them is
//! not the language's.

use crate::flow::Names;
use crate::script::{field, is_function, kind, property, Script, SUITES, TESTS};
use crate::tree::{children, list, text, Dialect};
use serde_json::Value;

/// What brings the language's assertions.
const LIBRARIES: [&str; 12] = [
    "assert",
    "assert/strict",
    "node:assert",
    "node:assert/strict",
    "node:test",
    "chai",
    "expect",
    "vitest",
    "jest",
    "@jest/globals",
    "@playwright/test",
    "bun:test",
];

/// What holds the language's assertions as its property `assert`.
const HOLDERS: [&str; 4] = ["chai", "t", "ctx", "context"];

/// The names of a file that are its own.
#[derive(Debug, Default)]
pub(super) struct Own {
    names: Names,
    /// The language's assertions that the file writes to, or hands to code that may.
    pub(super) changed: Names,
}

impl Own {
    /// What `tree`, a whole file, makes its own.
    pub(super) fn of(tree: &Value) -> Self {
        let mut own = Self::default();
        own.visit(tree, false);
        let made = std::mem::take(&mut own.changed);
        own.changed = made.difference(&own.names).cloned().collect();
        own.names.extend(own.changed.iter().cloned());
        own
    }

    /// Whether the call by `path` asks through `assert`, as the language brings it.
    pub(super) fn asserts(&self, path: &[String]) -> bool {
        let root = path.first().map_or("", String::as_str);
        let held = || {
            let part = path.get(1).is_some_and(|part| is_assertion(part));
            part && HOLDERS.contains(&root)
        };
        !self.names.contains(root) && (root.starts_with("assert") || held())
    }

    /// Whether the call by `path` may ask through the language's `expect`.
    pub(super) fn expects(&self, path: &[String]) -> bool {
        path.first().is_some_and(|root| !self.names.contains(root))
    }

    /// Reads `node`. The `test` that a test is given holds the language's assertions.
    fn visit(&mut self, node: &Value, given_test: bool) {
        self.declares(node, given_test);
        match kind(node) {
            "ImportDeclaration" => return self.takes(node),
            "Identifier" => return self.hands_over(node),
            "AssignmentExpression" => self.changed.extend(root(field(node, "left"))),
            "CallExpression" if extends(node) => {
                self.changed.extend(root(field(node, "callee")));
            }
            name if name.starts_with("TS") => {
                return self.visit(field(node, "expression"), false);
            }
            _ => {}
        }
        self.inside(node, given_test);
    }

    fn inside(&mut self, node: &Value, given_test: bool) {
        let tests = calls_test(node);
        for (key, child) in node.as_object().into_iter().flatten() {
            if !is_use(node, key, child) {
                self.visit(child, tests);
            }
        }
        for item in node.as_array().into_iter().flatten() {
            self.visit(item, given_test);
        }
    }

    /// Notes the names that `node` binds: a variable, a function and its parameters, a class.
    fn declares(&mut self, node: &Value, given_test: bool) {
        if !is_library(field(node, "init")) {
            self.names.extend(bound(field(node, "id")));
        }
        self.names.extend(bound(field(node, "param")));
        if is_function(node) && !given_test {
            let params = list(node, "params").iter();
            self.names.extend(params.flat_map(bound));
        }
    }

    fn takes(&mut self, node: &Value) {
        if !LIBRARIES.contains(&text(field(node, "source"), "value")) {
            let taken = list(node, "specifiers").iter();
            let taken = taken.map(|one| property(field(one, "local")));
            self.names.extend(taken);
        }
    }

    /// Code that gets the assertion itself may write to it.
    fn hands_over(&mut self, node: &Value) {
        let name = text(node, "name");
        if is_assertion(name) {
            self.changed.extend([name.to_owned()]);
        }
    }
}

fn is_assertion(name: &str) -> bool {
    matches!(name, "assert" | "expect")
}

/// Whether `child`, the part `key` of `node`, only uses a name or spells one that is no value.
fn is_use(node: &Value, key: &str, child: &Value) -> bool {
    let named = kind(child) == "Identifier";
    match key {
        "callee" | "object" | "property" | "key" | "label" | "local" | "exported" => named,
        "id" | "typeAnnotation" | "typeArguments" | "typeParameters" => true,
        "init" => named && kind(field(node, "id")) == "ObjectPattern",
        _ => false,
    }
}

/// `expect.extend(…)`, which may put a matcher of the test's own in place of the language's.
fn extends(node: &Value) -> bool {
    property(field(field(node, "callee"), "property")) == "extend"
}

fn calls_test(node: &Value) -> bool {
    let path = Script.call(node).map_or_else(Vec::new, |(path, _)| path);
    let own = path.first().map_or("", String::as_str);
    TESTS.contains(&own) || SUITES.contains(&own)
}

/// The names that a pattern binds.
fn bound(pattern: &Value) -> Names {
    match kind(pattern) {
        "Identifier" => Names::from([text(pattern, "name").to_owned()]),
        "Property" => bound(field(pattern, "value")),
        "AssignmentPattern" => bound(field(pattern, "left")),
        _ => children(pattern).flat_map(bound).collect(),
    }
}

/// The value without what stands around it and changes nothing.
pub(super) fn bare(node: &Value) -> &Value {
    match kind(node) {
        "ParenthesizedExpression"
        | "TSAsExpression"
        | "TSNonNullExpression"
        | "TSSatisfiesExpression"
        | "TSTypeAssertion" => bare(field(node, "expression")),
        _ => node,
    }
}

/// The name that `node` is, or whose part it is.
fn root(node: &Value) -> Option<String> {
    let node = bare(node);
    match kind(node) {
        "MemberExpression" => root(field(node, "object")),
        "Identifier" => Some(text(node, "name").to_owned()),
        _ => None,
    }
}

/// `require("node:assert").strict`, or `await import("chai")`.
fn is_library(value: &Value) -> bool {
    let value = bare(value);
    let from = match kind(value) {
        "MemberExpression" => return is_library(field(value, "object")),
        "AwaitExpression" => return is_library(field(value, "argument")),
        "ImportExpression" => field(value, "source"),
        "CallExpression" if text(field(value, "callee"), "name") == "require" => {
            list(value, "arguments").first().unwrap_or(&Value::Null)
        }
        _ => return false,
    };
    LIBRARIES.contains(&text(from, "value"))
}
