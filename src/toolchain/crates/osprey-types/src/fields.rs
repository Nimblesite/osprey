//! Field constraints carried through ordinary HM schemes.
//!
//! Implements [TYPE-GENERICS-FN] and [TYPE-FIELD-ACCESS-NON-RECORD]: a generic
//! accessor's result must remain related to the record supplied at each call.
//! Implements [MODULES-OPAQUE-TYPES]: the obligation also remembers WHERE the
//! access was written, so an opaque record's field stays readable through an
//! accessor its own module exports and hidden from everything else.

use crate::builtin_constraints::{located_name, source_position};
use crate::check::Checker;
use crate::error::TypeError;
use crate::ty::Type;
use osprey_ast::Position;

/// What a field relation does with the field, and so how its result meets the
/// field's type once the record is known.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    Read,
    /// The field is a function, and the relation's result is the type it is
    /// called at.
    Call,
    /// A non-destructive update's write of the field ([TYPE-RECORD-UPDATE]):
    /// the relation's result is the value written.
    Write,
}

impl Use {
    const ALL: [Self; 3] = [Self::Read, Self::Call, Self::Write];

    const fn prefix(self) -> &'static str {
        match self {
            Self::Read => "$field:",
            Self::Call => "$call:",
            Self::Write => "$write:",
        }
    }
}

/// An index read whose target is not typed yet: `(target, index) -> result`.
pub(crate) const INDEX_OBLIGATION: &str = "$index";

#[cfg(test)]
std::thread_local! {
    pub(crate) static FIELD_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `{use}{site}:{field} @{line}:{column}` — `site` is the linkage name of
/// the top-level declaration that wrote the access ([`Checker::site`]), and
/// the position is where it was written, when known ([TYPE-ERROR-LOCATED]).
pub(crate) fn obligation_name(used: Use, site: &str, field: &str, at: Option<Position>) -> String {
    located_name(&format!("{}{site}:{field}", used.prefix()), at)
}

/// `(use, site, field)` of a field obligation; `None` for any other.
fn parse_obligation(name: &str) -> Option<(Use, &str, &str)> {
    let stripped = |used: Use| Some((used, name.strip_prefix(used.prefix())?));
    let (used, rest) = Use::ALL.into_iter().find_map(stripped)?;
    let (site, field) = rest.split_once(':')?;
    let field = field.split_once(" @").map_or(field, |(field, _)| field);
    Some((used, site, field))
}

/// Whether field resolution can ever solve the obligation `name`: a method,
/// index or field relation. Every other obligation is an operator's.
pub(crate) fn resolvable(name: &str) -> bool {
    name.starts_with(crate::methods::OBLIGATION)
        || name == INDEX_OBLIGATION
        || crate::late_slots::is_slot_use(name)
        || Use::ALL.iter().any(|used| name.starts_with(used.prefix()))
}

impl Checker {
    pub(crate) fn reset_field_index(&mut self) {
        self.field_uses_scanned = 0;
        self.pending_fields.clear();
    }

    pub(crate) fn take_builtin_uses(&mut self) -> Vec<(String, Type)> {
        self.field_uses_prefix = None;
        self.reset_field_index();
        std::mem::take(&mut self.builtin_uses)
    }

    fn index_pending_fields(&mut self) {
        if self.field_uses_scanned > self.builtin_uses.len() {
            self.reset_field_index();
        }
        let start = self.field_uses_scanned;
        for (offset, (name, _)) in self.builtin_uses.iter().skip(start).enumerate() {
            if resolvable(name) {
                self.pending_fields.push(start + offset);
            }
        }
        self.field_uses_scanned = self.builtin_uses.len();
    }

    /// Resolve instantiated relations until no type or pending work changes.
    /// Unresolved receivers remain in the scheme-obligation pipeline.
    pub(crate) fn resolve_field_uses(&mut self) {
        loop {
            let before = self.ctx.bound_count();
            let checked = self.checked_field_prefix(before);
            if checked == self.builtin_uses.len() {
                return;
            }
            self.index_pending_fields();
            if self.pending_fields.is_empty() {
                self.field_uses_prefix = Some((before, self.builtin_uses.len()));
                return;
            }
            let progressed = self.resolve_field_suffix(checked);
            if !progressed && self.ctx.bound_count() == before {
                self.field_uses_prefix = Some((before, self.builtin_uses.len()));
                return;
            }
        }
    }

    pub(crate) fn checked_field_prefix(&self, bindings: usize) -> usize {
        self.field_uses_prefix
            .filter(|(bound, count)| *bound == bindings && *count <= self.builtin_uses.len())
            .map_or(0, |(_, count)| count)
    }

    /// Try every indexed relation at or after `checked` without reallocating or
    /// re-scanning the operator obligations around them ([ANALYZER-PERF-INFER]).
    fn resolve_field_suffix(&mut self, checked: usize) -> bool {
        self.field_uses_prefix = None;
        let candidates: Vec<usize> = self
            .pending_fields
            .iter()
            .copied()
            .filter(|index| *index >= checked)
            .collect();
        let mut solved = Vec::new();
        for index in candidates {
            #[cfg(test)]
            FIELD_VISITS.with(|visits| visits.set(visits.get() + 1));
            let ready = |(name, ty): &&(String, Type)| !self.awaits_receiver(name, ty);
            let Some((name, ty)) = self.builtin_uses.get(index).filter(ready).cloned() else {
                continue;
            };
            if self.resolve_relation(&name, &ty) {
                solved.push(index);
            }
        }
        if solved.is_empty() {
            return false;
        }
        self.remove_solved_uses(&solved);
        true
    }

    /// Whether a method or field relation still waits for its receiver's type.
    /// Most tries of a large program end here, so this copies nothing.
    fn awaits_receiver(&self, name: &str, relation: &Type) -> bool {
        let receiver = match relation {
            Type::Fun { params, .. } if name != INDEX_OBLIGATION => params.first(),
            Type::Con { args, .. } => args.first(),
            _ => None,
        };
        receiver.is_some_and(|receiver| self.ctx.is_undecided(receiver))
    }

    fn remove_solved_uses(&mut self, solved: &[usize]) {
        let mut cursor = 0;
        let mut old_index = 0;
        let mut new_index = 0;
        self.pending_fields.clear();
        self.builtin_uses.retain(|(name, _)| {
            let drop_here = solved.get(cursor) == Some(&old_index);
            old_index += 1;
            if drop_here {
                cursor += 1;
                return false;
            }
            if resolvable(name) {
                self.pending_fields.push(new_index);
            }
            new_index += 1;
            true
        });
        self.field_uses_scanned = self.builtin_uses.len();
    }

    /// Solve one method, index or field relation once its receiver is known.
    /// Solved outside any expression (the end-of-program fallback), its
    /// errors name where the relation was written ([TYPE-ERROR-LOCATED]).
    fn resolve_relation(&mut self, name: &str, ty: &Type) -> bool {
        let reported = self.errors.len();
        let solved = self.resolve_method_use(name, ty)
            || (name == INDEX_OBLIGATION && self.resolve_index_use(ty))
            || (crate::late_slots::is_slot_use(name) && self.resolve_slot_use(ty))
            || parse_obligation(name)
                .is_some_and(|(write, site, field)| self.resolve_field_use(write, site, field, ty));
        if self.expr_position.is_none() {
            self.locate_errors_since(reported, source_position(name));
        }
        solved
    }

    /// The fallback [TYPE-FIELD-ACCESS-NON-RECORD] allows for an untracked
    /// receiver: a field use whose receiver nothing in the program typed
    /// takes the one record that declares the field. An empty list handed to
    /// a generic helper that only reads its elements' fields leaves exactly
    /// that receiver, and without a type the helper's closures have no ABI
    /// (#290). It runs once inference has settled, so a receiver that any
    /// use could still fix is never guessed, and a field two records declare
    /// stays unresolved rather than picking one.
    pub(crate) fn default_untracked_receivers(&mut self) {
        while let Some((receiver, record)) = self.untracked_receiver() {
            let before = self.ctx.bound_count();
            self.push_unify(&receiver, &record);
            self.resolve_field_uses();
            if self.ctx.bound_count() == before {
                return;
            }
        }
    }

    /// The first field use still waiting on an unbound receiver, with the
    /// sole record that declares its field.
    fn untracked_receiver(&mut self) -> Option<(Type, Type)> {
        self.builtin_uses.iter().find_map(|(name, relation)| {
            let (_, _, field) = parse_obligation(name)?;
            let Type::Fun { params, .. } = relation else {
                return None;
            };
            let receiver = self.ctx.apply(params.first()?);
            let unbound = matches!(receiver, Type::Var(_));
            unbound
                .then(|| self.ctx.sole_record_declaring(field))
                .flatten()
                .map(|record| (receiver, record))
        })
    }

    /// A read unifies the field with the relation's result; a write assigns
    /// the result (the value written) into the field, so an update keeps the
    /// one-way rules of an assignment — `any` erasure, implicit `Success` —
    /// however late the record becomes known. A call keeps the field's own type
    /// ([`Self::push_called`]).
    fn resolve_field_use(&mut self, used: Use, site: &str, field: &str, relation: &Type) -> bool {
        let Type::Fun { params, ret } = relation else {
            return false;
        };
        let [receiver] = params.as_slice() else {
            return false;
        };
        self.ctx.settle_head(receiver);
        let receiver = self.ctx.apply(receiver);
        if matches!(receiver, Type::Var(_)) {
            return false;
        }
        match self.resolved_record_field(receiver, field, site) {
            Ok(actual) => match used {
                Use::Read => self.push_unify(ret, &actual),
                Use::Call => self.push_called(ret, &actual),
                Use::Write => self.push_assign(&actual, ret),
            },
            Err(error) => self.errors.push(error),
        }
        true
    }

    fn resolve_index_use(&mut self, relation: &Type) -> bool {
        let Type::Fun { params, ret } = relation else {
            return false;
        };
        let [target, index] = params.as_slice() else {
            return false;
        };
        self.ctx.settle_head(target);
        match self.index_result(target, index) {
            Some(result) => self.push_unify(ret, &result),
            None => return false,
        }
        true
    }

    /// The type of `field` on `receiver` as read from `site`.
    pub(crate) fn resolved_record_field(
        &self,
        receiver: Type,
        field: &str,
        site: &str,
    ) -> Result<Type, TypeError> {
        // The access was written at `site`: inside the module that owns an
        // opaque alias, the receiver is the record the alias stands for.
        let receiver = &self.ctx.exposed_at(receiver, site);
        // Opacity is decided first: an opaque alias `site` cannot read through
        // has no fields to offer, and saying it is "not a struct" would hide why.
        if let Some(hidden) = self.hidden_field(receiver, field, site) {
            return Err(hidden);
        }
        let actual = match receiver {
            Type::Record { fields, .. } => Some(fields.get(field).cloned()),
            Type::Con { name, args } => self.ctx.record_field(name, args, field).ok(),
            _ => None,
        }
        .ok_or_else(|| {
            TypeError::new(format!(
                "`{}` is not a record, so it has no field `{field}`. Read `{field}` from a record value instead.",
                receiver.shown()
            ))
        })?;
        actual.ok_or_else(|| {
            // A declared record is named by its declaration, not by the row it
            // happens to carry, so the message reads as the author wrote it.
            let shown = match receiver {
                Type::Record { name, .. } if !name.is_empty() => name.clone(),
                other => other.shown().to_string(),
            };
            TypeError::new(format!("The record type `{shown}` has no field `{field}`. Use one of its declared fields, or add `{field}` to the type."))
        })
    }

    /// The rejection for reading `field` of an opaque record from a `site`
    /// outside the record's module; `None` when the read is allowed.
    pub(crate) fn hidden_field(
        &self,
        receiver: &Type,
        field: &str,
        site: &str,
    ) -> Option<TypeError> {
        let (Type::Record { name, .. } | Type::Con { name, .. }) = receiver else {
            return None;
        };
        let owner = osprey_ast::symbol::parent(name)?;
        let hidden = self.opaque_types.contains(name) && !osprey_ast::symbol::encloses(name, site);
        hidden.then(|| {
            TypeError::new(format!(
                "field `{field}` of opaque type `{name}` is hidden outside module `{owner}`"
            ))
        })
    }
}
