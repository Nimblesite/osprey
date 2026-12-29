//! The names a [`super::CallableEnv`] binds to values, layered so a scope is
//! cheap to copy: every block, lambda and body starts from its enclosing
//! scope, and the file scope alone holds every top-level value. A copy shares
//! the layers beneath it and owns only the names bound since.

use super::{BTreeSet, Value};
use osprey_ast::fast_hash::FastMap as HashMap;
use std::sync::Arc;

/// A value map whose copies share everything bound before they were made.
#[derive(Clone)]
pub(super) struct ScopeValues {
    /// Bindings shared with every copy made after they were frozen.
    shared: Arc<HashMap<String, Value>>,
    /// True when no shared binding contains an open parameter reference, so
    /// entering a lambda shifts only `own` and keeps sharing `shared`.
    shared_closed: bool,
    /// Bindings since: `None` hides a shared name.
    own: HashMap<String, Option<Value>>,
}

impl Default for ScopeValues {
    fn default() -> Self {
        Self {
            shared: Arc::default(),
            shared_closed: true,
            own: HashMap::default(),
        }
    }
}

impl ScopeValues {
    pub(super) fn get(&self, name: &str) -> Option<&Value> {
        if let Some(own) = self.own.get(name) {
            return own.as_ref();
        }
        super::worklist::record_scope_read(name);
        self.shared.get(name)
    }

    /// The names bound to a different value here than in `other`.
    pub(super) fn changed_names(&self, other: &ScopeValues) -> BTreeSet<String> {
        let mine = self.entries().filter(|(n, v)| other.get(n) != Some(*v));
        let theirs = other.entries().filter(|(n, _)| self.get(n).is_none());
        mine.chain(theirs).map(|(n, _)| n.clone()).collect()
    }

    pub(super) fn contains_key(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    pub(super) fn any_value(&self, pred: impl Fn(&Value) -> bool) -> bool {
        self.own.values().flatten().any(&pred)
            || self
                .shared
                .iter()
                .any(|(name, value)| !self.own.contains_key(name) && pred(value))
    }

    pub(super) fn insert(&mut self, name: String, value: Value) -> Option<Value> {
        self.own.insert(name, Some(value)).flatten()
    }

    pub(super) fn remove(&mut self, name: &str) -> Option<Value> {
        if self.shared.contains_key(name) {
            self.own.insert(name.to_owned(), None).flatten()
        } else {
            self.own.remove(name).flatten()
        }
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
            let joined = match self.get(&name) {
                Some(current) => {
                    let mut current = current.clone();
                    current.union(value);
                    current
                }
                None => value,
            };
            drop(self.own.insert(name, Some(joined)));
        }
    }

    /// Shift open parameter levels when entering a lambda. Shared closed
    /// file-scope bindings hold no open parameters, so they stay shared without
    /// cloning or recording spurious scope reads on every top-level binding.
    pub(super) fn shift_levels(&mut self, amount: usize) {
        if self.shared_closed {
            for value in self.own.values_mut().flatten() {
                super::shift_value_levels(value, amount, 0);
            }
            return;
        }
        let mut all: HashMap<String, Value> = self
            .entries()
            .map(|(n, v)| (n.clone(), v.clone()))
            .collect();
        for value in all.values_mut() {
            super::shift_value_levels(value, amount, 0);
        }
        *self = ScopeValues {
            shared: Arc::new(all),
            shared_closed: false,
            own: HashMap::default(),
        };
    }

    /// Fold this scope's own bindings into a layer its copies share, so a
    /// scope every body starts from (the file scope) is never copied whole.
    pub(super) fn frozen(mut self) -> ScopeValues {
        if self.own.is_empty() {
            return self;
        }
        let mut shared = Arc::unwrap_or_clone(self.shared);
        for (name, value) in self.own.drain() {
            match value {
                Some(value) => {
                    drop(shared.insert(name, value));
                }
                None => {
                    drop(shared.remove(&name));
                }
            }
        }
        let shared_closed = shared
            .values()
            .all(|value| !super::provenance::has_open_parameter(value, 0));
        ScopeValues {
            shared: Arc::new(shared),
            shared_closed,
            own: HashMap::default(),
        }
    }

    /// Every visible binding.
    fn entries(&self) -> impl Iterator<Item = (&String, &Value)> {
        let own = self
            .own
            .iter()
            .filter_map(|(n, v)| v.as_ref().map(|v| (n, v)));
        let shared = self
            .shared
            .iter()
            .filter(|(n, _)| !self.own.contains_key(*n))
            .inspect(|(n, _)| super::worklist::record_scope_read(n));
        own.chain(shared)
    }

    /// Every visible value without recording worklist reads (post-convergence).
    pub(super) fn values(&self) -> impl Iterator<Item = &Value> {
        let own = self.own.values().flatten();
        let shared = self
            .shared
            .iter()
            .filter(|(n, _)| !self.own.contains_key(*n))
            .map(|(_, v)| v);
        own.chain(shared)
    }

    fn visible_len(&self) -> usize {
        self.entries().count()
    }
}

impl PartialEq for ScopeValues {
    fn eq(&self, other: &ScopeValues) -> bool {
        self.visible_len() == other.visible_len()
            && self.entries().all(|(n, v)| other.get(n) == Some(v))
    }
}

impl Eq for ScopeValues {}
