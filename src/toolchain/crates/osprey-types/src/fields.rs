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
use crate::ty::{Type, VarId};
use osprey_ast::Position;
use std::collections::HashMap;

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
    pub(crate) static RESOLVABLE_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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
    #[cfg(test)]
    RESOLVABLE_CHECKS.with(|checks| checks.set(checks.get() + 1));
    name.starts_with('$')
        && (name.starts_with(crate::methods::OBLIGATION)
            || name == INDEX_OBLIGATION
            || crate::late_slots::is_slot_use(name)
            || Use::ALL.iter().any(|used| name.starts_with(used.prefix())))
}

/// Receiver-watched index of pending field, method, index and slot relations,
/// so unrelated unifications never revisit parked relations ([ANALYZER-PERF-INFER]).
#[derive(Default)]
pub(crate) struct FieldWatch {
    scanned: usize,
    bound_synced: usize,
    watchers: HashMap<VarId, Vec<usize>>,
    ready: Vec<usize>,
    pending: usize,
}

impl FieldWatch {
    pub(crate) fn reset(&mut self) {
        self.scanned = 0;
        self.bound_synced = 0;
        self.watchers.clear();
        self.ready.clear();
        self.pending = 0;
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.pending == 0
    }

    fn push_ready(&mut self, index: usize) {
        self.ready.push(index);
        self.pending += 1;
    }

    fn park(&mut self, var: VarId, index: usize) {
        self.watchers.entry(var).or_default().push(index);
    }

    fn pending_indices(&self) -> Vec<usize> {
        let mut indices: Vec<usize> = self
            .ready
            .iter()
            .chain(self.watchers.values().flatten())
            .copied()
            .collect();
        indices.sort_unstable();
        indices.dedup();
        indices
    }

    fn on_removed(&mut self, removed: &[usize]) {
        let Some(&first) = removed.first() else {
            return;
        };
        if self.scanned <= first {
            return;
        }
        self.scanned -= removed.partition_point(|&i| i < self.scanned);
        let mut dropped = remap_indices(&mut self.ready, removed, first);
        self.watchers.retain(|_, list| {
            dropped += remap_indices(list, removed, first);
            !list.is_empty()
        });
        self.pending = self.pending.saturating_sub(dropped);
    }
}

/// Drop `removed` (sorted) from `indices`, shifting entries at or after `first`
/// down by the count removed before them. Returns how many entries were dropped.
pub(crate) fn remap_indices(indices: &mut Vec<usize>, removed: &[usize], first: usize) -> usize {
    let before = indices.len();
    indices.retain_mut(|idx| {
        if *idx < first {
            return true;
        }
        if removed.binary_search(idx).is_ok() {
            return false;
        }
        *idx -= removed.partition_point(|&s| s < *idx);
        true
    });
    before - indices.len()
}

fn compact_from<T>(items: &mut Vec<T>, removed: &[usize], first: usize) {
    let mut write = first;
    let mut cursor = 0;
    for read in first..items.len() {
        if removed.get(cursor) == Some(&read) {
            cursor += 1;
        } else {
            if write != read {
                items.swap(write, read);
            }
            write += 1;
        }
    }
    items.truncate(write);
}

fn receiver_type<'a>(name: &str, relation: &'a Type) -> Option<&'a Type> {
    match relation {
        Type::Fun { params, .. } => params.first(),
        Type::Con { args, .. } if name.starts_with(crate::methods::OBLIGATION) => args.first(),
        _ => None,
    }
}

impl Checker {
    pub(crate) fn reset_field_index(&mut self) {
        self.field_watch.reset();
        self.obligation_index.reset();
    }

    pub(crate) fn take_builtin_uses(&mut self) -> Vec<(String, Type)> {
        self.reset_field_index();
        std::mem::take(&mut self.builtin_uses)
    }

    pub(crate) fn has_pending_fields(&self) -> bool {
        !self.field_watch.is_empty()
    }

    pub(crate) fn pending_field_indices(&self) -> Vec<usize> {
        self.field_watch.pending_indices()
    }

    pub(crate) fn index_pending_fields(&mut self) {
        if self.field_watch.scanned > self.builtin_uses.len() {
            self.field_watch.reset();
        }
        let start = self.field_watch.scanned;
        for (offset, (name, _)) in self.builtin_uses.iter().skip(start).enumerate() {
            if resolvable(name) {
                self.field_watch.push_ready(start + offset);
            }
        }
        self.field_watch.scanned = self.builtin_uses.len();
    }

    /// Resolve instantiated relations until no ready or woken relation remains.
    /// Unresolved receivers stay parked on their unbound root variable.
    pub(crate) fn resolve_field_uses(&mut self) {
        loop {
            self.sync_field_watch();
            if self.field_watch.ready.is_empty() {
                return;
            }
            if !self.drain_ready_fields() {
                return;
            }
        }
    }

    fn sync_field_watch(&mut self) {
        self.index_pending_fields();
        let (_, log) = self.ctx.bindings_made();
        if !self.field_watch.watchers.is_empty() {
            for &var in log.get(self.field_watch.bound_synced..).unwrap_or_default() {
                if let Some(indices) = self.field_watch.watchers.remove(&var) {
                    self.field_watch.ready.extend(indices);
                }
            }
        }
        self.field_watch.bound_synced = log.len();
    }

    fn drain_ready_fields(&mut self) -> bool {
        let mut candidates = std::mem::take(&mut self.field_watch.ready);
        if candidates.len() > 1 {
            candidates.sort_unstable();
            candidates.dedup();
        }
        let mut solved = Vec::new();
        for index in candidates {
            if self.try_ready_field(index) {
                solved.push(index);
            }
        }
        if solved.is_empty() {
            return false;
        }
        self.remove_builtin_uses_at(&solved);
        true
    }

    fn try_ready_field(&mut self, index: usize) -> bool {
        #[cfg(test)]
        FIELD_VISITS.with(|visits| visits.set(visits.get() + 1));
        let Some((name, ty)) = self.builtin_uses.get(index) else {
            self.field_watch.pending = self.field_watch.pending.saturating_sub(1);
            return false;
        };
        if let Some(wait) = self.waiting_receiver(name, ty) {
            self.field_watch.park(wait, index);
            return false;
        }
        let (name, ty) = (name.clone(), ty.clone());
        self.resolve_ready_field(index, &name, &ty)
    }

    fn resolve_ready_field(&mut self, index: usize, name: &str, ty: &Type) -> bool {
        if self.resolve_relation(name, ty) {
            self.field_watch.pending = self.field_watch.pending.saturating_sub(1);
            return true;
        }
        if let Some(wait) = self.exposed_waiting_receiver(name, ty) {
            self.field_watch.park(wait, index);
        } else {
            self.field_watch.pending = self.field_watch.pending.saturating_sub(1);
        }
        false
    }

    fn waiting_receiver(&self, name: &str, relation: &Type) -> Option<VarId> {
        receiver_type(name, relation).and_then(|receiver| self.ctx.undecided_var(receiver))
    }

    fn exposed_waiting_receiver(&mut self, name: &str, relation: &Type) -> Option<VarId> {
        let exposed = self.ctx.expose(receiver_type(name, relation)?);
        self.ctx.undecided_var(&exposed)
    }

    /// Remove `removed` (sorted, deduplicated indices) from `builtin_uses`,
    /// truncating in O(1) when they form a suffix and updating both indices.
    pub(crate) fn remove_builtin_uses_at(&mut self, removed: &[usize]) {
        let Some(&first) = removed.first() else {
            return;
        };
        let suffix = removed.len() == self.builtin_uses.len().saturating_sub(first);
        if suffix {
            let tail = self.builtin_uses.get(first..).unwrap_or_default();
            self.obligation_index.on_truncated(&self.ctx, first, tail);
            self.builtin_uses.truncate(first);
        } else {
            compact_from(&mut self.builtin_uses, removed, first);
            self.obligation_index.on_removed(removed);
        }
        self.field_watch.on_removed(removed);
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
