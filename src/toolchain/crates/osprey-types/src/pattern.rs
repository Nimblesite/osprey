//! Pattern inference and match exhaustiveness.
//!
//! Binding a constructor pattern unifies the discriminant with the
//! constructor's owner type, so the discriminant's type arguments flow into the
//! bound field types (`Success { value }` over `Result<int, E>` binds
//! `value : int`). Exhaustiveness is enforced only where the checker can decide
//! it with confidence — `bool` and known union/`Result` discriminants — and is
//! otherwise deferred to a catch-all, so it never reports a false positive.

use crate::check::Checker;
use crate::env::TypeEnv;
use crate::error::TypeError;
use crate::ty::{has_type_var, names, Scheme, Type};
use osprey_ast::{Expr, MatchArm, Pattern};
use std::collections::BTreeMap;

mod alternatives;
pub(crate) mod conditions;
mod constructors;
pub(crate) mod erased_type;
mod exhaustive;
mod joins;
mod structural;
#[cfg(test)]
mod tests_conditions;
#[cfg(test)]
mod tests_constructors;
#[cfg(test)]
mod tests_structural;
#[cfg(test)]
mod tests_typed;
mod typed_arm;
mod usefulness;

const ERASED_CATCH_ALL: &str = "A match over `any` can never cover every value. Add a `_` arm.";

fn is_result(t: &Type) -> bool {
    matches!(t, Type::Con { name, .. } if name == names::RESULT)
}

/// Whether `name` is one of the built-in `Result` variant constructors. A
/// user-declared variant may reuse these names (shadowing the builtin for
/// construction), but a pattern over a discriminant that *is* a `Result` always
/// means the built-in variant.
pub(crate) fn is_result_variant(name: &str) -> bool {
    name == names::SUCCESS || name == names::ERROR
}

/// An initial-uppercase identifier reads as a constructor/variant; a lower-case
/// one reads as an ordinary variable binding.
fn starts_uppercase(name: &str) -> bool {
    osprey_ast::is_constructor_name(name)
}

impl Checker {
    /// Whether the top-level match scrutinee is erased `any`. Nested erased
    /// slots at any depth are tracked per pattern node in `erased_patterns`.
    fn erasure(&mut self, disc: &Type) -> usefulness::Erasure {
        usefulness::Erasure {
            whole: self.ctx.expose(disc).is_named(names::ANY),
        }
    }

    #[inline(never)]
    pub(crate) fn infer_match(&mut self, value: &Expr, arms: &[MatchArm], env: &TypeEnv) -> Type {
        let found = self.infer_expr(value, env);
        let disc = self.condition_type(value, arms, found);
        if let Some(fallback) = self.plain_result_default(arms, &disc) {
            return self.infer_expr(fallback, env);
        }
        let carrier = self
            .value_carries_capability(value, env)
            .map(|(cap, _)| cap);
        let previous_patterns = std::mem::take(&mut self.result_patterns);
        let previous_erased = std::mem::take(&mut self.erased_patterns);
        let result = self.ctx.fresh();
        let bodies = arms
            .iter()
            .map(|arm| self.infer_arm_with_carrier(arm, &disc, carrier.as_deref(), env))
            .collect::<Vec<_>>();
        let result = self.match_result(result, bodies);
        let erasure = self.erasure(&disc);
        self.check_failure_coverage(arms, erasure);
        if arms
            .iter()
            .any(|arm| usefulness::nested(&arm.pattern, &self.erased_patterns))
        {
            self.check_nested_match(&disc, arms, erasure);
        } else {
            self.check_exhaustive(&disc, arms);
            self.check_redundant_arms(arms, &disc);
        }
        self.result_patterns = previous_patterns;
        self.erased_patterns = previous_erased;
        result
    }

    /// Infer one arm's body type after binding its pattern against the exact
    /// discriminant type.
    pub(crate) fn infer_arm(&mut self, arm: &MatchArm, disc: &Type, env: &TypeEnv) -> Type {
        self.infer_arm_with_carrier(arm, disc, None, env)
    }

    fn infer_arm_with_carrier(
        &mut self,
        arm: &MatchArm,
        disc: &Type,
        carrier: Option<&str>,
        env: &TypeEnv,
    ) -> Type {
        let mut local = env.child();
        self.reject_rebound_names(&arm.pattern);
        let position = match &arm.body {
            Expr::Block { position, .. } => *position,
            _ => None,
        };
        let previous_arm = std::mem::replace(&mut self.pattern_arm, position);
        self.bind_pattern(&arm.pattern, disc, &mut local);
        self.pattern_arm = previous_arm;
        self.propagate_pattern_carriers(&arm.pattern, carrier, &mut local);
        self.record_arm_binders(arm, &local);
        self.infer_expr(&arm.body, &local)
    }

    /// A name binds once per arm: `Node(x, x)` has no one value for `x`
    /// ([PATTERN-NESTED]).
    /// A row repeating a field has its own diagnostic ([TYPE-ROW]).
    fn reject_rebound_names(&mut self, pattern: &Pattern) {
        if let Pattern::Structural { fields, .. } = pattern {
            let mut fields_seen = std::collections::BTreeSet::new();
            if !fields.iter().all(|(field, _)| fields_seen.insert(field)) {
                return;
            }
        }
        let names = pattern_binders_where(pattern, &|name| name != "_" && !starts_uppercase(name));
        let mut seen = std::collections::BTreeSet::new();
        for name in names {
            if !seen.insert(name.clone()) {
                self.errors.push(TypeError::new(format!(
                    "`{name}` is bound twice in one pattern; name each slot once"
                )));
            }
        }
    }

    /// Publish each binder of a source arm under the arm's position, which its
    /// body block carries; a desugared arm has none and binds nothing a reader
    /// wrote. Implements [LSP-HOVER-BINDERS].
    fn record_arm_binders(&mut self, arm: &MatchArm, local: &TypeEnv) {
        let Expr::Block {
            position: Some(at), ..
        } = &arm.body
        else {
            return;
        };
        let names = pattern_binders_where(&arm.pattern, &|name| !self.names_variant(name));
        for name in names {
            if let Some(scheme) = local.get(&name) {
                self.binder_tys.record(*at, &name, &scheme.ty);
            }
        }
    }

    fn bind_pattern(&mut self, pattern: &Pattern, disc: &Type, local: &mut TypeEnv) {
        if self.ctx.expose(disc).is_named(names::ANY) {
            let _ = self
                .erased_patterns
                .insert(std::ptr::from_ref(pattern).addr());
        }
        if self.reject_reading_erased(pattern, disc, local) {
            return;
        }
        match pattern {
            Pattern::Wildcard => {}
            Pattern::Binding(name) => self.bind_binding(name, disc, local),
            Pattern::Literal(expr) => {
                let lt = self.infer_expr(expr, local);
                self.push_unify(disc, &lt);
            }
            Pattern::TypeAnnotated { name, ty } => {
                let bound = self.typed_arm(name, ty, disc);
                local.insert(name.clone(), Scheme::mono(bound));
            }
            Pattern::Structural { fields, open } => {
                self.bind_structural(fields, *open, disc, local);
            }
            Pattern::Constructor {
                name,
                fields,
                sub_patterns,
            } => self.bind_constructor(name, fields, sub_patterns, disc, local),
            Pattern::List { elements, rest } => {
                self.bind_list_pattern(elements, rest.as_deref(), disc, local);
            }
            Pattern::Or(alternatives) => self.bind_alternatives(alternatives, disc, local),
        }
        if matches!(pattern, Pattern::Binding(name) | Pattern::Constructor { name, .. } if is_result_variant(name))
            && is_result(&self.ctx.expose(disc))
        {
            let _ = self
                .result_patterns
                .insert(std::ptr::from_ref(pattern).addr());
        }
    }

    /// A pattern that READS an erased `any` needs a runtime test. A structural
    /// arm carries a row test; a literal or type-annotated arm compares the
    /// value's type tag ([TYPE-ANY-REIFIED]). A list, variant or constructor
    /// arm carries neither and is rejected: annotate the type and match the
    /// typed binder. `Success`/`Error` stay legal: auto-wrap binds the erased
    /// value whole and reads nothing through it.
    fn reject_reading_erased(
        &mut self,
        pattern: &Pattern,
        disc: &Type,
        local: &mut TypeEnv,
    ) -> bool {
        if !self.ctx.expose(disc).is_named(names::ANY) {
            return false;
        }
        if let Some(tested) = self.arm_tested(pattern) {
            return self.bind_checked_arm(pattern, tested, local);
        }
        let offending = match pattern {
            Pattern::List { .. } => "A list pattern",
            Pattern::Constructor {
                name,
                fields,
                sub_patterns,
            } if fields.is_empty() && sub_patterns.is_empty() && self.names_variant(name) => {
                "A variant pattern"
            }
            Pattern::Constructor { name, .. } if !is_result_variant(name) => {
                "A constructor pattern"
            }
            Pattern::Binding(name) if self.names_variant(name) => "A variant pattern",
            _ => return false,
        };
        // Bind the pattern's names as `any` so one mistake does not cascade
        // into unknown-identifier noise in the arm body.
        for binder in pattern_binder_names(pattern) {
            local.insert(binder, Scheme::mono(Type::any()));
        }
        self.errors.push(TypeError::new(format!(
            "{offending} cannot match an `any` value, because `any` hides its type. Bind it with its type, as in `x: T`, then match `x`."
        )));
        true
    }

    /// Bind a checked arm's name at the type its tag test proves; an arm
    /// whose type no tag names is an error. A family arm proves no type
    /// arguments, so its name stays `any` ([TYPE-ANY-FAMILY]).
    fn bind_checked_arm(&mut self, pattern: &Pattern, tested: Type, local: &mut TypeEnv) -> bool {
        let family = self.is_family(&tested);
        if let Some(reason) = self.untestable(&tested).filter(|_| !family) {
            self.errors.push(TypeError::new(reason));
        }
        if let Pattern::TypeAnnotated { name, ty } = pattern {
            if let Some(at) = ty.position.filter(|_| has_type_var(&tested)) {
                self.arm_tys
                    .push(((self.current_fn.clone(), at), tested.clone()));
            }
            let bound = if family { Type::any() } else { tested };
            local.insert(name.clone(), Scheme::mono(bound));
        }
        true
    }

    /// Bind a structural row pattern ([PATTERN-STRUCTURAL]) or its positional
    /// tuple spelling ([PATTERN-TUPLE]). Over a concrete record the row is
    /// checked here — a closed pattern names the exact row, an open one a
    /// subset — and each binder takes its declared field type. Over `any`
    /// every binder is itself `any`: the row is unknown until run time, so a
    /// fresh-variable binder would let the body read the field at any type it
    /// pleased — recovery by pattern, the hole [TYPE-ANY] deletes.
    /// A structural pattern reads every field it names, so an opaque record
    /// outside its module is rejected at the first one ([MODULES-OPAQUE-TYPES]).
    fn hidden_row(&self, scrutinee: &Type, fields: &[(String, String)]) -> Option<TypeError> {
        fields
            .iter()
            .find_map(|(field, _)| self.hidden_field(scrutinee, field, &self.site))
    }
}

/// Every name a pattern would bind — the cascade-avoidance binding set for a
/// rejected arm over an erased scrutinee.
pub(crate) fn pattern_binder_names(pattern: &Pattern) -> Vec<String> {
    pattern_binders_where(pattern, &|_| true)
}

/// Bare constructor spellings select a variant rather than binding a value.
pub(crate) fn pattern_binders_where(
    pattern: &Pattern,
    binding: &impl Fn(&str) -> bool,
) -> Vec<String> {
    match pattern {
        Pattern::TypeAnnotated { name, .. } => vec![name.clone()],
        Pattern::Binding(name) => binding(name).then(|| name.clone()).into_iter().collect(),
        Pattern::Constructor {
            fields,
            sub_patterns,
            ..
        } => fields
            .iter()
            .filter(|_| sub_patterns.is_empty())
            .cloned()
            .chain(
                sub_patterns
                    .iter()
                    .flat_map(|pattern| pattern_binders_where(pattern, binding)),
            )
            .collect(),
        Pattern::List { elements, rest } => elements
            .iter()
            .flat_map(|pattern| pattern_binders_where(pattern, binding))
            .chain(osprey_ast::tail_binder(rest.as_deref()).map(str::to_owned))
            .collect(),
        Pattern::Structural { fields, .. } => fields
            .iter()
            .flat_map(|(_, slot)| pattern_binders_where(slot, binding))
            .collect(),
        // Every alternative binds the same names ([PATTERN-OR-BINDINGS]).
        Pattern::Or(alternatives) => alternatives
            .first()
            .map_or_default(|first| pattern_binders_where(first, binding)),
        Pattern::Wildcard | Pattern::Literal(_) => Vec::new(),
    }
}

/// The type a variant pattern ties its discriminant to: the owning record with
/// the constructor's declared fields, or the owning union.
fn ctor_owner_ty(
    owner: String,
    args: Vec<Type>,
    fields: BTreeMap<String, Type>,
    is_record: bool,
) -> Type {
    if is_record {
        Type::Record {
            name: owner,
            fields,
        }
    } else {
        Type::con(owner, args)
    }
}
