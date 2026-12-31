//! Call inference: callees, type applications, methods, UFCS and argument
//! ordering.
use super::applied_type_parameter;
use crate::check::Checker;
use crate::env::TypeEnv;
use crate::error::TypeError;
use crate::numeric::Numeric;
use crate::ty::names;
use crate::ty::Type;
use osprey_ast::Expr;
use osprey_ast::NamedArgument;
use osprey_ast::TypeExpr;
use std::collections::HashMap;

impl Checker {
    #[inline(never)]
    pub(super) fn infer_call(
        &mut self,
        site: &Expr,
        function: &Expr,
        arguments: &[Expr],
        named: &[NamedArgument],
        env: &TypeEnv,
    ) -> Type {
        if let Some(parts) = crate::methods::parts(site) {
            return self.infer_method_call(site, parts, env);
        }
        let (fname, ft) = self.infer_callee(function, env);
        if self.callback_arity_mismatch(fname.as_deref(), &ft, arguments) {
            return self.ctx.fresh();
        }
        if self.min_max_named(fname.as_deref(), named, env) {
            return self.ctx.fresh();
        }
        if fname.as_deref() == Some("httpListen") && !arguments.is_empty() && !named.is_empty() {
            return self.infer_timed_http_listen(&ft, arguments, named, env);
        }
        if self.refuse_argument_names(fname.as_deref(), None, arguments, named, env) {
            return self.ctx.fresh();
        }
        if let Some(name) = &fname {
            self.note_passed_conditions(name, arguments, named, env);
        }
        let slots = self.open_slots(&ft);
        let args = self.ordered_arg_types(fname.as_deref(), &ft, arguments, named, env);
        self.reject_callback_capabilities(fname.as_deref(), arguments, named, env);
        self.reject_escaping_arguments(fname.as_deref(), arguments, named, env);
        self.apply_bound_fn(fname.as_deref(), &ft, args, env, &slots)
    }

    /// Typecheck `httpListen(server, handle, deadline: ms)` ([ERR-FIBER-SERVER-DEADLINE]).
    #[inline(never)]
    fn infer_timed_http_listen(
        &mut self,
        ft: &Type,
        arguments: &[Expr],
        named: &[NamedArgument],
        env: &TypeEnv,
    ) -> Type {
        let args = self.positional_arg_types(ft, arguments, env);
        for na in named {
            let ty = self.infer_expr(&na.value, env);
            if na.name == "deadline" {
                self.push_unify(&ty, &Type::int());
            } else {
                self.errors.push(TypeError::new(format!(
                    "`httpListen` does not accept named argument `{}`; use `deadline:` to set a per-request budget.",
                    na.name
                )));
            }
        }
        self.reject_callback_capabilities(Some("httpListen"), arguments, named, env);
        self.apply_bound_fn(Some("httpListen"), ft, args, env, ft)
    }

    pub(super) fn infer_callee(
        &mut self,
        function: &Expr,
        env: &TypeEnv,
    ) -> (Option<String>, Type) {
        match function {
            Expr::TypeApply {
                function,
                type_args,
                position,
            } => self.infer_type_application(function, type_args, *position, env),
            Expr::Identifier(name) => (Some(name.clone()), self.infer_expr(function, env)),
            Expr::Path(path) => {
                let name = path.to_string();
                let ty = self.infer_expr(function, env);
                (Some(name), ty)
            }
            other => (None, self.infer_called(other, env)),
        }
    }

    /// Pin declared binders in this call's fresh instantiation [TYPE-GENERICS-APPLY].
    #[inline(never)]
    pub(super) fn infer_type_application(
        &mut self,
        function: &Expr,
        type_args: &[TypeExpr],
        position: Option<osprey_ast::Position>,
        env: &TypeEnv,
    ) -> (Option<String>, Type) {
        let name = match function {
            Expr::Identifier(name) => name.clone(),
            Expr::Path(path) => path.to_string(),
            _ => {
                self.errors
                    .push(TypeError::new("type arguments require a named function"));
                return (None, self.infer_expr(function, env));
            }
        };
        let Some(applied) = env.applied(&mut self.ctx, &name) else {
            return (Some(name.clone()), self.lookup_ident(&name, env));
        };
        let crate::env::AppliedSignature {
            ty,
            obligations,
            params,
            bindings,
        } = applied;
        let obligations =
            self.located_obligations(obligations, position.or(self.expr_position), &name);
        self.builtin_uses.extend(obligations);
        if let Some(position) = position {
            self.application_tys.push((position, bindings.clone()));
        }
        drop(
            self.instantiations
                .insert(std::ptr::from_ref(function).addr(), bindings),
        );
        if params.len() == type_args.len() {
            let binder = self.current_fn_typarams.clone();
            for (param, arg) in params.iter().zip(type_args) {
                let written = self.written_type_argument(arg, &binder, position);
                self.push_unify(param, &written);
            }
        } else {
            self.errors.push(
                TypeError::type_arguments("function", &name, params.len(), type_args.len())
                    .with_pos(position),
            );
        }
        (Some(name), ty)
    }

    /// Validate written arguments before conversion can discard an invalid
    /// application of an enclosing binder [TYPE-GENERICS-APPLY].
    pub(crate) fn written_type_argument(
        &mut self,
        argument: &TypeExpr,
        binder: &HashMap<String, Type>,
        position: Option<osprey_ast::Position>,
    ) -> Type {
        let written = self.annotation_type(argument, binder, position);
        self.validate_type_argument(&written, position);
        written
    }

    /// Preserve lexical binders in annotations without accepting applications
    /// that conversion would otherwise silently drop [TYPE-GENERICS-FN].
    pub(crate) fn annotation_type(
        &mut self,
        argument: &TypeExpr,
        binder: &HashMap<String, Type>,
        position: Option<osprey_ast::Position>,
    ) -> Type {
        if let Some(name) = applied_type_parameter(argument, binder) {
            self.errors.push(
                TypeError::new(format!(
                    "type parameter `{name}` cannot take type arguments"
                ))
                .with_pos(position),
            );
        }
        let written = crate::convert::type_expr_to_type(argument, binder);
        self.applied_constructors(&written)
    }

    /// `written` with every generic constructor named without its arguments
    /// (`fib: Fiber`, Python's bare `list`) applied to fresh variables, as if
    /// its arguments had been left to inference: `Fiber` reads as `Fiber<_>`.
    /// Kept nullary, `Fiber` unified with any fiber and carried no result
    /// type, so the check accepted a program codegen could not lay out (#340)
    /// [COMPILER-RED-FAILS].
    fn applied_constructors(&mut self, written: &Type) -> Type {
        match written {
            Type::Con { name, args }
                if let (true, [effect]) = (name == names::CAPABILITY, args.as_slice()) =>
            {
                self.capability_parameter(effect)
            }
            Type::Con { name, args } if args.is_empty() => {
                let arity = crate::variance::constructor_arity(&self.ctx, name);
                let args = (0..arity).map(|_| self.ctx.fresh()).collect();
                Type::con(name.clone(), args)
            }
            Type::Con { name, args } => {
                let args = args
                    .iter()
                    .map(|arg| self.applied_constructors(arg))
                    .collect();
                Type::con(name.clone(), args)
            }
            Type::Fun { params, ret } => {
                let params = params
                    .iter()
                    .map(|p| self.applied_constructors(p))
                    .collect();
                Type::fun(params, self.applied_constructors(ret))
            }
            other => other.clone(),
        }
    }

    /// Written arguments name declared types or an enclosing binder, never a
    /// new nominal type inferred from a misspelled name [TYPE-GENERICS-APPLY].
    fn validate_type_argument(&mut self, ty: &Type, position: Option<osprey_ast::Position>) {
        match ty {
            Type::Con { name, args } => {
                let primitive = matches!(
                    name.as_str(),
                    names::BOOL
                        | names::STRING
                        | names::UNIT
                        | names::ANY
                        | names::PTR
                        | names::CHANNEL
                        | names::ITERATOR
                        | names::GPU_BUFFER
                ) || Numeric::of_name(name).is_some();
                if !primitive
                    && self.ctx.variance_of(name).is_none()
                    && !self.ctors.values().any(|ctor| ctor.owner == *name)
                {
                    self.errors
                        .push(TypeError::new(format!("unknown type `{name}`")).with_pos(position));
                }
                let arity = self
                    .ctx
                    .variance_of(name)
                    .map(<[_]>::len)
                    .or_else(|| {
                        self.ctors
                            .values()
                            .find(|ctor| ctor.owner == *name)
                            .map(|ctor| ctor.type_params.len())
                    })
                    .or_else(|| {
                        primitive.then_some(usize::from(matches!(
                            name.as_str(),
                            names::CHANNEL | names::ITERATOR | names::GPU_BUFFER
                        )))
                    });
                if let Some(expected) = arity.filter(|expected| *expected != args.len()) {
                    self.errors.push(
                        TypeError::type_arguments("type", name, expected, args.len())
                            .with_pos(position),
                    );
                }
                for arg in args {
                    self.validate_type_argument(arg, position);
                }
            }
            Type::Fun { params, ret } => {
                for param in params {
                    self.validate_type_argument(param, position);
                }
                self.validate_type_argument(ret, position);
            }
            _ => {}
        }
    }

    #[inline(never)]
    pub(super) fn infer_method_call(
        &mut self,
        site: &Expr,
        parts: crate::methods::Parts<'_>,
        env: &TypeEnv,
    ) -> Type {
        let receiver = self.infer_expr(parts.target, env);
        let field = crate::methods::field_name(parts.method);
        if matches!(self.ctx.expose_settled(&receiver), Type::Var(_))
            && env.get(parts.method).is_some()
        {
            self.record_method_target(site, crate::methods::Target::Deferred(field.clone()));
            return self.infer_deferred_method(site, receiver, &field, &parts, env);
        }
        let known_field = match self.ctx.expose(&receiver) {
            Type::Record { fields, .. } => fields.contains_key(&field),
            Type::Con { name, args } => self
                .ctx
                .record_field(&name, &args, &field)
                .is_ok_and(|ty| ty.is_some()),
            Type::Var(_) => env.get(parts.method).is_none(),
            _ => false,
        };
        if known_field {
            self.record_method_target(site, crate::methods::Target::Field(field.clone()));
            return self.infer_field_call(&receiver, &field, &parts, env);
        }
        if env.get(parts.method).is_some() {
            self.record_method_target(site, crate::methods::Target::Function);
        }
        self.infer_ufcs_call(site, &receiver, &parts, env)
    }

    fn infer_deferred_method(
        &mut self,
        site: &Expr,
        receiver: Type,
        field: &str,
        parts: &crate::methods::Parts<'_>,
        env: &TypeEnv,
    ) -> Type {
        let Some(fallback) = env.applied(&mut self.ctx, parts.method) else {
            return self.ctx.fresh();
        };
        drop(
            self.instantiations
                .insert(std::ptr::from_ref(site).addr(), fallback.bindings.clone()),
        );
        let (count, position, written) = match parts.application {
            Some((args, position)) => {
                if let Some(position) = position {
                    self.application_tys.push((position, fallback.bindings));
                }
                let binder = self.current_fn_typarams.clone();
                let written = args
                    .iter()
                    .map(|arg| self.written_type_argument(arg, &binder, position))
                    .collect();
                (args.len().to_string(), position, written)
            }
            None => ("-".to_owned(), None, Vec::new()),
        };
        let arguments = parts
            .arguments
            .iter()
            .map(|arg| self.infer_expr(arg, env))
            .collect();
        let named = parts
            .named
            .iter()
            .map(|arg| Type::con(arg.name.clone(), vec![self.infer_expr(&arg.value, env)]))
            .collect();
        let result = self.ctx.fresh();
        let relation = Type::con(
            "$method-relation",
            vec![
                receiver,
                fallback.ty,
                Type::fun(arguments, result.clone()),
                Type::con(
                    "$obligations",
                    fallback
                        .obligations
                        .into_iter()
                        .map(|(name, ty)| Type::con(name, vec![ty]))
                        .collect(),
                ),
                Type::con("$binders", fallback.params),
                Type::con("$written", written),
                Type::con("$named", named),
                Type::con(
                    if env.is_builtin(parts.method) {
                        "$builtin"
                    } else {
                        "$source"
                    },
                    vec![],
                ),
            ],
        );
        let line = position.map_or(0, |position| position.line);
        let column = position.map_or(0, |position| position.column);
        let site_addr = std::ptr::from_ref(site).addr();
        self.builtin_uses.push((
            format!(
                "{}{count}:{line}:{column}:{site_addr}:{}:{field}:{}",
                crate::methods::OBLIGATION,
                self.site,
                parts.method
            ),
            relation,
        ));
        self.resolve_field_uses();
        result
    }

    fn infer_field_call(
        &mut self,
        receiver: &Type,
        field: &str,
        parts: &crate::methods::Parts<'_>,
        env: &TypeEnv,
    ) -> Type {
        if let Some((args, position)) = parts.application {
            self.errors.push(
                TypeError::type_arguments("function", field, 0, args.len()).with_pos(position),
            );
        }
        let ft = self.infer_record_field_type(crate::fields::Use::Call, receiver, field);
        let slots = self.open_slots(&ft);
        let args = self.ordered_arg_types(None, &ft, parts.arguments, parts.named, env);
        self.apply_named_fn(None, &ft, &args, &slots)
    }

    fn infer_ufcs_call(
        &mut self,
        site: &Expr,
        receiver: &Type,
        parts: &crate::methods::Parts<'_>,
        env: &TypeEnv,
    ) -> Type {
        let ft = match parts.application {
            Some((arguments, position)) => {
                let callee = Expr::Identifier(parts.method.to_owned());
                let (_, ty) = self.infer_type_application(&callee, arguments, position, env);
                if let Some(bindings) = self
                    .instantiations
                    .remove(&std::ptr::from_ref(&callee).addr())
                {
                    drop(
                        self.instantiations
                            .insert(std::ptr::from_ref(site).addr(), bindings),
                    );
                }
                ty
            }
            None => self.lookup_ident_at(parts.method, env, Some(site)),
        };
        let (positional, named) = (parts.arguments, parts.named);
        if self.refuse_argument_names(Some(parts.method), Some(receiver), positional, named, env) {
            return self.ctx.fresh();
        }
        let slots = self.open_slots(&ft);
        let tail = match self.ctx.expose(&ft) {
            Type::Fun { params, ret } => Type::fun(params.into_iter().skip(1).collect(), *ret),
            other => other,
        };
        let mut args = vec![receiver.clone()];
        args.extend(self.positional_arg_types(&tail, parts.arguments, env));
        let mut named: Vec<_> = parts.named.iter().collect();
        if let Some(parameters) = self.parameter_names(parts.method, env) {
            named.sort_by_key(|arg| parameters.iter().position(|name| name == &arg.name));
        }
        for na in named {
            args.push(self.infer_expr(&na.value, env));
        }
        self.apply_bound_fn(Some(parts.method), &ft, args, env, &slots)
    }

    /// Resolve call arguments to types, reordering named arguments to the
    /// declared parameter order when the callee is a known function
    /// ([CALL-ARGUMENTS]).
    #[inline]
    fn ordered_arg_types(
        &mut self,
        fname: Option<&str>,
        ft: &Type,
        arguments: &[Expr],
        named: &[NamedArgument],
        env: &TypeEnv,
    ) -> Vec<Type> {
        if named.is_empty() {
            return self.positional_arg_types(ft, arguments, env);
        }
        self.named_arg_types(fname, named, env)
    }

    #[inline(never)]
    fn named_arg_types(
        &mut self,
        fname: Option<&str>,
        named: &[NamedArgument],
        env: &TypeEnv,
    ) -> Vec<Type> {
        if let Some(pnames) = fname.and_then(|n| self.parameter_names(n, env)) {
            let mut out = Vec::new();
            for pn in &pnames {
                if let Some(na) = named.iter().find(|a| &a.name == pn) {
                    out.push(self.infer_expr(&na.value, env));
                }
            }
            if out.len() == named.len() {
                return out;
            }
        }
        let mut out = Vec::with_capacity(named.len());
        for arg in named {
            out.push(self.infer_expr(&arg.value, env));
        }
        out
    }

    /// Positional arguments, inferred in two passes: every argument that is
    /// not a lambda first — each linked to the parameter slot it fills — then
    /// each lambda, CHECKED against the parameter type those links have now
    /// pinned.
    ///
    /// A kernel's parameter types flow from the buffer and the seed
    /// [GPU-KERNEL-ELEM-TYPING] (docs/specs/runtime/0034-GPUComputation.md) because of
    /// this order. Inferring a lambda body before its parameter slot is known
    /// leaves bare arithmetic (`a + v`) with two unconstrained operands, which
    /// int-defaults for want of a numeric class — so
    /// `gpuFold(0.0, fn(a, v) => a + v)` over a float buffer was rejected with
    /// `cannot unify int with float` and every float kernel needed
    /// annotations.
    ///
    /// Pass one's links are best-effort: a genuine mismatch is reported once,
    /// by [`Self::apply_fn`], which re-checks every argument against its slot.
    #[inline(never)]
    fn positional_arg_types(&mut self, ft: &Type, arguments: &[Expr], env: &TypeEnv) -> Vec<Type> {
        let params = self.callee_params(ft, arguments.len());
        let Some(params) = params else {
            let mut out = Vec::with_capacity(arguments.len());
            for a in arguments {
                out.push(self.infer_expr(a, env));
            }
            return out;
        };
        let mut out: Vec<Option<Type>> = vec![None; arguments.len()];
        for ((slot, a), param) in out.iter_mut().zip(arguments).zip(&params) {
            if !matches!(a, Expr::Lambda { .. }) {
                *slot = Some(self.linked_arg(a, param, env));
            }
        }
        for ((slot, a), param) in out.iter_mut().zip(arguments).zip(&params) {
            if slot.is_none() {
                *slot = Some(self.infer_checked(a, param, env));
            }
        }
        out.into_iter().flatten().collect()
    }

    /// The callee's parameter types when it is a known function of matching
    /// arity, and any argument is a lambda whose body the parameter types can
    /// inform. Every other call keeps the plain left-to-right pass.
    fn callee_params(&mut self, ft: &Type, arity: usize) -> Option<Vec<Type>> {
        match self.ctx.expose(ft) {
            Type::Fun { params, .. } if params.len() == arity => Some(params),
            _ => None,
        }
    }

    /// An argument inferred and linked to the parameter slot it fills, so a
    /// later lambda argument sees what this one pinned. An `any` slot is left
    /// unlinked ([`Self::apply_named_fn`] keeps its variables open), and so is
    /// an argument that waits for its type ([`Self::argument_waits`]).
    fn linked_arg(&mut self, argument: &Expr, param: &Type, env: &TypeEnv) -> Type {
        let ty = self.infer_expr(argument, env);
        if !param.is_named(names::ANY) && !self.argument_waits(param, &ty) {
            drop(crate::unify::unify_assignable(&mut self.ctx, param, &ty));
        }
        ty
    }
}
