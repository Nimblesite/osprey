//! Copy-on-write ordered set backed by `SharedOption<BTreeSet<T>>`.
//!
//! Empty sets allocate nothing (`None`). Non-empty sets share storage across
//! clones, short-circuit equality and ordering via pointer identity, and skip
//! copying on union when one side already contains the other.
use super::shared_tree::SharedOption;
use std::borrow::Borrow;
use std::collections::BTreeSet;
use std::sync::Arc;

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
    use std::cmp::Ordering;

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
