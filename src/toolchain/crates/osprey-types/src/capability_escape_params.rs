//! Interprocedural capability escape ([EFFECTS-INSTANCE]). A capability, or a
//! closure capturing one, handed to an ordinary helper is checked at the call:
//! it is refused for every parameter the helper lets escape. A parameter
//! escapes when the helper's body (directly, through a local alias, or through
//! a closure that captures it) performs it, sends it, spawns it, stores it in a
//! `mut`, hands it to C, or forwards it to another function's escaping
//! parameter or to a callee it cannot see (a function value). Calling the
//! parameter, or passing it to an inline built-in combinator (`map`, `forEach`),
//! keeps it inside the caller's `handle`. Values the helper returns are already
//! carriers of the call ([`Checker::value_carries_capability`]).
use crate::check::Checker;
use crate::env::TypeEnv;
use crate::error::TypeError;
use osprey_ast::AstNode;
use osprey_ast::{Expr, NamedArgument, SelectOperation, Stmt};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Each top-level function's escaping parameters, by index, with their names.
pub(crate) type EscapingParams = HashMap<String, BTreeMap<usize, String>>;

/// The parameters and body of one top-level function.
struct Helper<'a> {
    parameters: Vec<String>,
    body: &'a Expr,
}

/// What a body is checked against: the program's helpers, their escaping
/// parameters so far, the declared `extern fn` names and the built-ins.
struct Known<'a> {
    helpers: &'a HashMap<String, Helper<'a>>,
    escaping: &'a EscapingParams,
    externs: &'a HashSet<String>,
    builtins: &'a HashSet<String>,
}

/// Every top-level function's escaping parameters, to a fixpoint: forwarding a
/// parameter to an escaping one makes it escape too.
pub(crate) fn escaping_params(
    statements: &[Stmt],
    externs: &HashSet<String>,
    builtins: &HashSet<String>,
) -> EscapingParams {
    let helpers = helpers(statements);
    let mut escaping = EscapingParams::new();
    while let Some((name, index, parameter)) = next_escape(&helpers, &escaping, (externs, builtins))
    {
        drop(escaping.entry(name).or_default().insert(index, parameter));
    }
    escaping
}

fn helpers(statements: &[Stmt]) -> HashMap<String, Helper<'_>> {
    statements
        .iter()
        .filter_map(|statement| match statement {
            Stmt::Function {
                name,
                parameters,
                body,
                ..
            } => Some((
                name.clone(),
                Helper {
                    parameters: parameters.iter().map(|p| p.name.clone()).collect(),
                    body,
                },
            )),
            _ => None,
        })
        .collect()
}

/// The first parameter not yet known to escape that does.
fn next_escape(
    helpers: &HashMap<String, Helper<'_>>,
    escaping: &EscapingParams,
    (externs, builtins): (&HashSet<String>, &HashSet<String>),
) -> Option<(String, usize, String)> {
    let known = Known {
        helpers,
        escaping,
        externs,
        builtins,
    };
    helpers.iter().find_map(|(name, helper)| {
        helper
            .parameters
            .iter()
            .enumerate()
            .find_map(|(index, parameter)| {
                let fresh = !escaping
                    .get(name)
                    .is_some_and(|known| known.contains_key(&index));
                (fresh && escapes(helper.body, parameter, &known))
                    .then(|| (name.clone(), index, parameter.clone()))
            })
    })
}

/// One helper body under analysis: the names carrying the parameter, the
/// local names that merely rename a helper or built-in, and the program.
struct Scope<'a> {
    carriers: BTreeSet<String>,
    renames: HashMap<String, String>,
    known: &'a Known<'a>,
}

/// Whether `parameter` escapes `body`, through itself or any local alias.
fn escapes(body: &Expr, parameter: &str, known: &Known<'_>) -> bool {
    let scope = Scope {
        carriers: carriers(body, parameter),
        renames: renames(body, known),
        known,
    };
    let mut pending = vec![AstNode::Expression(body)];
    while let Some(node) = pending.pop() {
        if is_sink(node, &scope) {
            return true;
        }
        node.for_each_child(|child| pending.push(child));
    }
    false
}

/// `parameter` and every local name bound to a value mentioning it, to a fixpoint.
fn carriers(body: &Expr, parameter: &str) -> BTreeSet<String> {
    let mut carriers = BTreeSet::from([parameter.to_owned()]);
    loop {
        let before = carriers.len();
        let mut pending = vec![AstNode::Expression(body)];
        while let Some(node) = pending.pop() {
            if let Some(name) = alias_of(node, &carriers) {
                let _ = carriers.insert(name);
            }
            node.for_each_child(|child| pending.push(child));
        }
        if carriers.len() == before {
            return carriers;
        }
    }
}

/// Local `let name = helper` bindings, resolved to the helper or built-in they
/// rename, so a call through one is judged by that function's own slots.
fn renames(body: &Expr, known: &Known<'_>) -> HashMap<String, String> {
    let mut renames = HashMap::new();
    let mut pending = vec![AstNode::Expression(body)];
    while let Some(node) = pending.pop() {
        if let Some((name, target)) = renamed(node, &renames, known) {
            drop(renames.insert(name, target));
        }
        node.for_each_child(|child| pending.push(child));
    }
    renames
}

/// `let name = target` naming a helper or built-in (or a rename of one).
fn renamed(
    node: AstNode<'_>,
    renames: &HashMap<String, String>,
    known: &Known<'_>,
) -> Option<(String, String)> {
    let AstNode::Statement(Stmt::Let {
        name,
        mutable: false,
        value: Expr::Identifier(target),
        ..
    }) = node
    else {
        return None;
    };
    let resolved = renames.get(target).unwrap_or(target);
    (known.helpers.contains_key(resolved) || known.builtins.contains(resolved))
        .then(|| (name.clone(), resolved.clone()))
}

fn alias_of(node: AstNode<'_>, carriers: &BTreeSet<String>) -> Option<String> {
    match node {
        AstNode::Statement(Stmt::Let { name, value, .. }) => {
            mentions(value, carriers).then(|| name.clone())
        }
        AstNode::Statement(Stmt::Function { name, body, .. }) => {
            mentions(body, carriers).then(|| name.clone())
        }
        _ => None,
    }
}

fn mentions(expression: &Expr, carriers: &BTreeSet<String>) -> bool {
    let mut free = BTreeSet::new();
    osprey_ast::freevars::free_idents(expression, &mut free);
    !free.is_disjoint(carriers)
}

fn any_mentions<'a>(
    mut values: impl Iterator<Item = &'a Expr>,
    carriers: &BTreeSet<String>,
) -> bool {
    values.any(|value| mentions(value, carriers))
}

/// Whether `node` lets a carrier out of the helper's frame.
fn is_sink(node: AstNode<'_>, scope: &Scope<'_>) -> bool {
    match node {
        AstNode::Statement(
            Stmt::Let {
                mutable: true,
                value,
                ..
            }
            | Stmt::Assignment { value, .. },
        ) => mentions(value, &scope.carriers),
        AstNode::Expression(expression) => expression_is_sink(expression, scope),
        AstNode::Statement(_) => false,
    }
}

fn expression_is_sink(expression: &Expr, scope: &Scope<'_>) -> bool {
    match expression {
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => call_is_sink(function, arguments, named_arguments, scope),
        Expr::Pipe { left, right } => call_is_sink(right, std::slice::from_ref(left), &[], scope),
        _ => releases(expression).any(|value| mentions(value, &scope.carriers)),
    }
}

/// The operands a perform, spawn or send hands beyond the current frame.
fn releases(expression: &Expr) -> Box<dyn Iterator<Item = &Expr> + '_> {
    match expression {
        Expr::Perform {
            arguments,
            named_arguments,
            ..
        } => Box::new(
            arguments
                .iter()
                .chain(named_arguments.iter().map(|n| &n.value)),
        ),
        Expr::Spawn { body, .. } => Box::new(std::iter::once(&**body)),
        Expr::Send { value, .. } => Box::new(std::iter::once(&**value)),
        Expr::Select { operations, .. } => {
            Box::new(operations.iter().filter_map(|operation| match operation {
                SelectOperation::Send { value, .. } => Some(&**value),
                _ => None,
            }))
        }
        _ => Box::new(std::iter::empty()),
    }
}

/// Whether a call forwards a carrier to a parameter that lets it out: an
/// escaping helper parameter, a C slot, or a callee whose body is unknown.
fn call_is_sink(
    function: &Expr,
    arguments: &[Expr],
    named: &[NamedArgument],
    scope: &Scope<'_>,
) -> bool {
    let (carriers, known) = (&scope.carriers, scope.known);
    let Expr::Identifier(written) = function else {
        return any_mentions(
            arguments.iter().chain(named.iter().map(|n| &n.value)),
            carriers,
        );
    };
    let callee = scope.renames.get(written).unwrap_or(written);
    let unseen = !known.helpers.contains_key(callee) && !known.builtins.contains(callee);
    let opaque = unseen || known.externs.contains(callee);
    let escaping = known.escaping.get(callee);
    let escapes_at = |index: usize| {
        opaque
            || crate::builtins::is_c_callback_slot(callee, index)
            || escaping.is_some_and(|params| params.contains_key(&index))
    };
    let positional = arguments
        .iter()
        .enumerate()
        .any(|(index, a)| escapes_at(index) && mentions(a, carriers));
    let parameters = known
        .helpers
        .get(callee)
        .map_or(&[][..], |helper| helper.parameters.as_slice());
    positional
        || named.iter().any(|argument| {
            let index = parameters.iter().position(|p| *p == argument.name);
            (opaque || index.is_some_and(escapes_at)) && mentions(&argument.value, carriers)
        })
}

impl Checker {
    /// Reject a capability, or a value carrying one, passed to a helper's
    /// parameter that lets it escape its `handle` ([EFFECTS-INSTANCE]).
    pub(crate) fn reject_escaping_arguments(
        &mut self,
        callee: Option<&str>,
        arguments: &[Expr],
        named: &[NamedArgument],
        env: &TypeEnv,
    ) {
        let Some(params) = callee
            .and_then(|name| self.escaping_params.get(name))
            .cloned()
        else {
            return;
        };
        let callee = callee.unwrap_or_default();
        for (index, parameter) in &params {
            let argument = arguments
                .get(*index)
                .or_else(|| named_value(named, parameter));
            if let Some(argument) = argument {
                self.reject_escaping_argument(callee, parameter, argument, env);
            }
        }
    }

    fn reject_escaping_argument(
        &mut self,
        callee: &str,
        parameter: &str,
        argument: &Expr,
        env: &TypeEnv,
    ) {
        if let Some((capability, site)) = self.value_carries_capability(argument, env) {
            self.errors.push(
                TypeError::new(format!(
                    "`{callee}` lets its parameter `{parameter}` outlive the call (it performs, sends, spawns, stores or hands it to C), so `{capability}`, a capability, would escape its `handle`. Use `{capability}` inside the `handle`, or pass `{callee}` a value without it."
                ))
                .with_pos(site.or(self.expr_position)),
            );
        }
    }
}

fn named_value<'a>(named: &'a [NamedArgument], parameter: &str) -> Option<&'a Expr> {
    named
        .iter()
        .find(|argument| argument.name == parameter)
        .map(|argument| &argument.value)
}

#[cfg(test)]
#[path = "capability_escape_params_tests.rs"]
mod tests;
