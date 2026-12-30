//! Type checking: bindings.
use super::{
    annotation_name, names, unify_assignable, BTreeSet, Checker, Discard, Expr, Position, Scheme,
    Type, TypeEnv, TypeError, TypeExpr, VarId, DISCARD_BINDING,
};

impl Checker {
    pub(super) fn check_let(
        &mut self,
        name: &str,
        mutable: bool,
        ty: Option<&TypeExpr>,
        value: &Expr,
        env: &mut TypeEnv,
        pos: Option<Position>,
    ) {
        let value_ty = self.infer_expr(value, env);
        if name == DISCARD_BINDING {
            // `let _ = e` answers to the bare-statement rule: an ordinary value
            // passes, a `Result` is refused because `_` cannot consent to losing
            // its error channel. Implements [BLOCK-DISCARD], [ERROR-RESULT-DISCARD].
            self.discards.push(Discard {
                ty: value_ty.clone(),
                position: pos,
                explicit: true,
            });
        }
        let carried = self.note_binding(name, value, mutable, env, pos);
        let c_callee = self.c_callee_target(value, env);
        let binding_ty = if let Some(te) = ty {
            let binder = self.current_fn_typarams.clone();
            let annotated = self.annotation_type(te, &binder, te.position.or(pos));
            self.unify_or_err(&annotated, &value_ty, &binding_label(name), pos);
            annotated
        } else {
            value_ty.clone()
        };
        // Publish the binding's inferred type for editor hover, keyed by source
        // position (resolved against the final substitution in `infer_program`).
        // Implements [LSP-HOVER-VARIABLES]
        if let Some(p) = pos {
            self.let_tys.push((
                (self.current_fn.clone(), p),
                name.to_owned(),
                binding_ty.clone(),
            ));
        }
        if self.current_fn.is_none() {
            let key = pos.map(|p| (p.line, p.column));
            self.top_level_let_tys
                .push(((name.to_owned(), key), binding_ty.clone()));
        }
        let scheme = if mutable {
            Scheme::mono(self.ctx.apply(&binding_ty))
        } else {
            self.let_scheme(value, env, &binding_ty)
        };
        drop(
            self.scheme_obligations
                .insert(format!("let {pos:?} {name}"), scheme.obligations.clone()),
        );
        if mutable {
            env.insert_mutable(name, scheme);
        } else {
            env.insert(name, scheme);
        }
        if let Some(capability) = carried {
            env.set_carrier(name, capability);
        }
        if let Some(target) = c_callee {
            env.set_c_callee(name, target);
        }
    }

    /// The scheme of an immutable binding. A `mut` never reaches here: what its
    /// uses store and read is one cell, so quantifying its type would let a list
    /// filled with strings be read as ints ([TYPE-BINDING-MUT]).
    ///
    /// A let-bound value carries obligations exactly as a named function
    /// does: quantifying a variable that still holds a pending arithmetic
    /// overload would hand every use its own fresh copy, so nothing could
    /// inform the choice and `let join = |a, b| => a + b` used only on
    /// strings defaulted to the CHECKED INTEGER overload — `join("a", "b")`
    /// printed `Success(<pointer>)` instead of `ab`
    /// ([`Checker::deferred_arith`]).
    fn let_scheme(&mut self, value: &Expr, env: &TypeEnv, binding_ty: &Type) -> Scheme {
        let mut scheme = self.generalize_with_obligations(env, binding_ty);
        let mut pinned = self.stateful_handle_vars(binding_ty);
        if let Expr::Call { function, .. } = value
            && let Expr::Identifier(callee) = function.as_ref()
            && self.handler_factories.contains(callee)
        {
            self.ctx.free_vars(binding_ty, &mut pinned);
        }
        scheme.vars.retain(|v| !pinned.contains(v));
        let owner = std::ptr::from_ref(named_function(value)).addr();
        self.let_vars
            .extend(scheme.vars.iter().map(|var| (*var, owner)));
        scheme
    }

    /// Every type variable sitting inside a STATEFUL HANDLE VALUE in `ty` — the
    /// ML value restriction, narrowed to the two constructors that need it.
    ///
    /// A `let` generalizes, so quantifying such a variable hands every USE of
    /// the one handle its own copy, and nothing ties them together:
    ///
    /// ```text
    /// let ch = Channel(1)
    /// send(ch, "text")
    /// print("${recv(ch) + 1}")   // accepted; printed a raw pointer as an int
    /// ```
    ///
    /// A channel's element type is fixed at run time by what was sent, and a
    /// fiber's by the thunk that produced it; neither is a fresh value per use
    /// the way an immutable `List<t>` is. The same hole is why a
    /// `Channel<List<List<int>>>` was received back as `List<int>` and every
    /// nested read answered its fallback.
    /// Implements [CONCURRENCY-CHANNEL] and [CONCURRENCY-SPAWN-AWAIT].
    pub(super) fn stateful_handle_vars(&mut self, ty: &Type) -> BTreeSet<VarId> {
        let mut pinned = BTreeSet::new();
        let applied = self.ctx.apply(ty);
        self.collect_handle_vars(&applied, &mut pinned);
        pinned
    }

    pub(super) fn collect_handle_vars(&mut self, ty: &Type, out: &mut BTreeSet<VarId>) {
        match ty {
            Type::Con { name, args } if name == names::CHANNEL || name == names::FIBER => {
                for arg in args {
                    self.ctx.free_vars(arg, out);
                }
            }
            Type::Con { args, .. } => {
                for arg in args {
                    self.collect_handle_vars(arg, out);
                }
            }
            // NOT into a function. A function's type variables are instantiated
            // fresh at every call, so a factory or helper that merely mentions a
            // handle — `let make = |n| => Channel(n)`, or a generic drain
            // helper — hands each call its own and stays soundly polymorphic.
            // Pinning those would reject safe code to fix an unsafe case that
            // only arises when one handle VALUE is shared between uses.
            Type::Record { fields, .. } => {
                for field in fields.values() {
                    self.collect_handle_vars(field, out);
                }
            }
            _ => {}
        }
    }

    /// Unify `expected` against `actual`, recording a positioned error prefixed
    /// with `label` (e.g. `` "In the binding `x`" ``) when they don't match.
    pub(super) fn unify_or_err(
        &mut self,
        expected: &Type,
        actual: &Type,
        label: &str,
        pos: Option<Position>,
    ) {
        if self.assigned_late(expected, actual) {
            return;
        }
        if let Err(e) = unify_assignable(&mut self.ctx, expected, actual) {
            self.record_err(TypeError::new(in_context(label, &e.message)), pos);
        }
    }

    pub(super) fn check_assignment(
        &mut self,
        name: &str,
        value: &Expr,
        env: &mut TypeEnv,
        pos: Option<Position>,
    ) {
        let value_ty = self.infer_expr(value, env);
        self.note_assignment(name, value, env, pos);
        match env.get(name).cloned() {
            Some(scheme) => {
                if !env.is_mutable(name) {
                    self.record_err(
                        TypeError::new(format!("`{name}` is immutable, so it cannot be assigned. Declare it as mutable (`mut`), or bind a new name instead.")),
                        pos,
                    );
                } else if self.resume_ctx.is_empty() && !self.source_contracts_validated {
                    // Handler arms are the language's mutation boundary. The
                    // resume context is present only while an arm body is
                    // being checked and is deliberately cleared across lambda
                    // boundaries, matching where handler-owned state may be
                    // changed at runtime.
                    self.record_err(
                        TypeError::new(format!(
                            "`{name}` can change only inside an effect handler arm. Bind a new name instead, or move the change into a handler arm."
                        )),
                        pos,
                    );
                }
                let existing = crate::env::instantiate(&mut self.ctx, &scheme);
                self.unify_or_err(
                    &existing,
                    &value_ty,
                    &format!("In the assignment to `{name}`"),
                    pos,
                );
            }
            None => self.record_err(
                TypeError::new(format!("assignment to undeclared `{name}`")),
                pos,
            ),
        }
    }
}
pub(super) fn returns_expansive_handler_value(body: &Expr) -> bool {
    match body {
        Expr::Block {
            value: Some(value), ..
        } => returned_handler_branch(value),
        _ => false,
    }
}
pub(super) fn returned_handler_branch(value: &Expr) -> bool {
    match value {
        Expr::Lambda { body, .. } => matches!(body.as_ref(), Expr::Handler { .. }),
        Expr::Match { arms, .. } => arms.iter().any(|arm| returned_handler_branch(&arm.body)),
        Expr::Block {
            value: Some(value), ..
        } => returned_handler_branch(value),
        _ => false,
    }
}

/// How a message names the binding `name`: not at all when a frontend made it,
/// which its `#` tells, since no source spells that.
fn binding_label(name: &str) -> String {
    if name.contains('#') {
        return String::new();
    }
    format!("In the binding `{}`", annotation_name(name))
}

/// `message` as a clause of `context` ("In the body of `f`"): its opening
/// capital lowered so the two read as one sentence.
fn in_context(context: &str, message: &str) -> String {
    if context.is_empty() {
        return message.to_owned();
    }
    let mut chars = message.chars();
    let lowered = match chars.next() {
        Some(first) if chars.next().is_some_and(|c| c.is_lowercase() || c == ' ') => first
            .to_lowercase()
            .chain(message.chars().skip(1))
            .collect(),
        _ => message.to_owned(),
    };
    format!("{context}, {lowered}")
}

/// The function that a binding's value names or, in `picked()`, comes from.
fn named_function(value: &Expr) -> &Expr {
    match value {
        Expr::Call { function, .. } => named_function(function),
        _ => value,
    }
}
