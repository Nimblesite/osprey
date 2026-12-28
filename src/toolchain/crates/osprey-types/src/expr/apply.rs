//! Applying a function type to checked arguments, GPU fusion, pipes and
//! indexing.
use super::constrained_builtin;
use super::res_math_like;
use crate::check::Checker;
use crate::env::TypeEnv;
use crate::error::TypeError;
use crate::numeric::Numeric;
use crate::ty::names;
use crate::ty::Type;
use crate::unify::unify;
use osprey_ast::Expr;

impl Checker {
    #[inline]
    pub(super) fn infer_checked(&mut self, argument: &Expr, param: &Type, env: &TypeEnv) -> Type {
        match argument {
            Expr::Lambda {
                parameters,
                return_type,
                body,
                position,
            } => {
                let expected = self.ctx.expose(param);
                self.infer_lambda_of(
                    parameters,
                    return_type.as_ref(),
                    body,
                    *position,
                    env,
                    Some(&expected),
                )
            }
            other => self.infer_expr(other, env),
        }
    }

    fn apply_fn(&mut self, ft: &Type, args: &[Type], defer_any_binding: bool) -> Type {
        match self.ctx.expose(ft) {
            Type::Fun { params, ret } => {
                if params.len() != args.len() {
                    self.errors.push(
                        TypeError::arity(params.len(), args.len()).with_pos(self.expr_position),
                    );
                    return *ret;
                }
                for (p, a) in params.iter().zip(args) {
                    if !self.absorbed_by_any(p, a, defer_any_binding) {
                        self.push_assign(p, a);
                    }
                }
                *ret
            }
            ft @ Type::Var(_) => {
                let ret = self.ctx.fresh();
                let f = Type::fun(args.to_vec(), ret.clone());
                drop(unify(&mut self.ctx, &ft, &f));
                ret
            }
            other => {
                let other = self.ctx.displayed(&other);
                self.errors.push(
                    TypeError::new(format!(
                        "`{other}`{} Call a function, or drop the call's arguments.",
                        crate::error::NOT_CALLABLE
                    ))
                    .with_pos(self.expr_position),
                );
                self.ctx.fresh()
            }
        }
    }

    /// Whether passing `argument` to an `any` parameter would only DESTROY
    /// information, so the assignment is skipped.
    ///
    /// `any` unifies with every type ([TYPE-ANY]), so assigning a resolved
    /// argument to it already learns nothing. Assigning an unresolved VARIABLE
    /// to it learns nothing either — and costs the variable, because unify
    /// binds a variable before it reaches the `any` wildcard arm. That is how
    /// `expect(add(1, 1), 2)` erased the pending overload of
    /// `fn add(a, b) = a + b`: the site's open result became `any`, so
    /// settling it later could no longer select the integer overload and its
    /// Arith obligation. A constrained built-in defers the
    /// same way for the same reason, by name.
    fn absorbed_by_any(&mut self, param: &Type, argument: &Type, deferred: bool) -> bool {
        param.is_named(names::ANY)
            && (deferred || matches!(self.ctx.expose(argument), Type::Var(_)))
    }

    pub(crate) fn apply_named_fn(
        &mut self,
        name: Option<&str>,
        ft: &Type,
        args: &[Type],
        slots: &Type,
    ) -> Type {
        let constrained_builtin = name.is_some_and(constrained_builtin);
        if let (Some(name), Some(receiver)) = (name, args.first())
            && constrained_builtin
        {
            let name = self.here_use(name);
            self.builtin_uses.push((name, receiver.clone()));
        }
        self.constrain_named_comparison(name, args);
        self.constrain_structural_equals(name, args);
        self.constrain_assertion(name, args);
        if self.min_max_arity(name, args.len()) || self.mixed_min_max(name, args) {
            return self.ctx.fresh();
        }
        let fused = self.fuse_gpu_source(name, ft, args);
        // Preserve unresolved argument variables until the surrounding expression
        // can refine them; the recorded constraint validates the final type.
        let result = self.apply_fn(fused.as_ref().unwrap_or(ft), args, constrained_builtin);
        self.refuse_wrapped(name, slots, args);
        result
    }

    /// [BUILTIN-MIN-MAX-TYPE] The builtin `min` or `max` given a named argument
    /// (Python's `key=` or `default=`): it takes two plain values, so name the
    /// argument and the two-argument form. `true` once reported.
    pub(super) fn min_max_named(
        &mut self,
        name: Option<&str>,
        named: &[osprey_ast::NamedArgument],
        env: &TypeEnv,
    ) -> bool {
        let (Some(op @ ("min" | "max")), Some(first)) = (name, named.first()) else {
            return false;
        };
        if !env.is_builtin(op) {
            return false;
        }
        self.errors.push(
            TypeError::new(format!(
                "`{op}` takes no named arguments, but this call passes `{}=`. Write `{op}(a, b)` with two values of one numeric type.",
                first.name
            ))
            .with_pos(self.expr_position),
        );
        true
    }

    /// [BUILTIN-MIN-MAX-TYPE] The builtin `min` or `max` called with other than
    /// two values: name the two-argument form and how to compare more, in
    /// every flavor (Python's one-iterable and three-value forms included).
    /// `true` once reported.
    fn min_max_arity(&mut self, name: Option<&str>, count: usize) -> bool {
        let Some(op @ ("min" | "max")) = name.filter(|_| count != 2) else {
            return false;
        };
        let passes = if count == 1 {
            "1 value".to_owned()
        } else {
            format!("{count}")
        };
        self.errors.push(
            TypeError::new(format!(
                "`{op}` compares exactly two values, but this call passes {passes}. Write `{op}(a, b)`, and nest calls to compare more: `{op}(a, {op}(b, c))`."
            ))
            .with_pos(self.expr_position),
        );
        true
    }

    /// [BUILTIN-MIN-MAX-TYPE] The builtin `min` or `max` given two different
    /// numeric types: report it naming the function and both types, rather
    /// than the generic mismatch. Anything else (a variable, `never`, a
    /// non-numeric type) takes the ordinary path. `true` once reported.
    fn mixed_min_max(&mut self, name: Option<&str>, args: &[Type]) -> bool {
        let (Some(op @ ("min" | "max")), [left, right]) = (name, args) else {
            return false;
        };
        let (left, right) = (self.ctx.displayed(left), self.ctx.displayed(right));
        let (Some(l), Some(r)) = (Numeric::of_type(&left), Numeric::of_type(&right)) else {
            return false;
        };
        if l == r {
            return false;
        }
        self.errors.push(
            TypeError::new(format!(
                "`{op}` needs two values of one numeric type: got `{left}` and `{right}`. Convert one argument so both have the same type."
            ))
            .with_pos(self.expr_position),
        );
        true
    }

    /// `toGpu` is written over `List<t>`, but an iterator pipeline is an
    /// equally valid source — it fuses straight into the dense buffer with no
    /// list in between [GPU-BUFFER-FUSE]. Retarget the parameter's container
    /// to `Iterator` when the argument is one, reusing the *same* element type
    /// so the `GpuBuffer<t>` return stays linked to it. `None` leaves the
    /// declared scheme untouched.
    fn fuse_gpu_source(&mut self, name: Option<&str>, ft: &Type, args: &[Type]) -> Option<Type> {
        if name != Some("toGpu") {
            return None;
        }
        let Type::Fun { params, ret } = self.ctx.expose(ft) else {
            return None;
        };
        let [Type::Con {
            name: con,
            args: elem,
        }] = params.as_slice()
        else {
            return None;
        };
        if con != names::LIST || !self.is_iterator(args.first()?) {
            return None;
        }
        Some(Type::fun(
            vec![Type::con(names::ITERATOR, elem.clone())],
            (*ret).clone(),
        ))
    }

    /// Whether an argument has already resolved to an `Iterator<_>`.
    fn is_iterator(&mut self, ty: &Type) -> bool {
        matches!(self.ctx.apply(ty), Type::Con { name, .. } if name == names::ITERATOR)
    }

    /// `target[index]`. A target no use has typed yet keeps the read as a
    /// relation, so a parameter indexed in a generic helper takes its
    /// container's own result at each call. Implements [BUILTIN-LIST-GET].
    #[inline(never)]
    pub(super) fn infer_index(&mut self, target: &Expr, index: &Expr, env: &TypeEnv) -> Type {
        let tt = self.infer_expr(target, env);
        let it = self.infer_expr(index, env);
        if self.reject_erased_operand("index", &tt) {
            return self.ctx.fresh();
        }
        self.index_result(&tt, &it).unwrap_or_else(|| {
            let result = self.ctx.fresh();
            self.builtin_uses.push((
                crate::fields::INDEX_OBLIGATION.to_owned(),
                Type::fun(vec![tt, it], result.clone()),
            ));
            result
        })
    }

    /// What indexing `target` by `index` returns; `None` while the target is
    /// still unknown.
    pub(crate) fn index_result(&mut self, target: &Type, index: &Type) -> Option<Type> {
        match self.ctx.expose(target) {
            Type::Var(_) => None,
            Type::Con { name, args } if name == names::LIST && !args.is_empty() => {
                self.push_assign(&Type::int(), index);
                let elem = args.first().cloned().unwrap_or_else(|| self.ctx.fresh());
                Some(crate::builtins::list_read(elem))
            }
            Type::Con { name, args } if name == names::MAP && args.len() == 2 => {
                if let Some(key) = args.first() {
                    self.push_assign(key, index);
                }
                let value = args.get(1).cloned().unwrap_or_else(|| self.ctx.fresh());
                Some(res_math_like(value))
            }
            t if t.is_named(names::STRING) => {
                self.push_assign(&Type::int(), index);
                Some(res_math_like(Type::string()))
            }
            _ => Some(res_math_like(self.ctx.fresh())),
        }
    }
}
