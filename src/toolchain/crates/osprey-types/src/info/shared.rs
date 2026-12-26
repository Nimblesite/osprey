//! Tables a generic call specializes without copying them.
//!
//! The backend specializes the published types once per generic call. A copy of
//! every table at each call made the build time of a program the square of its
//! size, so a specialization shares each table and holds only the entries it
//! instantiated. Implements [TYPE-GENERICS-APPLY].

use crate::ty::{Type, VarId};
use std::borrow::Borrow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::{Arc, OnceLock};

pub(crate) type Bindings = HashMap<VarId, Type>;

/// A table value whose types a generic call may instantiate.
pub trait Typed: Clone {
    /// Every type the value holds.
    fn types(&self) -> impl Iterator<Item = &Type>;
    /// The same types, to instantiate in place.
    fn types_mut(&mut self) -> impl Iterator<Item = &mut Type>;
}

impl Typed for (Vec<Type>, Type) {
    fn types(&self) -> impl Iterator<Item = &Type> {
        self.0.iter().chain(std::iter::once(&self.1))
    }

    fn types_mut(&mut self) -> impl Iterator<Item = &mut Type> {
        self.0.iter_mut().chain(std::iter::once(&mut self.1))
    }
}

impl<S: std::hash::BuildHasher + Clone> Typed for HashMap<String, Type, S> {
    fn types(&self) -> impl Iterator<Item = &Type> {
        self.values()
    }

    fn types_mut(&mut self) -> impl Iterator<Item = &mut Type> {
        self.values_mut()
    }
}

impl Typed for super::OpType {
    fn types(&self) -> impl Iterator<Item = &Type> {
        self.params.iter().chain(std::iter::once(&self.ret))
    }

    fn types_mut(&mut self) -> impl Iterator<Item = &mut Type> {
        self.params.iter_mut().chain(std::iter::once(&mut self.ret))
    }
}

impl Typed for super::PerformSite {
    fn types(&self) -> impl Iterator<Item = &Type> {
        self.effect_args.iter().chain(self.op.types())
    }

    fn types_mut(&mut self) -> impl Iterator<Item = &mut Type> {
        self.effect_args.iter_mut().chain(self.op.types_mut())
    }
}

impl Typed for super::HandlerSite {
    fn types(&self) -> impl Iterator<Item = &Type> {
        let operations = self.ops.values().flat_map(Typed::types);
        self.effect_args
            .iter()
            .chain(&self.body)
            .chain(&self.answer)
            .chain(operations)
    }

    fn types_mut(&mut self) -> impl Iterator<Item = &mut Type> {
        let operations = self.ops.values_mut().flat_map(Typed::types_mut);
        self.effect_args
            .iter_mut()
            .chain(&mut self.body)
            .chain(&mut self.answer)
            .chain(operations)
    }
}

impl Typed for super::Recorded {
    fn types(&self) -> impl Iterator<Item = &Type> {
        self.iter().map(|(_, _, ty)| ty)
    }

    fn types_mut(&mut self) -> impl Iterator<Item = &mut Type> {
        Arc::make_mut(self).iter_mut().map(|(_, _, ty)| ty)
    }
}

/// Whether `bindings` instantiates a variable that `value` mentions.
fn touched(value: &impl Typed, bindings: &Bindings) -> bool {
    let bound = |var| bindings.contains_key(&var);
    value.types().any(|ty| crate::ty::any_type_var(ty, &bound))
}

fn instantiated<V: Typed>(value: &V, bindings: &Bindings) -> V {
    let mut value = value.clone();
    for ty in value.types_mut() {
        *ty = crate::env::subst_vars(ty, bindings);
    }
    value
}

/// Instantiate the sites `bindings` touches; an untouched table stays shared.
pub(crate) fn specialize_sites<V: Typed>(
    sites: &mut Arc<HashMap<(u32, u32), V>>,
    bindings: &Bindings,
) {
    if sites.values().any(|site| touched(site, bindings)) {
        for site in Arc::make_mut(sites).values_mut() {
            *site = instantiated(site, bindings);
        }
    }
}

/// Values by key: one table shared by every specialization, and the few
/// entries each specialization instantiated.
#[derive(Debug, Clone)]
pub struct Table<K, V> {
    shared: Arc<HashMap<K, V>>,
    /// Each type variable → the keys whose shared value mentions it: all that a
    /// call binding it can instantiate. Built by the first specialization.
    open: Arc<OnceLock<HashMap<VarId, Vec<K>>>>,
    instantiated: HashMap<K, V>,
}

/// Values by name.
pub type Named<V> = Table<String, V>;

impl<K, V> Default for Table<K, V> {
    fn default() -> Self {
        Self::from(HashMap::new())
    }
}

impl<K, V> From<HashMap<K, V>> for Table<K, V> {
    fn from(shared: HashMap<K, V>) -> Self {
        Self {
            shared: Arc::new(shared),
            open: Arc::default(),
            instantiated: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash, V> Table<K, V> {
    /// The value under `key`, as this specialization instantiated it.
    #[must_use]
    pub fn get<Q: Eq + Hash + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.instantiated.get(key).or_else(|| self.shared.get(key))
    }

    /// Whether a value is recorded under `key`.
    #[must_use]
    pub fn contains_key<Q: Eq + Hash + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.shared.contains_key(key)
    }

    /// Every key with its value, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.shared
            .iter()
            .map(|(key, value)| (key, self.instantiated.get(key).unwrap_or(value)))
    }
}

impl<K: Clone + Eq + Hash, V: Clone> Table<K, V> {
    /// The entries, to change in place before any call specializes them.
    pub(crate) fn entries_mut(&mut self) -> &mut HashMap<K, V> {
        self.open = Arc::default();
        let entries = Arc::make_mut(&mut self.shared);
        entries.extend(self.instantiated.drain());
        entries
    }
}

impl<'a, K: Eq + Hash, V> IntoIterator for &'a Table<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Box<dyn Iterator<Item = Self::Item> + 'a>;

    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}

impl<K: Clone + Eq + Hash, V: Typed> Table<K, V> {
    /// The keys whose value can mention a variable `bindings` instantiates: the
    /// shared ones that do, and those an earlier specialization rewrote.
    fn candidates(&self, bindings: &Bindings) -> HashSet<K> {
        let open = self.open.get_or_init(|| mentions(&self.shared));
        bindings
            .keys()
            .filter_map(|var| open.get(var))
            .flatten()
            .chain(self.instantiated.keys())
            .cloned()
            .collect()
    }

    /// Instantiate every value that mentions a bound variable.
    pub(crate) fn specialize(&mut self, bindings: &Bindings) {
        self.specialize_with(bindings, |value| {
            touched(value, bindings).then(|| instantiated(value, bindings))
        });
    }

    /// Replace each value that can mention a bound variable by what `rewrite` makes of it.
    pub(crate) fn specialize_with(
        &mut self,
        bindings: &Bindings,
        rewrite: impl Fn(&V) -> Option<V>,
    ) {
        for key in self.candidates(bindings) {
            if let Some(value) = self.get(&key).and_then(&rewrite) {
                drop(self.instantiated.insert(key, value));
            }
        }
    }
}

impl<V: Typed> Named<V> {
    /// Instantiate the value under `name` alone.
    pub(crate) fn specialize_one(&mut self, name: &str, bindings: &Bindings) {
        let value = self
            .get(name)
            .filter(|value| touched(*value, bindings))
            .map(|value| instantiated(value, bindings));
        if let Some(value) = value {
            drop(self.instantiated.insert(name.to_owned(), value));
        }
    }
}

/// Each type variable → the keys whose value mentions it.
fn mentions<K: Clone, V: Typed>(values: &HashMap<K, V>) -> HashMap<VarId, Vec<K>> {
    let mut index: HashMap<VarId, Vec<K>> = HashMap::new();
    for (key, value) in values {
        let vars = RefCell::new(HashSet::new());
        for ty in value.types() {
            // Never "found", so the walk visits every variable.
            let _ = crate::ty::any_type_var(ty, &|var| {
                let _ = vars.borrow_mut().insert(var);
                false
            });
        }
        for var in vars.into_inner() {
            index.entry(var).or_default().push(key.clone());
        }
    }
    index
}

#[cfg(test)]
#[path = "shared_tests.rs"]
mod tests;
