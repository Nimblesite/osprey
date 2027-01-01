//! Copy-on-write optional containers (`SharedOption<C>`) and ordered sets
//! (`SharedSet<T>`).
//!
//! Empty sets/maps allocate nothing (`None`). Non-empty containers share
//! storage across clones, short-circuit equality and ordering via `Arc::ptr_eq`,
//! and skip copying on union when one side already contains the other.
use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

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
pub(super) struct SharedSet<T>(SharedOption<BTreeSet<T>>);

impl<T> Default for SharedSet<T> {
    fn default() -> Self {
        Self(SharedOption::new())
    }
}

impl<T> SharedSet<T> {
    #[must_use]
    pub(super) const fn new() -> Self {
        Self(SharedOption::new())
    }

    #[must_use]
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[cfg(test)]
    #[must_use]
    pub(super) fn len(&self) -> usize {
        self.0.as_ref().map_or(0, BTreeSet::len)
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    pub(super) fn iter(&self) -> std::collections::btree_set::Iter<'_, T> {
        self.0
            .as_ref()
            .map_or_else(std::collections::btree_set::Iter::default, BTreeSet::iter)
    }
}

impl<T: Ord> SharedSet<T> {
    #[must_use]
    pub(super) fn contains<Q>(&self, value: &Q) -> bool
    where
        T: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.0.as_ref().is_some_and(|set| set.contains(value))
    }
}

impl<T: Clone + Ord> SharedSet<T> {
    pub(super) fn insert(&mut self, value: T) -> bool {
        if self.contains(&value) {
            return false;
        }
        self.0.make_mut().insert(value)
    }

    pub(super) fn remove<Q>(&mut self, value: &Q) -> bool
    where
        T: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        if !self.contains(value) {
            return false;
        }
        let removed = self.0.make_mut().remove(value);
        self.0.clear_if(BTreeSet::is_empty);
        removed
    }

    pub(super) fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        if self.0.as_ref().is_none_or(|arc| arc.iter().all(&mut keep)) {
            return;
        }
        self.0.make_mut().retain(keep);
        self.0.clear_if(BTreeSet::is_empty);
    }

    pub(super) fn merge(&mut self, other: Self) {
        let Some(mut rhs) = other.0.into_arc() else {
            return;
        };
        let Some(lhs) = self.0.arc_mut() else {
            self.0 = SharedOption::from_arc(rhs);
            return;
        };
        if Arc::ptr_eq(lhs, &rhs) {
            return;
        }
        if lhs.len() < rhs.len() {
            std::mem::swap(lhs, &mut rhs);
        }
        if rhs.iter().all(|item| lhs.contains(item)) {
            return;
        }
        Arc::make_mut(lhs).extend(Arc::unwrap_or_clone(rhs));
    }
}

impl<T: Clone + Ord> IntoIterator for SharedSet<T> {
    type Item = T;
    type IntoIter = std::collections::btree_set::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_inner().into_iter()
    }
}

impl<'a, T> IntoIterator for &'a SharedSet<T> {
    type Item = &'a T;
    type IntoIter = std::collections::btree_set::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<T: Ord> FromIterator<T> for SharedSet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let set: BTreeSet<T> = iter.into_iter().collect();
        Self(SharedOption::from_non_empty(set, BTreeSet::is_empty))
    }
}

impl<T: Clone + Ord> Extend<T> for SharedSet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        for item in iter {
            let _ = self.insert(item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_set_shares_storage_on_clone_and_subset_merge() {
        let mut big: SharedSet<i32> = [1, 2, 3, 4].into_iter().collect();
        let copy = big.clone();
        assert!(big.0.ptr_eq(&copy.0));
        let sub: SharedSet<i32> = [2, 4].into_iter().collect();
        big.merge(sub);
        assert!(
            big.0.ptr_eq(&copy.0),
            "merging a subset must keep shared storage intact"
        );
        let mut smaller: SharedSet<i32> = [2].into_iter().collect();
        smaller.merge(copy.clone());
        assert!(
            smaller.0.ptr_eq(&copy.0),
            "merging into a smaller subset must adopt the larger shared set"
        );
    }

    #[test]
    fn shared_set_collapses_empty_back_to_none() {
        let mut set: SharedSet<i32> = [1, 2].into_iter().collect();
        assert!(!set.remove(&99));
        assert!(set.remove(&1));
        assert!(set.remove(&2));
        assert!(set.is_empty());
        assert_eq!(
            set.partial_cmp(&SharedSet::default()),
            Some(Ordering::Equal)
        );
        let _ = set.insert(5);
        set.retain(|&x| x == 5);
        assert_eq!(set.len(), 1);
        set.retain(|&x| x > 10);
        assert!(set.is_empty());
        assert_eq!(set, SharedSet::default());
    }
}
