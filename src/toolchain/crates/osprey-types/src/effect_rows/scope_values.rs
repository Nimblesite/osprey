//! The names a [`super::CallableEnv`] binds to values, layered so a scope is
//! cheap to copy: every block, lambda and body starts from its enclosing
//! scope, and the file scope alone holds every top-level value. Copies share
//! both layers and copy-on-write only when a branch actually rebinds a name.

use super::shared_tree::{merge_shared, Shared};
use super::{BTreeSet, Value};
use osprey_ast::fast_hash::FastMap as HashMap;
use std::sync::Arc;

type OwnMap = HashMap<String, Option<Shared<Value>>>;

/// A value map whose copies share both frozen and local layers in O(1).
#[derive(Clone)]
pub(super) struct ScopeValues {
    /// Bindings shared with every copy made after they were frozen.
    shared: Arc<HashMap<String, Shared<Value>>>,
    /// True when no shared binding contains an open parameter reference, so
    /// entering a lambda shifts only `own` and keeps sharing `shared`.
    shared_closed: bool,
    /// Bindings since: `None` hides a shared name. Copy-on-write so match arms
    /// and nested blocks share local bindings without cloning their values.
    own: Option<Arc<OwnMap>>,
}

impl Default for ScopeValues {
    fn default() -> Self {
        Self {
            shared: Arc::default(),
            shared_closed: true,
            own: None,
        }
    }
}

impl ScopeValues {
    pub(super) fn get(&self, name: &str) -> Option<&Value> {
        if let Some(own) = self.own.as_ref().and_then(|map| map.get(name)) {
            return own.as_deref();
        }
        super::worklist::record_scope_read(name);
        self.shared.get(name).map(std::ops::Deref::deref)
    }

    fn get_shared(&self, name: &str) -> Option<&Shared<Value>> {
        if let Some(own) = self.own.as_ref().and_then(|map| map.get(name)) {
            return own.as_ref();
        }
        super::worklist::record_scope_read(name);
        self.shared.get(name)
    }

    /// The names bound to a different value here than in `other`.
    pub(super) fn changed_names(&self, other: &ScopeValues) -> BTreeSet<String> {
        let mine = self
            .shared_entries()
            .filter(|(n, v)| other.get_shared(n) != Some(*v));
        let theirs = other
            .shared_entries()
            .filter(|(n, _)| self.get_shared(n).is_none());
        mine.chain(theirs).map(|(n, _)| n.clone()).collect()
    }

    pub(super) fn contains_key(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    pub(super) fn any_value(&self, pred: impl Fn(&Value) -> bool) -> bool {
        let in_own = self
            .own
            .as_ref()
            .is_some_and(|map| map.values().flatten().any(|v| pred(v)));
        in_own
            || self
                .shared
                .iter()
                .any(|(name, value)| !self.has_own_key(name) && pred(value))
    }

    pub(super) fn insert(&mut self, name: String, value: Value) -> Option<Shared<Value>> {
        Arc::make_mut(self.own.get_or_insert_with(|| Arc::new(HashMap::default())))
            .insert(name, Some(Shared::new(value)))
            .flatten()
    }

    pub(super) fn remove(&mut self, name: &str) -> Option<Shared<Value>> {
        if self.shared.contains_key(name) {
            return Arc::make_mut(self.own.get_or_insert_with(|| Arc::new(HashMap::default())))
                .insert(name.to_owned(), None)
                .flatten();
        }
        if !self.has_own_key(name) {
            return None;
        }
        let map = self.own.as_mut()?;
        let removed = Arc::make_mut(map).remove(name).flatten();
        if map.is_empty() {
            self.own = None;
        }
        removed
    }

    #[cfg(test)]
    pub(super) fn extend(&mut self, values: impl IntoIterator<Item = (String, Value)>) {
        for (name, value) in values {
            drop(self.insert(name, value));
        }
    }

    /// Join each change into the value already bound, or bind it.
    pub(super) fn merge(&mut self, changes: super::HashMap<String, Value>) {
        for (name, value) in changes {
            let incoming = Shared::new(value);
            let joined = match self.get_shared(&name) {
                Some(current) => {
                    let mut next = current.clone();
                    merge_shared(&mut next, incoming, Value::union);
                    next
                }
                None => incoming,
            };
            drop(
                Arc::make_mut(self.own.get_or_insert_with(|| Arc::new(HashMap::default())))
                    .insert(name, Some(joined)),
            );
        }
    }

    /// Shift open parameter levels when entering a lambda. Shared closed
    /// file-scope bindings hold no open parameters, so they stay shared without
    /// cloning or recording spurious scope reads on every top-level binding.
    pub(super) fn shift_levels(&mut self, amount: usize) {
        if self.shared_closed {
            self.shift_own_levels(amount);
            return;
        }
        let mut all: HashMap<String, Shared<Value>> = self
            .shared_entries()
            .map(|(n, v)| (n.clone(), v.clone()))
            .collect();
        for value in all.values_mut() {
            shift_shared_value(value, amount);
        }
        *self = ScopeValues {
            shared: Arc::new(all),
            shared_closed: false,
            own: None,
        };
    }

    fn shift_own_levels(&mut self, amount: usize) {
        let Some(arc) = &mut self.own else {
            return;
        };
        if Arc::strong_count(arc) > 1
            && !arc
                .values()
                .flatten()
                .any(|v| super::provenance::has_open_parameter(v, 0))
        {
            return;
        }
        for value in Arc::make_mut(arc).values_mut().flatten() {
            shift_shared_value(value, amount);
        }
    }

    /// Fold this scope's own bindings into a layer its copies share, so a
    /// scope every body starts from (the file scope) is never copied whole.
    pub(super) fn frozen(mut self) -> ScopeValues {
        let Some(own) = self.own.take() else {
            return self;
        };
        let mut shared = Arc::unwrap_or_clone(self.shared);
        for (name, value) in Arc::unwrap_or_clone(own) {
            match value {
                Some(value) => drop(shared.insert(name, value)),
                None => drop(shared.remove(&name)),
            }
        }
        let shared_closed = shared
            .values()
            .all(|value| !super::provenance::has_open_parameter(value, 0));
        ScopeValues {
            shared: Arc::new(shared),
            shared_closed,
            own: None,
        }
    }

    fn has_own_key(&self, name: &str) -> bool {
        self.own.as_ref().is_some_and(|map| map.contains_key(name))
    }

    fn shared_entries(&self) -> impl Iterator<Item = (&String, &Shared<Value>)> {
        let own = self
            .own
            .iter()
            .flat_map(|map| map.iter())
            .filter_map(|(n, v)| v.as_ref().map(|v| (n, v)));
        let shared = self
            .shared
            .iter()
            .filter(|(n, _)| !self.has_own_key(n))
            .inspect(|(n, _)| super::worklist::record_scope_read(n));
        own.chain(shared)
    }

    /// Every visible value without recording worklist reads (post-convergence).
    pub(super) fn values(&self) -> impl Iterator<Item = &Value> {
        let own = self
            .own
            .iter()
            .flat_map(|map| map.values())
            .flatten()
            .map(std::ops::Deref::deref);
        let shared = self
            .shared
            .iter()
            .filter(|(n, _)| !self.has_own_key(n))
            .map(|(_, v)| v.as_ref());
        own.chain(shared)
    }

    fn visible_len(&self) -> usize {
        self.shared_entries().count()
    }
}

fn shift_shared_value(value: &mut Shared<Value>, amount: usize) {
    value.update_if(
        |v| super::provenance::has_open_parameter(v, 0),
        |v| super::shift_value_levels(v, amount, 0),
    );
}

impl PartialEq for ScopeValues {
    fn eq(&self, other: &ScopeValues) -> bool {
        self.visible_len() == other.visible_len()
            && self
                .shared_entries()
                .all(|(n, v)| other.get_shared(n) == Some(v))
    }
}

impl Eq for ScopeValues {}
