//! Copy-on-write value tree nodes (`Shared<T>`), optional containers
//! (`SharedOption<C>`), and ordered maps (`SharedMap<K, V>`).
//!
//! Clones share storage in O(1), equality and ordering short-circuit on
//! `Arc::ptr_eq`, and empty maps/sets allocate nothing (`None`).
use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::btree_map::{self, Entry};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::sync::Arc;

#[derive(Debug)]
pub(super) struct Shared<T>(Arc<T>);

impl<T> Shared<T> {
    #[must_use]
    pub(super) fn new(value: T) -> Self {
        Self(Arc::new(value))
    }

    #[must_use]
    pub(super) fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    #[must_use]
    pub(super) fn is_unique(&self) -> bool {
        Arc::strong_count(&self.0) == 1
    }
}

impl<T: Clone> Shared<T> {
    #[must_use]
    pub(super) fn into_inner(self) -> T {
        Arc::unwrap_or_clone(self.0)
    }

    pub(super) fn make_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }

    pub(super) fn update_if(
        &mut self,
        needs_update: impl FnOnce(&T) -> bool,
        update: impl FnOnce(&mut T),
    ) {
        if self.is_unique() || needs_update(self) {
            update(self.make_mut());
        }
    }

    pub(super) fn map_owned_if(
        &mut self,
        needs_update: impl FnOnce(&T) -> bool,
        update: impl FnOnce(T) -> T,
    ) where
        T: Default,
    {
        if !self.is_unique() && !needs_update(self) {
            return;
        }
        let current = std::mem::take(self.make_mut());
        *self.make_mut() = update(current);
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> AsRef<T> for Shared<T> {
    fn as_ref(&self) -> &T {
        &self.0
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Default> Default for Shared<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T> From<T> for Shared<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl<T: Eq> Eq for Shared<T> {}

impl<T: Ord> PartialOrd for Shared<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: Ord> Ord for Shared<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        if Arc::ptr_eq(&self.0, &other.0) {
            Ordering::Equal
        } else {
            self.0.cmp(&other.0)
        }
    }
}

impl<T: Hash> Hash for Shared<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

pub(super) fn update_opt<T: Clone>(
    slot: &mut Option<Shared<T>>,
    needs_update: impl FnOnce(&T) -> bool,
    update: impl FnOnce(&mut T),
) {
    if let Some(shared) = slot {
        shared.update_if(needs_update, update);
    }
}

pub(super) fn map_opt<T: Clone + Default>(
    slot: &mut Option<Shared<T>>,
    needs_update: impl FnOnce(&T) -> bool,
    update: impl FnOnce(T) -> T,
) {
    if let Some(shared) = slot {
        shared.map_owned_if(needs_update, update);
    }
}

pub(super) fn merge_shared<T: Clone + PartialEq>(
    existing: &mut Shared<T>,
    incoming: Shared<T>,
    merge: impl FnOnce(&mut T, T),
) {
    if existing.ptr_eq(&incoming) || (!existing.is_unique() && *existing == incoming) {
        return;
    }
    merge(existing.make_mut(), incoming.into_inner());
}

pub(super) fn merge_shared_opt<T: Clone + PartialEq>(
    slot: &mut Option<Shared<T>>,
    incoming: Shared<T>,
    merge: impl FnOnce(&mut T, T),
) {
    match slot {
        Some(existing) => merge_shared(existing, incoming, merge),
        None => *slot = Some(incoming),
    }
}

#[derive(Debug)]
pub(super) struct SharedOption<C>(Option<Arc<C>>);

impl<C> SharedOption<C> {
    #[must_use]
    pub(super) const fn new() -> Self {
        Self(None)
    }

    pub(super) fn from_non_empty(value: C, is_empty: impl FnOnce(&C) -> bool) -> Self {
        Self((!is_empty(&value)).then(|| Arc::new(value)))
    }

    pub(super) const fn from_arc(arc: Arc<C>) -> Self {
        Self(Some(arc))
    }

    pub(super) fn into_arc(self) -> Option<Arc<C>> {
        self.0
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    pub(super) fn clear(&mut self) {
        self.0 = None;
    }

    pub(super) fn clear_if(&mut self, is_empty: impl FnOnce(&C) -> bool) {
        if self.0.as_deref().is_some_and(is_empty) {
            self.0 = None;
        }
    }

    pub(super) fn as_ref(&self) -> Option<&C> {
        self.0.as_deref()
    }

    pub(super) const fn arc_mut(&mut self) -> Option<&mut Arc<C>> {
        self.0.as_mut()
    }

    #[cfg(test)]
    pub(super) fn ptr_eq(&self, other: &Self) -> bool {
        matches!((&self.0, &other.0), (Some(a), Some(b)) if Arc::ptr_eq(a, b))
    }
}

impl<C: Clone + Default> SharedOption<C> {
    pub(super) fn make_mut(&mut self) -> &mut C {
        Arc::make_mut(self.0.get_or_insert_with(|| Arc::new(C::default())))
    }

    pub(super) fn into_inner(self) -> C {
        self.0.map_or_else(C::default, Arc::unwrap_or_clone)
    }
}

impl<C> Default for SharedOption<C> {
    fn default() -> Self {
        Self(None)
    }
}

impl<C> Clone for SharedOption<C> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<C: PartialEq> PartialEq for SharedOption<C> {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        }
    }
}

impl<C: Eq> Eq for SharedOption<C> {}

impl<C: PartialOrd> PartialOrd for SharedOption<C> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (&self.0, &other.0) {
            (None, None) => Some(Ordering::Equal),
            (None, Some(_)) => Some(Ordering::Less),
            (Some(_), None) => Some(Ordering::Greater),
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => Some(Ordering::Equal),
            (Some(a), Some(b)) => a.partial_cmp(b),
        }
    }
}

impl<C: Ord> Ord for SharedOption<C> {
    fn cmp(&self, other: &Self) -> Ordering {
        match (&self.0, &other.0) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Less,
            (Some(_), None) => Ordering::Greater,
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => Ordering::Equal,
            (Some(a), Some(b)) => a.cmp(b),
        }
    }
}

impl<C: Default + Hash> Hash for SharedOption<C> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match &self.0 {
            Some(inner) => inner.hash(state),
            None => C::default().hash(state),
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct SharedMap<K, V>(SharedOption<BTreeMap<K, V>>);

impl<K, V> Default for SharedMap<K, V> {
    fn default() -> Self {
        Self(SharedOption::new())
    }
}

impl<K, V> SharedMap<K, V> {
    #[must_use]
    pub(super) const fn new() -> Self {
        Self(SharedOption::new())
    }

    #[must_use]
    pub(super) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub(super) fn len(&self) -> usize {
        self.0.as_ref().map_or(0, BTreeMap::len)
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    pub(super) fn iter(&self) -> btree_map::Iter<'_, K, V> {
        self.0
            .as_ref()
            .map_or_else(btree_map::Iter::default, BTreeMap::iter)
    }

    pub(super) fn keys(&self) -> btree_map::Keys<'_, K, V> {
        self.0
            .as_ref()
            .map_or_else(btree_map::Keys::default, BTreeMap::keys)
    }

    pub(super) fn values(&self) -> btree_map::Values<'_, K, V> {
        self.0
            .as_ref()
            .map_or_else(btree_map::Values::default, BTreeMap::values)
    }
}

impl<K: Ord, V> SharedMap<K, V> {
    #[must_use]
    pub(super) fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.0.as_ref().and_then(|map| map.get(key))
    }

    #[must_use]
    pub(super) fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.0.as_ref().is_some_and(|map| map.contains_key(key))
    }
}

impl<K: Clone + Ord, V: Clone> SharedMap<K, V> {
    pub(super) fn insert(&mut self, key: K, value: V) -> Option<V> {
        self.0.make_mut().insert(key, value)
    }

    pub(super) fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        if !self.contains_key(key) {
            return None;
        }
        let removed = self.0.make_mut().remove(key);
        self.0.clear_if(BTreeMap::is_empty);
        removed
    }

    #[cfg(test)]
    pub(super) fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.contains_key(key)
            .then(|| self.0.make_mut().get_mut(key))
            .flatten()
    }

    pub(super) fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        if self
            .0
            .as_ref()
            .is_none_or(|arc| arc.iter().all(|(k, v)| keep(k, v)))
        {
            return;
        }
        self.0.make_mut().retain(|k, v| keep(k, v));
        self.0.clear_if(BTreeMap::is_empty);
    }

    pub(super) fn update_values_if(
        &mut self,
        needs_update: impl Fn(&V) -> bool,
        mut update: impl FnMut(&mut V),
    ) {
        let Some(arc) = self.0.arc_mut() else {
            return;
        };
        if Arc::strong_count(arc) > 1 && !arc.values().any(&needs_update) {
            return;
        }
        for value in Arc::make_mut(arc).values_mut() {
            update(value);
        }
    }

    pub(super) fn entry_or_default(&mut self, key: K) -> &mut V
    where
        V: Default,
    {
        self.0.make_mut().entry(key).or_default()
    }
}

impl<K: Clone + Ord, T: Clone + PartialEq> SharedMap<K, Shared<T>> {
    pub(super) fn merge_shared(&mut self, other: Self, mut merge: impl FnMut(&mut T, T)) {
        let Some(rhs) = other.0.into_arc() else {
            return;
        };
        let Some(lhs) = self.0.arc_mut() else {
            self.0 = SharedOption::from_arc(rhs);
            return;
        };
        if Arc::ptr_eq(lhs, &rhs) || is_ptr_subset(&rhs, lhs) {
            return;
        }
        if is_ptr_subset(lhs, &rhs) {
            *lhs = rhs;
            return;
        }
        merge_shared_maps(Arc::make_mut(lhs), rhs, &mut merge);
    }
}

fn is_ptr_subset<K: Ord, T>(sub: &BTreeMap<K, Shared<T>>, sup: &BTreeMap<K, Shared<T>>) -> bool {
    sub.len() <= sup.len()
        && sub
            .iter()
            .all(|(k, v)| sup.get(k).is_some_and(|cur| cur.ptr_eq(v)))
}

fn merge_shared_maps<K: Clone + Ord, T: Clone + PartialEq>(
    target: &mut BTreeMap<K, Shared<T>>,
    source: Arc<BTreeMap<K, Shared<T>>>,
    merge: &mut impl FnMut(&mut T, T),
) {
    match Arc::try_unwrap(source) {
        Ok(owned) => owned
            .into_iter()
            .for_each(|(k, v)| insert_or_merge_shared(target, k, v, merge)),
        Err(shared) => merge_borrowed_shared_map(target, &shared, merge),
    }
}

fn merge_borrowed_shared_map<K: Clone + Ord, T: Clone + PartialEq>(
    target: &mut BTreeMap<K, Shared<T>>,
    source: &BTreeMap<K, Shared<T>>,
    merge: &mut impl FnMut(&mut T, T),
) {
    for (key, value) in source {
        if !target.get(key).is_some_and(|cur| cur.ptr_eq(value)) {
            insert_or_merge_shared(target, key.clone(), value.clone(), merge);
        }
    }
}

fn insert_or_merge_shared<K: Ord, T: Clone + PartialEq>(
    target: &mut BTreeMap<K, Shared<T>>,
    key: K,
    incoming: Shared<T>,
    merge: &mut impl FnMut(&mut T, T),
) {
    match target.entry(key) {
        Entry::Occupied(mut slot) => merge_shared(slot.get_mut(), incoming, merge),
        Entry::Vacant(slot) => {
            let _ = slot.insert(incoming);
        }
    }
}

impl<K: Ord, V> FromIterator<(K, V)> for SharedMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let map: BTreeMap<K, V> = iter.into_iter().collect();
        Self(SharedOption::from_non_empty(map, BTreeMap::is_empty))
    }
}

impl<K: Clone + Ord, V: Clone> IntoIterator for SharedMap<K, V> {
    type Item = (K, V);
    type IntoIter = btree_map::IntoIter<K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_inner().into_iter()
    }
}

impl<'a, K, V> IntoIterator for &'a SharedMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = btree_map::Iter<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
