//! Capabilities are second-class ([EFFECTS-INSTANCE],
//! docs/specs/language/0017-AlgebraicEffects.md). A capability lives only
//! inside the `handle E as cap` that binds it: it is never returned out of that
//! handle, held in a `mut`, assigned, sent over a channel, handed to C, handled
//! a second time or carried into a spawned task. Without this, two activations
//! of one `handle` site share one static identity, so a handler of one would
//! wrongly discharge a perform on the other.

use crate::check::Checker;
use crate::env::TypeEnv;
use crate::error::TypeError;
use crate::ty::{names, Type};
use osprey_ast::{Expr, NamedArgument, Position, Stmt};

/// A value that must not hold a capability, checked once resolved.
pub(crate) struct EscapeSite {
    ty: Type,
    owner: Owner,
    carried: Option<(String, Option<Position>)>,
    position: Option<Position>,
}

/// Whose value a capability would escape through.
enum Owner {
    /// The `handle E as capability` region, whose own capability (of static
    /// `identity`) must stay inside it.
    Region {
        capability: String,
        identity: String,
    },
    /// A function, which returns no capability at all.
    Function(String),
}

/// The capability a `handle E as cap` desugar binds, when `statements` and
/// `value` are exactly that shape (`crate::desugar::capability_region` in
/// `osprey-syntax`): one `let cap = <instance>` over a handler of `cap`.
pub(crate) fn region_capability<'a>(
    statements: &'a [Stmt],
    value: Option<&'a Expr>,
) -> Option<(&'a str, &'a Expr)> {
    let [Stmt::Let {
        name,
        mutable: false,
        value: Expr::Instance { .. },
        ..
    }] = statements
    else {
        return None;
    };
    match value {
        Some(handler @ Expr::Handler { effect, .. }) if effect == name => Some((name, handler)),
        _ => None,
    }
}

impl Checker {
    /// Type a `handle E as cap` region and bank its answer: it must not hold
    /// the capability it binds, directly or in a closure/container.
    pub(crate) fn infer_region(
        &mut self,
        capability: &str,
        statements: &[Stmt],
        handler: &Expr,
        env: &TypeEnv,
    ) -> Type {
        let mut local = env.child();
        for s in statements {
            self.infer_block_stmt(s, &mut local);
        }
        self.sanctioned_region = Some(capability.to_owned());
        let answer = self.infer_expr(handler, &local);
        let carried = handler_body(handler)
            .and_then(|body| self.value_carries_capability(body, &local))
            .filter(|(source, _)| source == capability);
        if let Some(identity) = self.capability_identity(capability, &local) {
            self.escapes.push(EscapeSite {
                ty: answer.clone(),
                owner: Owner::Region {
                    capability: capability.to_owned(),
                    identity,
                },
                carried,
                position: handler_position(handler),
            });
        }
        answer
    }

    /// Track a `let`: a value carrying a capability returns that capability's
    /// source name so the caller can bind it lexically in `env`, and a `mut`
    /// declaration must hold none.
    pub(crate) fn note_binding(
        &mut self,
        name: &str,
        value: &Expr,
        mutable: bool,
        env: &TypeEnv,
        position: Option<Position>,
    ) -> Option<String> {
        let (capability, site) = self.value_carries_capability(value, env)?;
        if mutable {
            self.errors.push(TypeError::new(format!(
                "The `mut` binding `{name}` holds `{capability}`, which carries a capability that must not outlive its `handle`. Use the capability directly instead of storing it."
            )).with_pos(position.or(site)));
        }
        Some(capability)
    }

    /// Reject storing a capability or capability-carrying value by assignment
    /// (including inside a handler arm).
    pub(crate) fn note_assignment(
        &mut self,
        name: &str,
        value: &Expr,
        env: &TypeEnv,
        position: Option<Position>,
    ) {
        if let Some((capability, site)) = self.value_carries_capability(value, env) {
            self.errors.push(TypeError::new(format!(
                "The assignment to `{name}` stores `{capability}`, which carries a capability that must not outlive its `handle`. Use the capability directly instead of storing it."
            )).with_pos(position.or(site)));
        }
    }

    /// The source capability name a binding refers to (either directly or
    /// through a lexical carrier).
    fn capability_source(&self, name: &str, env: &TypeEnv) -> Option<String> {
        if self.capability_identity(name, env).is_some() {
            return Some(name.to_owned());
        }
        env.carrier(name).map(str::to_owned)
    }

    /// The source capability name any free variable of `expression` refers to.
    fn free_capability(&self, expression: &Expr, env: &TypeEnv) -> Option<String> {
        let mut free = std::collections::BTreeSet::new();
        osprey_ast::freevars::free_idents(expression, &mut free);
        free.into_iter()
            .find_map(|name| self.capability_source(&name, env))
    }

    /// Whether evaluating `expression` produces a value holding a capability
    /// (directly, in a captured closure, or inside a container/record/carrier),
    /// returning `(source_capability_name, escape_position)`.
    pub(crate) fn value_carries_capability(
        &self,
        expression: &Expr,
        env: &TypeEnv,
    ) -> Option<(String, Option<Position>)> {
        match expression {
            Expr::Identifier(name) => self.capability_source(name, env).map(|cap| (cap, None)),
            Expr::Lambda { position, .. } => self
                .free_capability(expression, env)
                .map(|cap| (cap, *position)),
            Expr::List(items, pos) => items
                .iter()
                .find_map(|item| self.value_carries_capability(item, env))
                .map(|(cap, p)| (cap, p.or(*pos))),
            Expr::Map(entries) => entries.iter().find_map(|entry| {
                self.value_carries_capability(&entry.key, env)
                    .or_else(|| self.value_carries_capability(&entry.value, env))
            }),
            Expr::Object(fields) | Expr::TypeConstructor { fields, .. } => fields
                .iter()
                .find_map(|field| self.value_carries_capability(&field.value, env)),
            Expr::Update { record, fields } => self
                .capability_source(record, env)
                .map(|cap| (cap, None))
                .or_else(|| {
                    fields
                        .iter()
                        .find_map(|field| self.value_carries_capability(&field.value, env))
                }),
            Expr::TypeApply {
                function, position, ..
            } => self
                .value_carries_capability(function, env)
                .map(|(cap, p)| (cap, p.or(*position))),
            Expr::FieldAccess { target, .. } => self.value_carries_capability(target, env),
            Expr::Block {
                statements,
                value,
                position,
            } => self.block_carries_capability(statements, value.as_deref(), *position, env),
            Expr::Match { arms, .. } => arms.iter().find_map(|arm| {
                let mut local = env.child();
                for name in osprey_ast::freevars::pattern_bindings(&arm.pattern) {
                    local.remove(&name);
                }
                self.value_carries_capability(&arm.body, &local)
            }),
            Expr::Handler {
                body,
                arms,
                position,
                ..
            } => self
                .value_carries_capability(body, env)
                .or_else(|| {
                    arms.iter().find_map(|arm| {
                        let mut local = env.child();
                        for param in &arm.params {
                            local.remove(param);
                        }
                        self.value_carries_capability(&arm.body, &local)
                    })
                })
                .map(|(cap, p)| (cap, p.or(*position))),
            _ => None,
        }
    }

    fn block_carries_capability(
        &self,
        statements: &[Stmt],
        value: Option<&Expr>,
        position: Option<Position>,
        env: &TypeEnv,
    ) -> Option<(String, Option<Position>)> {
        let mut local = env.child();
        if let Some((capability, handler)) = region_capability(statements, value) {
            local.remove(capability);
            return handler_body(handler)
                .and_then(|body| self.value_carries_capability(body, &local))
                .map(|(cap, p)| (cap, p.or(position)));
        }
        for statement in statements {
            if let Stmt::Let { name, value, .. } = statement {
                let carried = self.value_carries_capability(value, &local);
                local.remove(name);
                if let Some((cap, _)) = carried {
                    local.set_carrier(name, cap);
                }
            }
        }
        value
            .and_then(|tail| self.value_carries_capability(tail, &local))
            .map(|(cap, p)| (cap, p.or(position)))
    }

    /// Reject a `handle` of a capability other than the one `handle E as cap`
    /// installs: that handle alone answers it.
    pub(crate) fn reject_rehandle(
        &mut self,
        capability: &str,
        sanctioned: Option<&str>,
        position: Option<Position>,
    ) -> bool {
        if sanctioned == Some(capability) {
            return false;
        }
        self.errors.push(
            TypeError::new(format!(
                "`{capability}` is a capability, so only the `handle E as {capability}` that binds it can handle it. Handle the effect itself instead."
            ))
            .with_pos(position),
        );
        true
    }

    /// Reject a `spawn` body that names a capability, or a closure carrying
    /// one: the task runs outside the handle that binds it.
    pub(crate) fn reject_spawned_capabilities(&mut self, body: &Expr, env: &TypeEnv) {
        if let Some(capability) = self.free_capability(body, env) {
            self.errors.push(
                TypeError::new(format!(
                    "The `spawn` uses `{capability}`, which carries a capability, but a spawned task runs outside the `handle` that binds it. Use the capability before spawning, or handle the effect inside the task."
                ))
                .with_pos(first_position(body).or(self.expr_position)),
            );
        }
    }

    /// Reject sending a capability or capability-carrying value over a channel
    /// (including `select { send(...) }`).
    pub(crate) fn reject_sent_capabilities(&mut self, value: &Expr, env: &TypeEnv) {
        if let Some((capability, site)) = self.value_carries_capability(value, env) {
            self.errors.push(
                TypeError::new(format!(
                    "The channel `send` passes `{capability}`, which carries a capability, so another fiber could use it after its `handle` ends. Use `{capability}` before sending, or send a plain value instead."
                ))
                .with_pos(site.or(self.expr_position)),
            );
        }
    }

    /// Reject passing a capability or capability-carrying callback across a C
    /// boundary (declared `extern` or builtin C callback slot).
    pub(crate) fn reject_callback_capabilities(
        &mut self,
        callee: Option<&str>,
        arguments: &[Expr],
        named: &[NamedArgument],
        env: &TypeEnv,
    ) {
        let Some(name) = callee else { return };
        let is_extern = self.extern_fns.contains(name);
        for (index, argument) in arguments.iter().enumerate() {
            if !is_extern && !crate::builtins::is_c_callback_slot(name, index) {
                continue;
            }
            self.reject_callback_arg(argument, env);
        }
        if is_extern {
            for argument in named {
                self.reject_callback_arg(&argument.value, env);
            }
        }
    }

    fn reject_callback_arg(&mut self, argument: &Expr, env: &TypeEnv) {
        if let Some((capability, site)) = self.value_carries_capability(argument, env) {
            self.errors.push(
                TypeError::new(format!(
                    "The C callback passes `{capability}`, which carries a capability, across a C frame where its `handle` cannot follow. Use `{capability}` before calling C, or pass a callback without it."
                ))
                .with_pos(site.or(self.expr_position)),
            );
        }
    }

    /// Bank a function's return type and returned capability carrier: no
    /// function returns a capability or a closure carrying one.
    pub(crate) fn note_function_return(
        &mut self,
        name: &str,
        ret: &Type,
        carried: Option<(String, Option<Position>)>,
        position: Option<Position>,
    ) {
        self.escapes.push(EscapeSite {
            ty: ret.clone(),
            owner: Owner::Function(name.to_owned()),
            carried,
            position,
        });
    }

    /// Report every banked value that resolved to hold a capability, once
    /// per capability: a region's escape is not reported again where its
    /// function returns it.
    pub(crate) fn validate_escapes(&mut self) {
        let mut reported = Vec::new();
        for site in std::mem::take(&mut self.escapes) {
            let mut held = Vec::new();
            capability_identities(&self.ctx.apply(&site.ty), &mut held);
            let (message, position) = match site.owner {
                Owner::Region {
                    capability,
                    identity,
                } if held.contains(&identity) || site.carried.is_some() => {
                    reported.push(identity);
                    let pos = site.carried.and_then(|(_, pos)| pos).or(site.position);
                    (
                        format!(
                            "The capability `{capability}` escapes the `handle` that binds it in that handle's value. Return a plain value, and use `{capability}` only inside its `handle`."
                        ),
                        pos,
                    )
                }
                Owner::Function(name)
                    if held.iter().any(|id| !reported.contains(id)) || site.carried.is_some() =>
                {
                    let (detail, pos) = match site.carried {
                        Some((capability, escape_pos)) => (
                            format!("capability `{capability}`"),
                            escape_pos.or(site.position),
                        ),
                        None => (String::from("a capability"), site.position),
                    };
                    (
                        format!(
                            "The function `{name}` returns {detail}, but a capability never leaves the code it is passed to. Return a plain value instead."
                        ),
                        pos,
                    )
                }
                _ => continue,
            };
            self.errors.push(TypeError::new(message).with_pos(position));
        }
    }

    /// The static identity of the capability `name` is bound to, if any. A
    /// capability's type is closed, so the scheme body is read as is: no
    /// instantiation, no fresh variables.
    fn capability_identity(&self, name: &str, env: &TypeEnv) -> Option<String> {
        match self.ctx.apply(&env.get(name)?.ty) {
            Type::Con { name, args } if name == names::CAPABILITY => match args.as_slice() {
                [_, identity] => Some(identity.to_string()),
                _ => None,
            },
            _ => None,
        }
    }
}

/// Collect the identity of every capability `ty` holds into `out`.
fn capability_identities(ty: &Type, out: &mut Vec<String>) {
    let mut all = |types: &[Type]| types.iter().for_each(|t| capability_identities(t, out));
    match ty {
        Type::Con { name, args } if name == names::CAPABILITY => {
            if let [_, identity] = args.as_slice() {
                out.push(identity.to_string());
            }
        }
        Type::Con { args, .. } => all(args),
        // A function that takes a capability holds none; one that returns
        // one does (ML curries `f a b` into exactly the first kind).
        Type::Fun { ret, .. } => capability_identities(ret, out),
        Type::Record { fields, .. } => fields.values().for_each(|t| capability_identities(t, out)),
        Type::Union { variants, .. } => all(variants),
        Type::Var(_) => {}
    }
}

fn handler_position(handler: &Expr) -> Option<Position> {
    match handler {
        Expr::Handler { position, .. } => *position,
        _ => None,
    }
}

fn handler_body(handler: &Expr) -> Option<&Expr> {
    match handler {
        Expr::Handler { body, .. } => Some(body),
        _ => None,
    }
}

pub(crate) fn first_position(expression: &Expr) -> Option<Position> {
    match expression {
        Expr::Block {
            statements,
            value,
            position,
        } => statements
            .first()
            .and_then(osprey_ast::stmt_meta::statement_position)
            .or(*position)
            .or_else(|| value.as_deref().and_then(first_position)),
        Expr::List(_, position)
        | Expr::Binary { position, .. }
        | Expr::TypeApply { position, .. }
        | Expr::Lambda { position, .. }
        | Expr::Perform { position, .. }
        | Expr::Handler { position, .. }
        | Expr::Mask { position, .. }
        | Expr::Instance { position, .. }
            if position.is_some() =>
        {
            *position
        }
        _ => {
            let mut found = None;
            osprey_ast::AstNode::Expression(expression).for_each_child(|node| {
                if found.is_some() {
                    return;
                }
                found = match node {
                    osprey_ast::AstNode::Expression(child) => first_position(child),
                    osprey_ast::AstNode::Statement(statement) => {
                        osprey_ast::stmt_meta::statement_position(statement)
                    }
                };
            });
            found
        }
    }
}

#[cfg(test)]
#[path = "capability_escape_tests.rs"]
mod tests;
