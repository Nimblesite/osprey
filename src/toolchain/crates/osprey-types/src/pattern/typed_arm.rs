//! Typed arms over a value whose type is known. `n: T` binds the value under
//! the type it already has, so `T` must be that type: nothing tests it at run
//! time, and a wrong one would read the value's bits as another type. A test
//! at run time exists only for an erased `any` ([`super::erased_type`]).

use crate::check::Checker;
use crate::convert::type_expr_to_type;
use crate::error::TypeError;
use crate::ty::{names, Type};
use crate::unify::unify;
use osprey_ast::TypeExpr;

impl Checker {
    /// The type `name` has in an arm `name: written` over a value of type
    /// `disc`. Where `written` takes every such value but says less, the name
    /// keeps the value's own type; every other annotation must be that type.
    pub(super) fn typed_arm(&mut self, name: &str, written: &TypeExpr, disc: &Type) -> Type {
        let written = type_expr_to_type(written, &self.current_fn_typarams);
        let value = self.ctx.expose(disc);
        if self.takes_whole(&written, &value) {
            return disc.clone();
        }
        if unify(&mut self.ctx, &written, disc).is_err() {
            let value = self.ctx.apply(disc);
            let at = self.pattern_arm.or(self.expr_position);
            self.errors.push(
                TypeError::new(format!(
                    "The arm `{name}: {written}` can never match, because the value has type `{value}`. Write `{name}: {value}`, or match on an `any` value to test its type."
                ))
                .with_pos(at),
            );
        }
        written
    }

    /// Whether `written` names every value of type `value`: `any`, the generic
    /// type without its arguments, or the one variant the union has.
    fn takes_whole(&self, written: &Type, value: &Type) -> bool {
        let (Type::Con { name, .. }, Type::Con { name: head, .. }) = (written, value) else {
            return written.is_named(names::ANY);
        };
        let only_variant = self
            .union_variants
            .get(head)
            .is_some_and(|variants| variants.len() == 1 && variants.contains(name));
        written.is_named(names::ANY) || only_variant || (name == head && self.is_family(written))
    }
}
