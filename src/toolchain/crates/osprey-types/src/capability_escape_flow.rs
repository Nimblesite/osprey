//! Type-guided, exhaustive capability carrier flow analysis ([EFFECTS-INSTANCE]).
//! Keeps `capability_escape.rs` focused on reporting and under 500 LOC.

use std::collections::{BTreeSet, HashMap};

use crate::check::Checker;
use crate::env::TypeEnv;
use crate::ty::{names, Type};
use osprey_ast::{Expr, HandlerArm, MatchArm, NamedArgument, Parameter, Position, Stmt};

impl Checker {
    /// Whether `ty` can represent a capability, a closure capturing one, or a
    /// container/record/union holding one. Fails closed for unresolved type
    /// variables and opaque/unknown nominal types.
    pub(crate) fn type_can_carry_capability(&self, ty: &Type, seen: &mut BTreeSet<String>) -> bool {
        match ty {
            Type::Fun { .. } | Type::Var(_) => true,
            Type::Record { fields, .. } => fields
                .values()
                .any(|field| self.type_can_carry_capability(field, seen)),
            Type::Union { variants, .. } => variants
                .iter()
                .any(|variant| self.type_can_carry_capability(variant, seen)),
            Type::Con { name, args } => self.con_can_carry_capability(name, args, seen),
        }
    }

    fn con_can_carry_capability(
        &self,
        name: &str,
        args: &[Type],
        seen: &mut BTreeSet<String>,
    ) -> bool {
        if PLAIN_SCALARS.contains(&name) {
            return false;
        }
        if matches!(
            name,
            names::CAPABILITY | names::ANY | names::FUNCTION | names::PTR
        ) {
            return true;
        }
        if args
            .iter()
            .any(|arg| self.type_can_carry_capability(arg, seen))
        {
            return true;
        }
        if PARAMETRIC_CONTAINERS.contains(&name) {
            return false;
        }
        self.user_type_can_carry_capability(name, args, seen)
    }

    fn owner_ctors(&self, name: &str) -> Vec<&crate::check::CtorInfo> {
        if let Some(variants) = self.union_variants.get(name) {
            let ctors: Vec<_> = variants.iter().filter_map(|v| self.ctors.get(v)).collect();
            if !ctors.is_empty() {
                return ctors;
            }
        }
        self.ctors.get(name).into_iter().collect()
    }

    fn user_type_can_carry_capability(
        &self,
        name: &str,
        args: &[Type],
        seen: &mut BTreeSet<String>,
    ) -> bool {
        let ctors = self.owner_ctors(name);
        if ctors.is_empty() {
            return true;
        }
        // No argument here can carry one, so whichever stand for the
        // parameters, only the declaration decides.
        let cacheable = seen.is_empty()
            && ctors
                .iter()
                .all(|ctor| ctor.type_params.len() <= args.len());
        if cacheable && let Some(&cached) = self.capability_carriers.borrow().get(name) {
            return cached;
        }
        #[cfg(test)]
        super::tests::count_verdict();
        if !seen.insert(name.to_owned()) {
            return false;
        }
        let carries = ctors.into_iter().any(|ctor| {
            let given = |at: usize| args.get(at).cloned().unwrap_or(Type::Var(0));
            let named = ctor.type_params.iter().enumerate();
            let pmap: HashMap<String, Type> = named.map(|(at, p)| (p.clone(), given(at))).collect();
            ctor.fields.iter().any(|(_, raw_ty)| {
                let resolved = crate::convert::type_name_to_type(raw_ty, &pmap);
                self.type_can_carry_capability(&resolved, seen)
            })
        });
        let _ = seen.remove(name);
        if cacheable {
            let mut known = self.capability_carriers.borrow_mut();
            let _ = known.insert(name.to_owned(), carries);
        }
        carries
    }

    /// Whether `expression`'s inferred type can carry a capability. Fails closed
    /// when no type was recorded for `expression`.
    pub(crate) fn expression_can_carry_capability(&self, expression: &Expr) -> bool {
        let Some(ty) = self
            .expression_types
            .as_ref()
            .and_then(|types| types.get(&std::ptr::from_ref(expression).addr()))
        else {
            return true;
        };
        self.type_can_carry_capability(&self.ctx.apply(ty), &mut BTreeSet::new())
    }

    /// Whether evaluating `expression` produces a value holding a capability
    /// (directly, in a captured closure, or via a container/call/match/handler),
    /// returning `(source_capability_name, escape_position)`.
    pub(crate) fn value_carries_capability(
        &self,
        expression: &Expr,
        env: &TypeEnv,
    ) -> Option<(String, Option<Position>)> {
        if !self.expression_can_carry_capability(expression) {
            return None;
        }
        match expression {
            Expr::Integer(_)
            | Expr::Float(_)
            | Expr::Str(_)
            | Expr::Bool(_)
            | Expr::InterpolatedStr(_)
            | Expr::Spawn { .. }
            | Expr::Send { .. }
            | Expr::Instance { .. } => None,
            Expr::Identifier(name) => self.capability_source(name, env).map(|cap| (cap, None)),
            Expr::Path(path) => self
                .capability_source(&path.to_string(), env)
                .map(|cap| (cap, None)),
            Expr::Lambda { position, .. } => self
                .free_capability(expression, env)
                .map(|cap| (cap, *position)),
            Expr::List(..)
            | Expr::Map(_)
            | Expr::Object(_)
            | Expr::TypeConstructor { .. }
            | Expr::Update { .. } => self.collection_carries_capability(expression, env),
            Expr::TypeApply {
                function, position, ..
            } => self
                .value_carries_capability(function, env)
                .map(|(cap, p)| (cap, p.or(*position))),
            Expr::FieldAccess { target, .. } => self.value_carries_capability(target, env),
            Expr::Index { target, index } => self
                .value_carries_capability(target, env)
                .or_else(|| self.value_carries_capability(index, env)),
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } => self.call_carries_capability(function, arguments, named_arguments, env),
            Expr::MethodCall {
                target,
                arguments,
                named_arguments,
                ..
            } => self.call_carries_capability(target, arguments, named_arguments, env),
            Expr::Perform {
                arguments,
                named_arguments,
                position,
                ..
            } => self
                .args_carry_capability(arguments, named_arguments, env)
                .map(|(cap, p)| (cap, p.or(*position))),
            Expr::Binary {
                left,
                right,
                position,
                ..
            } => self
                .value_carries_capability(left, env)
                .or_else(|| self.value_carries_capability(right, env))
                .map(|(cap, p)| (cap, p.or(*position))),
            Expr::Unary { operand, .. } | Expr::Await(operand) | Expr::Recv(operand) => {
                self.value_carries_capability(operand, env)
            }
            Expr::Yield(inner) | Expr::Resume(inner) => inner
                .as_deref()
                .and_then(|value| self.value_carries_capability(value, env)),
            Expr::Mask { body, position, .. } => self
                .value_carries_capability(body, env)
                .map(|(cap, p)| (cap, p.or(*position))),
            Expr::Block {
                statements,
                value,
                position,
            } => self.block_carries_capability(statements, value.as_deref(), *position, env),
            Expr::Match { value, arms } => self.match_carries_capability(value, arms, env),
            Expr::Select { arms, .. } => self.select_arms_carry_capability(arms, env),
            Expr::Handler {
                body,
                arms,
                return_clause,
                position,
                ..
            } => self.handler_carries_capability(
                body,
                arms,
                return_clause.as_deref(),
                *position,
                env,
            ),
        }
    }

    fn collection_carries_capability(
        &self,
        expression: &Expr,
        env: &TypeEnv,
    ) -> Option<(String, Option<Position>)> {
        let fields_carry = |fields: &[osprey_ast::FieldAssignment]| {
            fields
                .iter()
                .find_map(|field| self.value_carries_capability(&field.value, env))
        };
        match expression {
            Expr::List(items, pos) => items
                .iter()
                .find_map(|item| self.value_carries_capability(item, env))
                .map(|(cap, p)| (cap, p.or(*pos))),
            Expr::Map(entries) => entries.iter().find_map(|entry| {
                self.value_carries_capability(&entry.key, env)
                    .or_else(|| self.value_carries_capability(&entry.value, env))
            }),
            Expr::Object(fields) | Expr::TypeConstructor { fields, .. } => fields_carry(fields),
            Expr::Update { record, fields } => self
                .capability_source(record, env)
                .map(|cap| (cap, None))
                .or_else(|| fields_carry(fields)),
            _ => None,
        }
    }

    fn call_carries_capability(
        &self,
        callee: &Expr,
        arguments: &[Expr],
        named_arguments: &[NamedArgument],
        env: &TypeEnv,
    ) -> Option<(String, Option<Position>)> {
        self.value_carries_capability(callee, env)
            .or_else(|| self.args_carry_capability(arguments, named_arguments, env))
    }

    pub(super) fn args_carry_capability(
        &self,
        arguments: &[Expr],
        named_arguments: &[NamedArgument],
        env: &TypeEnv,
    ) -> Option<(String, Option<Position>)> {
        arguments
            .iter()
            .find_map(|arg| self.value_carries_capability(arg, env))
            .or_else(|| {
                named_arguments
                    .iter()
                    .find_map(|arg| self.value_carries_capability(&arg.value, env))
            })
    }

    fn match_carries_capability(
        &self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        env: &TypeEnv,
    ) -> Option<(String, Option<Position>)> {
        let carried = self.value_carries_capability(scrutinee, env);
        arms.iter().find_map(|arm| {
            let mut local = env.child();
            for name in osprey_ast::freevars::pattern_bindings(&arm.pattern) {
                local.remove(&name);
                if let Some((ref cap, _)) = carried {
                    local.set_carrier(&name, cap.clone());
                }
            }
            self.value_carries_capability(&arm.body, &local)
        })
    }

    fn select_arms_carry_capability(
        &self,
        arms: &[MatchArm],
        env: &TypeEnv,
    ) -> Option<(String, Option<Position>)> {
        arms.iter().find_map(|arm| {
            let mut local = env.child();
            for name in osprey_ast::freevars::pattern_bindings(&arm.pattern) {
                local.remove(&name);
            }
            self.value_carries_capability(&arm.body, &local)
        })
    }

    fn handler_carries_capability(
        &self,
        body: &Expr,
        arms: &[HandlerArm],
        return_clause: Option<&Expr>,
        position: Option<Position>,
        env: &TypeEnv,
    ) -> Option<(String, Option<Position>)> {
        let body_carried = self.value_carries_capability(body, env);
        let from_body = match return_clause {
            Some(Expr::Lambda {
                parameters,
                body: ret_body,
                ..
            }) => {
                let mut local = env.child();
                for param in parameters {
                    local.remove(&param.name);
                }
                if let (Some(param), Some((cap, _))) = (parameters.first(), &body_carried) {
                    local.set_carrier(&param.name, cap.clone());
                }
                self.value_carries_capability(ret_body, &local)
            }
            Some(clause) => self.value_carries_capability(clause, env).or(body_carried),
            None => body_carried,
        };
        from_body
            .or_else(|| {
                arms.iter().find_map(|arm| {
                    let mut local = env.child();
                    for param in &arm.params {
                        local.remove(param);
                    }
                    self.value_carries_capability(&arm.body, &local)
                })
            })
            .map(|(cap, p)| (cap, p.or(position)))
    }

    fn block_carries_capability(
        &self,
        statements: &[Stmt],
        value: Option<&Expr>,
        position: Option<Position>,
        env: &TypeEnv,
    ) -> Option<(String, Option<Position>)> {
        let mut local = env.child();
        if let Some((capability, handler)) =
            crate::capability_escape::region_capability(statements, value)
        {
            local.remove(capability);
            return self
                .value_carries_capability(handler, &local)
                .map(|(cap, p)| (cap, p.or(position)));
        }
        let (_, local) = self.resolve_block_carriers(statements, &local);
        value
            .and_then(|tail| self.value_carries_capability(tail, &local))
            .map(|(cap, p)| (cap, p.or(position)))
    }

    /// Resolve sibling `let` and local `fn` carriers in lexical order to a
    /// fixpoint, preserving shadowing and forward references to local `fn`s.
    pub(crate) fn resolve_block_carriers(
        &self,
        statements: &[Stmt],
        env: &TypeEnv,
    ) -> (HashMap<String, String>, TypeEnv) {
        let mut fn_carriers: HashMap<String, String> = HashMap::new();
        loop {
            let mut local = env.child();
            for (name, cap) in &fn_carriers {
                local.set_carrier(name, cap.clone());
            }
            let mut changed = false;
            for statement in statements {
                self.bind_block_carrier(statement, &mut local);
                if let Stmt::Function { name, .. } = statement
                    && let Some(cap) = local.carrier(name)
                    && fn_carriers.get(name).map(String::as_str) != Some(cap)
                {
                    drop(fn_carriers.insert(name.clone(), cap.to_owned()));
                    changed = true;
                }
            }
            if !changed {
                return (fn_carriers, local);
            }
        }
    }

    fn bind_block_carrier(&self, statement: &Stmt, local: &mut TypeEnv) {
        match statement {
            Stmt::Let { name, value, .. } => {
                let carried = self.value_carries_capability(value, local);
                local.remove(name);
                if let Some((cap, _)) = carried {
                    local.set_carrier(name, cap);
                }
            }
            Stmt::Function {
                name,
                parameters,
                body,
                ..
            } => {
                let carried = self.free_capability_in_function(name, parameters, body, local);
                local.remove(name);
                if let Some(cap) = carried {
                    local.set_carrier(name, cap);
                }
            }
            _ => {}
        }
    }

    /// The source capability name any free variable of a local `Stmt::Function`
    /// captures (excluding its own name and parameters).
    pub(crate) fn free_capability_in_function(
        &self,
        name: &str,
        parameters: &[Parameter],
        body: &Expr,
        env: &TypeEnv,
    ) -> Option<String> {
        let mut free = BTreeSet::new();
        osprey_ast::freevars::free_idents(body, &mut free);
        let _ = free.remove(name);
        for param in parameters {
            let _ = free.remove(&param.name);
        }
        free.into_iter()
            .find_map(|ident| self.capability_source(&ident, env))
    }

    /// Propagate a scrutinee's capability carrier into match-arm bindings whose
    /// inferred type can carry a capability.
    pub(crate) fn propagate_pattern_carriers(
        &self,
        pattern: &osprey_ast::Pattern,
        carrier: Option<&str>,
        env: &mut TypeEnv,
    ) {
        let Some(cap) = carrier else { return };
        for name in osprey_ast::freevars::pattern_bindings(pattern) {
            let may_hold = env.get(&name).is_none_or(|scheme| {
                self.type_can_carry_capability(&self.ctx.apply(&scheme.ty), &mut BTreeSet::new())
            });
            if may_hold {
                env.set_carrier(&name, cap.to_owned());
            }
        }
    }
}

const PLAIN_SCALARS: &[&str] = &[
    names::INT,
    names::FLOAT,
    names::STRING,
    names::BOOL,
    names::UNIT,
    names::NEVER,
    names::ARITH_KIND,
    names::ARITH_FAULT,
    names::ARITH_OVERFLOW,
    names::ARITH_DIVIDE_BY_ZERO,
    names::ARITH_REMAINDER_BY_ZERO,
    names::DEADLINE_EXCEEDED,
    names::INDEX_OUT_OF_BOUNDS,
    "i8",
    "i16",
    "i32",
    "i64",
    "u8",
    "u16",
    "u32",
    "u64",
    "f16",
    "f32",
    "f64",
];

const PARAMETRIC_CONTAINERS: &[&str] = &[
    names::LIST,
    names::MAP,
    names::OPTION,
    names::RESULT,
    names::FIBER,
    names::CHANNEL,
    names::ITERATOR,
    names::GPU_BUFFER,
];
