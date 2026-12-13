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
/// parameter to an escaping one makes it escape too. A program that binds no
/// capability has nothing to let escape and skips the pass. Each slot's nodes,
/// carriers and renames are found once; each round only re-tests the sinks of
/// slots not yet known to escape, and collects every new escape at once.
pub(crate) fn escaping_params(
    statements: &[Stmt],
    externs: &HashSet<String>,
    builtins: &HashSet<String>,
) -> EscapingParams {
    let mut escaping = EscapingParams::new();
    if !binds_capability(statements) {
        return escaping;
    }
    let helpers = helpers(statements);
    let setup = Known {
        helpers: &helpers,
        escaping: &escaping,
        externs,
        builtins,
    };
    let mut pending: Vec<Slot<'_>> = helpers
        .iter()
        .flat_map(|helper| slots(helper, &setup))
        .collect();
    loop {
        let known = Known {
            helpers: &helpers,
            escaping: &escaping,
            externs,
            builtins,
        };
        let (found, rest): (Vec<_>, Vec<_>) =
            pending.into_iter().partition(|slot| slot.escapes(&known));
        if found.is_empty() {
            return escaping;
        }
        pending = rest;
        for slot in found {
            drop(
                escaping
                    .entry(slot.name.clone())
                    .or_default()
                    .insert(slot.index, slot.parameter.clone()),
            );
        }
    }
}

/// Whether any statement binds a capability (`handle E as cap` desugars to an
/// `Expr::Instance`): without one, no argument can carry a capability.
fn binds_capability(statements: &[Stmt]) -> bool {
    let mut pending: Vec<_> = statements.iter().map(AstNode::Statement).collect();
    while let Some(node) = pending.pop() {
        if matches!(node, AstNode::Expression(Expr::Instance { .. })) {
            return true;
        }
        node.for_each_child(|child| pending.push(child));
    }
    false
}

/// One parameter of one helper, with everything about its body that does not
/// change between rounds.
struct Slot<'a> {
    name: &'a String,
    index: usize,
    parameter: &'a String,
    nodes: Vec<AstNode<'a>>,
    scope: Scope,
}

impl Slot<'_> {
    fn escapes(&self, known: &Known<'_>) -> bool {
        self.nodes
            .iter()
            .any(|node| is_sink(*node, &self.scope, known))
    }
}

/// Every parameter slot of a helper, sharing one walk of its body.
fn slots<'a>((name, helper): (&'a String, &'a Helper<'a>), known: &Known<'_>) -> Vec<Slot<'a>> {
    let nodes = nodes(helper.body);
    let renames = renames(&nodes, known);
    let slot = |(index, parameter): (usize, &'a String)| Slot {
        name,
        index,
        parameter,
        scope: Scope {
            carriers: carriers(&nodes, parameter),
            renames: renames.clone(),
        },
        nodes: nodes.clone(),
    };
    helper.parameters.iter().enumerate().map(slot).collect()
}

fn helpers(statements: &[Stmt]) -> HashMap<String, Helper<'_>> {
    statements.iter().filter_map(helper).collect()
}

fn helper(statement: &Stmt) -> Option<(String, Helper<'_>)> {
    let Stmt::Function {
        name,
        parameters,
        body,
        ..
    } = statement
    else {
        return None;
    };
    let parameters = parameters.iter().map(|p| p.name.clone()).collect();
    Some((name.clone(), Helper { parameters, body }))
}

/// One parameter slot's view of its helper body: the names carrying the
/// parameter and the local names that merely rename a helper or built-in.
struct Scope {
    carriers: BTreeSet<String>,
    renames: HashMap<String, String>,
}

/// Every statement and expression in `body`, preorder.
fn nodes(body: &Expr) -> Vec<AstNode<'_>> {
    let (mut all, mut pending) = (Vec::new(), vec![AstNode::Expression(body)]);
    while let Some(node) = pending.pop() {
        all.push(node);
        node.for_each_child(|child| pending.push(child));
    }
    all
}

/// Local `let name = helper` bindings, resolved to what they rename.
fn renames(nodes: &[AstNode<'_>], known: &Known<'_>) -> HashMap<String, String> {
    nodes.iter().fold(HashMap::new(), |mut renames, node| {
        if let Some((name, target)) = renamed(*node, &renames, known) {
            drop(renames.insert(name, target));
        }
        renames
    })
}

/// `parameter` and every local name bound to a value mentioning it, to a fixpoint.
fn carriers(nodes: &[AstNode<'_>], parameter: &str) -> BTreeSet<String> {
    let mut carriers = BTreeSet::from([parameter.to_owned()]);
    loop {
        let found: Vec<String> = nodes
            .iter()
            .filter_map(|node| alias_of(*node, &carriers))
            .collect();
        let before = carriers.len();
        carriers.extend(found);
        if carriers.len() == before {
            return carriers;
        }
    }
}

/// `let name = target` naming a helper or built-in (or a rename of one), so a
/// call through it is judged by that function's own slots.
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

/// Whether `node` lets a carrier out of the helper's frame.
fn is_sink(node: AstNode<'_>, scope: &Scope, known: &Known<'_>) -> bool {
    match node {
        AstNode::Statement(
            Stmt::Let {
                mutable: true,
                value,
                ..
            }
            | Stmt::Assignment { value, .. },
        ) => mentions(value, &scope.carriers),
        AstNode::Expression(expression) => expression_is_sink(expression, scope, known),
        AstNode::Statement(_) => false,
    }
}

fn expression_is_sink(expression: &Expr, scope: &Scope, known: &Known<'_>) -> bool {
    match expression {
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => call_is_sink(function, arguments, named_arguments, scope, known),
        Expr::Pipe { left, right } => {
            call_is_sink(right, std::slice::from_ref(left), &[], scope, known)
        }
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
    scope: &Scope,
    known: &Known<'_>,
) -> bool {
    let callee = callee(function, scope);
    let parameters = known
        .helpers
        .get(callee)
        .map_or(&[][..], |h| h.parameters.as_slice());
    let by_name = named
        .iter()
        .map(|a| (parameters.iter().position(|p| *p == a.name), &a.value));
    arguments
        .iter()
        .enumerate()
        .map(|(index, a)| (Some(index), a))
        .chain(by_name)
        .any(|(index, argument)| {
            releases_slot(callee, index, known) && mentions(argument, &scope.carriers)
        })
}

/// The helper or built-in a call names, through local renames; "" otherwise.
fn callee<'a>(function: &'a Expr, scope: &'a Scope) -> &'a str {
    match function {
        Expr::Identifier(written) => scope.renames.get(written).unwrap_or(written),
        _ => "",
    }
}

/// Whether `callee`'s parameter at `index` lets its argument out: the callee
/// is opaque (extern, or neither a helper nor a built-in), the slot is a C
/// callback, or the helper is already known to let that parameter escape.
fn releases_slot(callee: &str, index: Option<usize>, known: &Known<'_>) -> bool {
    let opaque = known.externs.contains(callee)
        || !known.helpers.contains_key(callee) && !known.builtins.contains(callee);
    opaque
        || index.is_some_and(|index| {
            crate::builtins::is_c_callback_slot(callee, index)
                || known
                    .escaping
                    .get(callee)
                    .is_some_and(|params| params.contains_key(&index))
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
        let callee = callee.unwrap_or_default();
        for (index, parameter) in self
            .escaping_params
            .get(callee)
            .cloned()
            .unwrap_or_default()
        {
            let by_name = || named.iter().find(|a| a.name == parameter).map(|a| &a.value);
            let carried = arguments
                .get(index)
                .or_else(by_name)
                .and_then(|a| self.value_carries_capability(a, env));
            if let Some((capability, site)) = carried {
                self.errors.push(TypeError::new(format!(
                    "`{callee}` lets its parameter `{parameter}` outlive the call (it performs, sends, spawns, stores or hands it to C), so `{capability}`, a capability, would escape its `handle`. Use `{capability}` inside the `handle`, or pass `{callee}` a value without it."
                )).with_pos(site.or(self.expr_position)));
            }
        }
    }
}

#[cfg(test)]
#[path = "capability_escape_params_tests.rs"]
mod tests;
