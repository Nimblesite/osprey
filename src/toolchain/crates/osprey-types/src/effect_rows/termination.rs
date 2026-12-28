//! Recursion termination for `div` [ERR-DEADLINE], [ERR-DEADLINE-RECURSION]
//! (`docs/specs/language/0011-LightweightFibersAndConcurrency.md`): a recursive function
//! carries `div` unless one fixed parameter position receives, on every
//! self-call, a strict subterm that a `match` took apart from that parameter.
//! Structural descent on finite data is well founded, so such recursion ends
//! (Abel and Altenkirch, "A predicative analysis of structural recursion",
//! JFP 12(1), 2002; Koka infers `div` the same way, Leijen, MSFP 2014). Choosing
//! the parameter per call would accept a loop. Mutual recursion, self-references
//! inside a handler or `select` and any other self-reference stay `div`. A second
//! check accepts strictly guarded integer steps toward a fixed bound
//! ([`super::bounded`]).
use super::bounded::{self, Bound, Guard};
use super::{recursion::Callees, solver::curried_body, BTreeSet, Expr, Index, Instances, Stmt};
use crate::numeric::Numeric;
use crate::ty::{names, Type};
use osprey_ast::{MatchArm, Pattern};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

/// What a tracked name holds: a parameter itself, or a strict part of one.
#[derive(Clone, Copy, PartialEq)]
enum Origin {
    Whole(usize),
    Part(usize),
}

/// The functions whose recursion Osprey cannot prove terminates.
pub(super) fn diverging(
    index: &Index<'_>,
    callees: &Callees,
    instances: &Instances,
) -> BTreeSet<usize> {
    let recursive = callees.recursive();
    let proved = |id: &usize| callees.alone(*id) && descends(index, *id, instances);
    recursive.iter().copied().filter(|id| !proved(id)).collect()
}

fn descends(index: &Index<'_>, id: usize, instances: &Instances) -> bool {
    let Some(function) = index.functions.get(id) else {
        return false;
    };
    let mut parameters = function.parameters.clone();
    let body = spine(function.body, &mut parameters);
    let walk = Walk {
        index,
        id,
        scope: &function.scope,
        slots: RefCell::new((0..parameters.len()).map(|at| (at, None)).collect()),
        integer: integer_parameters(instances, &function.name, parameters.len()),
        parameters: parameters.clone(),
    };
    let env = Env {
        locals: parameters.iter().cloned().collect(),
        names: parameters
            .into_iter()
            .enumerate()
            .map(|(at, name)| (name, Origin::Whole(at)))
            .collect(),
        guards: Vec::new(),
    };
    // A parameter named like the function hides it from the whole body.
    let visible = !walk.parameters.iter().any(|name| walk.is_own_name(name));
    walk.expression(body, &env, visible) && !walk.slots.borrow().is_empty()
}

/// Which parameter positions have an integer type; unknown types are not. A
/// curried signature (`int -> int -> int`) lists its later parameters in the
/// function it returns, the same positions [`spine`] flattens.
fn integer_parameters(instances: &Instances, name: &str, count: usize) -> Vec<bool> {
    let integer = |ty: &Type| Numeric::of_type(ty).is_some_and(Numeric::is_integer);
    let mut flat: Vec<bool> = Vec::new();
    if let Some((params, ret)) = instances.signatures.get(name) {
        flat.extend(params.iter().map(integer));
        let mut rest = ret;
        while let Type::Fun { params, ret } = rest {
            flat.extend(params.iter().map(integer));
            rest = ret;
        }
    }
    flat.resize(count, false);
    flat
}

/// The innermost body of a curried spine, appending each layer's parameters.
fn spine<'a>(body: &'a Expr, parameters: &mut Vec<String>) -> &'a Expr {
    match (body, curried_body(body)) {
        (
            Expr::Lambda {
                parameters: more, ..
            },
            Some(inner),
        ) => {
            parameters.extend(more.iter().map(|p| p.name.clone()));
            spine(inner, parameters)
        }
        (
            Expr::Block {
                value: Some(value), ..
            },
            Some(_),
        ) => spine(value, parameters),
        _ => body,
    }
}

/// The tracked names in scope and the strict guards that hold here.
#[derive(Clone)]
struct Env {
    names: HashMap<String, Origin>,
    guards: Vec<Guard>,
    /// Every name a parameter, `let`, pattern or lambda binds here: such a
    /// name never means a builtin step such as `wrapAdd`.
    locals: HashSet<String>,
}

/// Why a slot shrinks: one witness must hold on every self-call, so a call
/// stepping up and another stepping down never share a slot.
#[derive(Clone, Copy, PartialEq)]
enum Witness {
    Part,
    Step(bounded::Direction, Bound),
}

struct Walk<'a> {
    index: &'a Index<'a>,
    id: usize,
    scope: &'a [String],
    /// The parameter positions that have shrunk on every self-call so far,
    /// with the one witness every call so far agreed on.
    slots: RefCell<BTreeMap<usize, Option<Witness>>>,
    /// Which parameter positions have an integer type.
    integer: Vec<bool>,
    /// The parameter names, so a named argument lands in its position.
    parameters: Vec<String>,
}

impl Walk<'_> {
    /// Whether every use of the function in `expression` is a descending call;
    /// `visible` is false once a local binding shadows the function's name.
    fn expression(&self, expression: &Expr, env: &Env, visible: bool) -> bool {
        match expression {
            Expr::Identifier(_) | Expr::Path(_) => !self.names_self(expression, visible),
            Expr::Call { .. } if self.names_self(head(expression), visible) => {
                self.descending(expression, env)
                    && positional(expression)
                        .iter()
                        .all(|a| self.expression(a, env, visible))
                    && named(expression)
                        .iter()
                        .all(|a| self.expression(&a.value, env, visible))
            }
            Expr::Match { value, arms } => {
                self.expression(value, env, visible) && self.arms(value, arms, env, visible)
            }
            Expr::Lambda {
                parameters, body, ..
            } => {
                let names = parameters.iter().map(|p| p.name.as_str());
                let (env, visible) = self.shadowed(env, visible, names);
                self.expression(body, &env, visible)
            }
            Expr::Block {
                statements, value, ..
            } => self.block(statements, value.as_deref(), env, visible),
            // A path reaches the function even past a shadowing local, so the
            // check never trusts `visible` here.
            Expr::Handler { .. } | Expr::Select { .. } => !self.mentions(expression),
            Expr::MethodCall { method, .. } if self.self_name() == Some(method.as_str()) => false,
            _ => self.children(expression, env, visible),
        }
    }

    fn children(&self, expression: &Expr, env: &Env, visible: bool) -> bool {
        let mut all = true;
        super::walk_children(expression, |child| {
            all &= self.expression(child, env, visible);
        });
        all
    }

    /// Whether `expression` names the function anywhere: inside a handler or
    /// `select` any self-reference is undecided, so it is `div`.
    fn mentions(&self, expression: &Expr) -> bool {
        let mut found = false;
        super::reachability::named_references(expression, &mut |name| {
            found |= self.index.resolve(self.scope, name) == Some(self.id);
        });
        found
    }

    fn block(&self, statements: &[Stmt], value: Option<&Expr>, env: &Env, visible: bool) -> bool {
        let (mut env, mut visible) = (env.clone(), visible);
        for statement in statements {
            if !self.statement(statement, &mut env, &mut visible) {
                return false;
            }
        }
        value.is_none_or(|value| self.expression(value, &env, visible))
    }

    fn statement(&self, statement: &Stmt, env: &mut Env, visible: &mut bool) -> bool {
        match statement {
            Stmt::Let {
                name,
                value,
                mutable,
                ..
            } => {
                let fine = self.expression(value, env, *visible);
                // A `mut` binding can be reassigned in an inner block: never trust it.
                let aliased = identifier(value).filter(|_| !*mutable);
                let origin = aliased.and_then(|source| env.names.get(source).copied());
                rebind(env, name, origin);
                let _ = env.locals.insert(name.clone());
                *visible &= !self.is_own_name(name);
                fine
            }
            Stmt::Assignment { name, value, .. } => {
                let _ = env.names.remove(name);
                self.expression(value, env, *visible)
            }
            Stmt::Expr { value, .. } => self.expression(value, env, *visible),
            _ => !self.statement_mentions(statement),
        }
    }

    fn statement_mentions(&self, statement: &Stmt) -> bool {
        let mut found = false;
        osprey_ast::AstNode::Statement(statement).for_each_child(|node| {
            if let osprey_ast::AstNode::Expression(child) = node {
                found |= self.mentions(child);
            }
        });
        found
    }

    fn arms(&self, value: &Expr, arms: &[MatchArm], env: &Env, visible: bool) -> bool {
        let origin = identifier(value).and_then(|name| env.names.get(name).copied());
        let truths = bounded::arm_truths(arms);
        arms.iter().zip(truths).all(|(arm, truth)| {
            let names = arm.pattern.bound_names();
            let (mut local, visible) =
                self.shadowed(env, visible, names.iter().map(String::as_str));
            if let Some(origin) = origin {
                taken_apart(&arm.pattern, origin, &mut local.names);
            }
            local
                .guards
                .extend(truth.map_or_default(|holds| self.guards(value, holds, env)));
            self.expression(&arm.body, &local, visible)
        })
    }

    /// The strict guards `condition` establishes in an arm where it is `holds`.
    fn guards(&self, condition: &Expr, holds: bool, env: &Env) -> Vec<Guard> {
        let integer = |at: usize| self.integer.get(at).copied().unwrap_or(false);
        bounded::guards(condition, holds, &|name| whole(env, name), &integer)
    }

    fn shadowed<'n>(
        &self,
        env: &Env,
        visible: bool,
        names: impl Iterator<Item = &'n str>,
    ) -> (Env, bool) {
        let mut env = env.clone();
        let mut visible = visible;
        for name in names {
            let _ = env.names.remove(name);
            let _ = env.locals.insert(name.to_owned());
            visible &= !self.is_own_name(name);
        }
        (env, visible)
    }

    /// Keep only the positions where this call passes a strict part of the
    /// parameter in that place, or steps it toward its guarded bound; the call
    /// descends while one position remains.
    fn descending(&self, call: &Expr, env: &Env) -> bool {
        let given = arguments(call, &self.parameters);
        let builtin =
            |name: &str| !env.locals.contains(name) && !self.index.has_shadow(self.scope, name);
        let mut slots = self.slots.borrow_mut();
        slots.retain(|at, agreed| {
            let witnesses = witnesses(&given, *at, env, &builtin);
            let kept = witnesses
                .into_iter()
                .find(|w| agreed.is_none_or(|a| a == *w));
            *agreed = kept.or(*agreed);
            kept.is_some()
        });
        !slots.is_empty()
    }

    /// A bare name means the function unless a local shadows it; a qualified
    /// path always resolves by its full path, which no local can shadow.
    fn names_self(&self, expression: &Expr, visible: bool) -> bool {
        let resolves = |name: &str| self.index.resolve(self.scope, name) == Some(self.id);
        match expression {
            Expr::TypeApply { function, .. } => self.names_self(function, visible),
            Expr::Identifier(name) => visible && resolves(name),
            Expr::Path(path) => resolves(&path.to_string()),
            _ => false,
        }
    }

    fn is_own_name(&self, name: &str) -> bool {
        self.self_name() == Some(name)
    }

    fn self_name(&self) -> Option<&str> {
        self.index
            .functions
            .get(self.id)
            .map(|function| function.name.as_str())
    }
}

/// The parameter position `name` still holds whole, if any.
fn whole(env: &Env, name: &str) -> Option<usize> {
    match env.names.get(name) {
        Some(Origin::Whole(at)) => Some(*at),
        _ => None,
    }
}

/// The argument at `at` is a strict part of the parameter in that place.
fn structural(given: &[&Expr], at: usize, env: &Env) -> bool {
    let argument = given.get(at).copied().and_then(identifier);
    argument.and_then(|name| env.names.get(name)) == Some(&Origin::Part(at))
}

/// Every reason the argument at `at` shrinks on this call: a strict part, or
/// a step by one under a guard that holds here with its bound passed back
/// unchanged. `builtin` says a step name still means the builtin.
fn witnesses(
    given: &[&Expr],
    at: usize,
    env: &Env,
    builtin: &impl Fn(&str) -> bool,
) -> Vec<Witness> {
    let parameter = |name: &str| whole(env, name);
    let unchanged = |bound: Bound| match bound {
        Bound::Literal(_) => true,
        Bound::Parameter(j) => {
            given
                .get(j)
                .copied()
                .and_then(identifier)
                .and_then(parameter)
                == Some(j)
        }
    };
    let stepped = |guard: &&Guard| {
        given
            .get(at)
            .is_some_and(|argument| bounded::steps(argument, guard, &parameter, builtin))
            && unchanged(guard.bound)
    };
    let part = structural(given, at, env).then_some(Witness::Part);
    let steps = env
        .guards
        .iter()
        .filter(|guard| guard.at == at)
        .filter(stepped);
    part.into_iter()
        .chain(steps.map(|g| Witness::Step(g.direction, g.bound)))
        .collect()
}

/// `let alias = tracked` keeps the tracked origin; any other binding forgets it.
fn rebind(env: &mut Env, name: &str, origin: Option<Origin>) {
    match origin {
        Some(origin) => {
            let _ = env.names.insert(name.to_owned(), origin);
        }
        None => {
            let _ = env.names.remove(name);
        }
    }
}

/// The callee at the bottom of a curried application `f a b`.
fn head(call: &Expr) -> &Expr {
    match call {
        Expr::Call { function, .. } => head(function),
        other => other,
    }
}

/// The positional arguments of a curried application, outermost layer last.
/// The arguments of a self-call by parameter position: positional ones in
/// order, then each named one at its parameter. A position nothing fills ends
/// the list, so the slots after it cannot shrink.
fn arguments<'e>(call: &'e Expr, parameters: &[String]) -> Vec<&'e Expr> {
    let mut placed: Vec<Option<&Expr>> = positional(call).into_iter().map(Some).collect();
    for named in named(call) {
        if let Some(at) = parameters.iter().position(|name| *name == named.name) {
            placed.resize(placed.len().max(at + 1), None);
            if let Some(slot) = placed.get_mut(at) {
                *slot = Some(&named.value);
            }
        }
    }
    placed.into_iter().map_while(|argument| argument).collect()
}

fn positional(call: &Expr) -> Vec<&Expr> {
    match call {
        Expr::Call {
            function,
            arguments: own,
            ..
        } => {
            let mut all = positional(function);
            all.extend(own);
            all
        }
        _ => Vec::new(),
    }
}

fn named(call: &Expr) -> Vec<&osprey_ast::NamedArgument> {
    match call {
        Expr::Call {
            function,
            named_arguments,
            ..
        } => {
            let mut all = named(function);
            all.extend(named_arguments);
            all
        }
        _ => Vec::new(),
    }
}

fn identifier(expression: &Expr) -> Option<&str> {
    match expression {
        Expr::Identifier(name) => Some(name),
        _ => None,
    }
}

/// Mark the names `pattern` binds strictly below its top as parts of the
/// parameter `origin` names, and the payload of `Success` as `origin` itself.
fn taken_apart(pattern: &Pattern, origin: Origin, env: &mut HashMap<String, Origin>) {
    let (Origin::Whole(at) | Origin::Part(at)) = origin;
    if let Pattern::Constructor {
        name,
        fields,
        sub_patterns,
    } = pattern
        && name == names::SUCCESS
    {
        let written = sub_patterns.iter().map(Pattern::slot_binder);
        let shorthand = fields.iter().filter(|_| sub_patterns.is_empty());
        let payload = written.chain(shorthand.map(String::as_str));
        env.extend(payload.map(|name| (name.to_owned(), origin)));
        for part in sub_patterns {
            taken_apart(part, origin, env);
        }
        return;
    }
    env.extend(
        strict_parts(pattern)
            .into_iter()
            .map(|name| (name, Origin::Part(at))),
    );
}

/// The names bound strictly inside `pattern`. An or-pattern keeps only the
/// names every alternative binds strictly: `[_, ...t] | [...t]` gives none.
/// `Success` and `Error` take nothing apart: `match` accepts them on a value
/// that is no `Result`, and a plain argument becomes a `Success` where a
/// `Result` is wanted, so a payload passed back can be the same value again.
fn strict_parts(pattern: &Pattern) -> BTreeSet<String> {
    match pattern {
        Pattern::Or(alternatives) => {
            let mut sets = alternatives.iter().map(strict_parts);
            let first = sets.next().unwrap_or_default();
            sets.fold(first, |kept, next| {
                kept.intersection(&next).cloned().collect()
            })
        }
        Pattern::Binding(_) | Pattern::TypeAnnotated { .. } => BTreeSet::new(),
        Pattern::Constructor { name, .. } if crate::pattern::is_result_variant(name) => {
            BTreeSet::new()
        }
        // A rest with no prefix binds the whole list, not a strict part of it.
        Pattern::List { elements, .. } if elements.is_empty() => BTreeSet::new(),
        _ => pattern.bound_names().into_iter().collect(),
    }
}

#[cfg(test)]
#[path = "termination_tests.rs"]
mod tests;
