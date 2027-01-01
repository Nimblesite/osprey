//! A value whose type a later relation decides, given to a slot of its own type.
//!
//! In `fn answered(j) = spelled(j.prompt)` nothing says yet what `j.prompt` is,
//! and `spelled` takes a `List<any>`. Taking the slot's type for the field
//! would claim that the record holds boxes, and refuse every record that holds
//! a `List<int>`. The slot is written, so whatever the field turns out to be is
//! converted there ([TYPE-ANY-INSIDE]). The assignment therefore waits, as the
//! relation `(open, value) -> slot`, and travels with the scheme to each call.

use crate::builtin_constraints::located_name;
use crate::check::Checker;
use crate::ty::{names, Type};
use std::collections::BTreeSet;

/// The relation of an assignment that waits: `(open, value) -> slot`.
pub(crate) const OBLIGATION: &str = "$slot";

pub(crate) fn is_slot_use(name: &str) -> bool {
    name.strip_prefix(OBLIGATION)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(" @"))
}

impl Checker {
    /// Assign `value` to `slot` later if its type is not known yet; `false`
    /// leaves the assignment to the caller.
    pub(crate) fn assigned_late(&mut self, slot: &Type, value: &Type) -> bool {
        let waits = self.waits(slot, value);
        if waits {
            self.assign_late(slot, value);
        }
        waits
    }

    /// Whether assigning `value` to `slot` waits until `value` is known. That
    /// is only for a slot written in full: a type parameter in it is decided by
    /// the values it is given, and converts none of them.
    fn waits(&mut self, slot: &Type, value: &Type) -> bool {
        holds_any_inside(slot)
            && !crate::ty::any_type_var(slot, &mut |_| true)
            && self.awaited(value).is_some()
    }

    /// Whether matching `slot` with an argument now would decide a type that a
    /// pending relation still has to.
    pub(crate) fn argument_waits(&mut self, slot: &Type, argument: &Type) -> bool {
        self.waits(slot, argument) || !self.waiting_parameters(slot, argument).is_empty()
    }

    /// `callback` as `slot` finds it: where it takes an `any` and `slot` gives
    /// it what a relation will decide, it takes that type. An `any` says
    /// nothing about the value it is given, and must not decide it. Nor does a
    /// `List<any>`, which may be given any list.
    pub(crate) fn callback_taking(&mut self, slot: &Type, callback: &Type) -> Option<Type> {
        let waiting = self.waiting_parameters(slot, callback);
        if waiting.is_empty() {
            return None;
        }
        let Type::Fun { mut params, ret } = self.ctx.expose(callback) else {
            return None;
        };
        for (taken, given) in params.iter_mut().zip(waiting) {
            if let Some(given) = given {
                self.assign_late(taken, &given);
                *taken = given;
            }
        }
        Some(Type::fun(params, *ret))
    }

    /// What `slot` gives each parameter of `callback`, where that is waiting
    /// and the parameter is an `any` or holds one. Empty when none is.
    fn waiting_parameters(&mut self, slot: &Type, callback: &Type) -> Vec<Option<Type>> {
        let (Type::Fun { params: given, .. }, Type::Fun { params: taken, .. }) =
            (self.ctx.prune(slot), self.ctx.prune(callback))
        else {
            return Vec::new();
        };
        let waiting: Vec<_> = given
            .into_iter()
            .zip(&taken)
            .map(|(given, taken)| Some(given).filter(|given| self.taken_late(taken, given)))
            .collect();
        if waiting.iter().all(Option::is_none) {
            return Vec::new();
        }
        waiting
    }

    /// Whether a parameter `taken` waits for the type it is `given`.
    fn taken_late(&mut self, taken: &Type, given: &Type) -> bool {
        let taken = self.ctx.prune(taken);
        if taken.is_named(names::ANY) {
            return self.awaited(given).is_some();
        }
        self.waits(&taken, given)
    }

    /// Queue the relation `(open, value) -> slot`, where `open` is what `value`
    /// waits for.
    fn assign_late(&mut self, slot: &Type, value: &Type) {
        let open = self.awaited(value).unwrap_or_else(|| value.clone());
        self.builtin_uses.push((
            located_name(OBLIGATION, self.expr_position),
            Type::fun(vec![open, value.clone()], slot.clone()),
        ));
    }

    /// A variable of `value` that a pending relation has in its result.
    fn awaited(&mut self, value: &Type) -> Option<Type> {
        self.index_pending_fields();
        if !self.has_pending_fields() {
            return None;
        }
        let mut open = BTreeSet::new();
        self.ctx.free_vars(value, &mut open);
        open.retain(|id| self.ctx.literal_default(*id).is_none());
        (!open.is_empty())
            .then(|| self.find_awaited_var(&open))
            .flatten()
    }

    fn find_awaited_var(&self, open: &BTreeSet<crate::VarId>) -> Option<Type> {
        let wanted = |id| open.contains(&id);
        self.pending_field_indices().into_iter().find_map(|index| {
            let (_, relation) = self.builtin_uses.get(index)?;
            let mut decided = BTreeSet::new();
            self.ctx
                .free_vars_where(outcome(relation), &wanted, &mut decided);
            decided.first().copied().map(Type::Var)
        })
    }

    /// Make a waiting assignment once what it waits for is known, unless
    /// `value` waits for something else as well.
    pub(crate) fn resolve_slot_use(&mut self, relation: &Type) -> bool {
        let Some((value, slot)) = waiting(relation) else {
            return false;
        };
        self.push_assign(slot, value);
        true
    }

    /// Give a value that nothing in the program decided the type of its slot.
    /// Its record may still be guessed ([`Self::default_untracked_receivers`]).
    pub(crate) fn settle_late_slots(&mut self) {
        self.default_untracked_receivers();
        let late: Vec<_> = self
            .builtin_uses
            .extract_if(.., |(name, _)| is_slot_use(name))
            .collect();
        self.reset_field_index();
        for (_, relation) in late {
            if let Some((value, slot)) = waiting(&relation) {
                self.assign_now(slot, value);
            }
        }
        self.resolve_field_uses();
    }
}

/// The value and the slot of a waiting assignment.
fn waiting(relation: &Type) -> Option<(&Type, &Type)> {
    let Type::Fun { params, ret } = relation else {
        return None;
    };
    Some((params.last()?, ret))
}

/// What a relation decides: the result of a field or index read, or of the
/// call a method relation holds.
fn outcome(relation: &Type) -> &Type {
    match relation {
        Type::Fun { ret, .. } => ret,
        Type::Con { args, .. } => args.get(2).map_or(relation, outcome),
        _ => relation,
    }
}

/// Whether an `any` stands inside `ty`.
fn holds_any_inside(ty: &Type) -> bool {
    let held = |ty: &Type| ty.is_named(names::ANY) || holds_any_inside(ty);
    match ty {
        Type::Con { args, .. } | Type::Union { variants: args, .. } => args.iter().any(held),
        Type::Fun { params, ret } => params.iter().any(held) || held(ret),
        Type::Record { fields, .. } => fields.values().any(held),
        Type::Var(_) => false,
    }
}

/// Whether a function stands anywhere in `ty`.
pub(crate) fn holds_function(ty: &Type) -> bool {
    match ty {
        Type::Con { args, .. } | Type::Union { variants: args, .. } => {
            args.iter().any(holds_function)
        }
        Type::Record { fields, .. } => fields.values().any(holds_function),
        Type::Fun { .. } => true,
        Type::Var(_) => false,
    }
}
