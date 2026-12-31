//! Types by the place that they were inferred at, for each function that holds a copy of it.

use super::Table;
use crate::ty::{Type, VarId};
use std::collections::HashMap;
use std::sync::Arc;

/// Inferred types keyed by source position, one entry per enclosing top-level
/// function. Static discharge copies a function body once per handler region
/// ([STAGE-POLY]), so two copies share every position and only the function
/// each landed in tells a `List<float>` binding from a `GpuBuffer<float>` one.
/// A lookup names the function being lowered; a position recorded under no
/// matching function (an inlined generic body) answers with the last entry,
/// which is what a flat position map always did.
#[derive(Debug, Clone, Default)]
pub(crate) struct SiteTable {
    entries: Table<(u32, u32), Recorded>,
}

/// One recorded entry: enclosing function, optional binding name, resolved type.
type Entry = (Option<String>, Option<String>, Type);

/// Every entry recorded at one position.
pub(crate) type Recorded = Arc<[Entry]>;

impl SiteTable {
    pub(super) fn specialize(&mut self, function: Option<&str>, bindings: &HashMap<VarId, Type>) {
        let moves = |(owner, _, ty): &Entry| {
            function.is_none_or(|f| owner.as_deref() == Some(f))
                && crate::ty::any_type_var(ty, &mut |var| bindings.contains_key(&var))
        };
        self.entries.specialize_with(bindings, |recorded| {
            let mut copy = recorded.iter().any(moves).then(|| Arc::clone(recorded))?;
            for entry in Arc::make_mut(&mut copy)
                .iter_mut()
                .filter(|entry| moves(entry))
            {
                entry.2 = crate::env::subst_vars(&entry.2, bindings);
            }
            Some(copy)
        });
    }

    pub(crate) fn insert(&mut self, function: Option<&str>, position: (u32, u32), ty: Type) {
        self.insert_named(function, None, position, ty);
    }

    pub(crate) fn insert_named(
        &mut self,
        function: Option<&str>,
        name: Option<&str>,
        position: (u32, u32),
        ty: Type,
    ) {
        let recorded = self.entries.entries_mut().entry(position).or_default();
        if let Some(slot) = Arc::make_mut(recorded)
            .iter_mut()
            .find(|(owner, binding, _)| owner.as_deref() == function && binding.as_deref() == name)
        {
            slot.2 = ty;
        } else {
            *recorded = recorded
                .iter()
                .cloned()
                .chain([(function.map(str::to_owned), name.map(str::to_owned), ty)])
                .collect();
        }
    }

    /// The type recorded at `position` for `function`, else the last one
    /// recorded there.
    #[must_use]
    pub(crate) fn get(
        &self,
        function: Option<&str>,
        position: Option<osprey_ast::Position>,
    ) -> Option<&Type> {
        let recorded = self.entries.get(&(position?.line, position?.column))?;
        recorded
            .iter()
            .find(|(owner, _, _)| owner.as_deref() == function)
            .or_else(|| recorded.last())
            .map(|(_, _, ty)| ty)
    }

    /// Like [`Self::get`], matching the binding's name before falling back so
    /// distinct bindings that share a synthetic position never alias (#662).
    #[must_use]
    pub(crate) fn get_named(
        &self,
        function: Option<&str>,
        name: &str,
        position: Option<osprey_ast::Position>,
    ) -> Option<&Type> {
        let recorded = self.entries.get(&(position?.line, position?.column))?;
        recorded
            .iter()
            .find(|(owner, binding, _)| {
                owner.as_deref() == function && binding.as_deref() == Some(name)
            })
            .or_else(|| {
                recorded
                    .iter()
                    .find(|(_, binding, _)| binding.as_deref() == Some(name))
            })
            .or_else(|| {
                recorded
                    .iter()
                    .find(|(owner, _, _)| owner.as_deref() == function)
            })
            .or_else(|| recorded.last())
            .map(|(_, _, ty)| ty)
    }

    /// Whether nothing was recorded.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.iter().next().is_none()
    }

    /// Every recorded type, in no particular order.
    #[cfg(test)]
    pub(crate) fn values(&self) -> impl Iterator<Item = &Type> {
        self.iter().map(|(_, ty)| ty)
    }

    pub(crate) fn values_mut(&mut self) -> impl Iterator<Item = &mut Type> {
        self.entries
            .entries_mut()
            .values_mut()
            .flat_map(|recorded| Arc::make_mut(recorded).iter_mut())
            .map(|(_, _, ty)| ty)
    }

    /// Every entry as its position and type; a position copied into several
    /// functions appears once per copy.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&(u32, u32), &Type)> {
        self.entries
            .iter()
            .flat_map(|(position, recorded)| recorded.iter().map(move |(_, _, ty)| (position, ty)))
    }
}
