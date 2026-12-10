//! An abstract class nothing extends still dispatches its own abstract
//! members: it is a vtable base with no implementations
//! ([FLAVOR-DART-CLASSES]).
use super::ast::{DartClass, DartType};
use super::hierarchy::{ProjectIndex, VtableBase};
use std::collections::BTreeSet;

fn declares_abstract_member(class: &DartClass) -> bool {
    class
        .methods
        .iter()
        .any(|method| !method.is_static && method.body.is_none())
}

fn is_lone_candidate(class: &DartClass) -> bool {
    class.is_abstract
        && !class.is_sealed
        && !class.is_mixin
        && class.superclass.is_none()
        && class.mixins.is_empty()
        && class.interfaces.is_empty()
        && declares_abstract_member(class)
}

fn supertype_names(class: &DartClass) -> impl Iterator<Item = &str> {
    class
        .superclass
        .iter()
        .chain(&class.mixins)
        .chain(&class.interfaces)
        .chain(&class.constraints)
        .filter_map(|ty| match ty {
            DartType::Named { name, .. } => Some(name.as_str()),
            DartType::Function { .. } | DartType::Nullable(_) => None,
        })
}

impl ProjectIndex {
    /// Make every abstract root that no vtable family reached a base of its own.
    pub(super) fn collect_lone_abstract_bases(&mut self) {
        let extended: BTreeSet<&str> = self
            .classes
            .values()
            .flat_map(|(_, class)| supertype_names(class))
            .collect();
        let lone: Vec<String> = self
            .classes
            .values()
            .filter(|(_, class)| is_lone_candidate(class))
            .map(|(_, class)| class.name.clone())
            .filter(|name| !extended.contains(name.as_str()))
            .filter(|name| !self.cycles.contains(name) && !self.vtable_bases.contains_key(name))
            .collect();
        for root in lone {
            let base = VtableBase {
                fields: self.inherited_fields(&root),
                methods: self.inherited_methods(&root),
                nominal_runtime_type: true,
                generic_members: false,
            };
            drop(self.vtable_bases.insert(root, base));
        }
    }
}
