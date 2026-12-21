//! Copy-on-write ordered set backed by `Option<Arc<BTreeSet<T>>>`.
//!
//! Empty sets allocate nothing (`None`). Non-empty sets share storage across
//! clones, short-circuit equality and ordering via pointer identity, and skip
//! copying on union when one side already contains the other.
use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

#[derive(Debug)]
pub(super) struct SharedSet<T>(Option<Arc<BTreeSet<T>>>);

impl<T> SharedSet<T> {
    #[must_use]
    pub(super) const fn new() -> Self {
        Self(None)
    }

    #[must_use]
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    #[must_use]
    pub(super) fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |set| set.len())
    }

    pub(super) fn clear(&mut self) {
        self.0 = None;
    }

    pub(super) fn iter(&self) -> std::collections::btree_set::Iter<'_, T> {
        match &self.0 {
            Some(set) => set.iter(),
            None => std::collections::btree_set::Iter::default(),
        }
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

impl<T> Default for SharedSet<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Clone for SharedSet<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: PartialEq> PartialEq for SharedSet<T> {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        }
    }
}

impl<T: Eq> Eq for SharedSet<T> {}

impl<T: Ord> PartialOrd for SharedSet<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: Ord> Ord for SharedSet<T> {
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

impl<T: Hash> Hash for SharedSet<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.len().hash(state);
        for item in self {
            item.hash(state);
        }
    }
}

impl<T: Clone + Ord> SharedSet<T> {
    pub(super) fn insert(&mut self, value: T) -> bool {
        if self.contains(&value) {
            return false;
        }
        Arc::make_mut(self.0.get_or_insert_with(|| Arc::new(BTreeSet::new()))).insert(value)
    }

    pub(super) fn remove<Q>(&mut self, value: &Q) -> bool
    where
        T: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        if !self.contains(value) {
            return false;
        }
        let Some(arc) = &mut self.0 else {
            return false;
        };
        let removed = Arc::make_mut(arc).remove(value);
        if arc.is_empty() {
            self.0 = None;
        }
        removed
    }

    pub(super) fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        let Some(arc) = &mut self.0 else {
            return;
        };
        if arc.iter().all(&mut keep) {
            return;
        }
        Arc::make_mut(arc).retain(keep);
        if arc.is_empty() {
            self.0 = None;
        }
    }

    pub(super) fn merge(&mut self, other: Self) {
        let Some(mut rhs) = other.0 else {
            return;
        };
        let Some(lhs) = &mut self.0 else {
            self.0 = Some(rhs);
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
        self.0
            .map_or_else(BTreeSet::new, Arc::unwrap_or_clone)
            .into_iter()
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
        Self((!set.is_empty()).then(|| Arc::new(set)))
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
        assert!(Arc::ptr_eq(
            big.0.as_ref().expect("non-empty"),
            copy.0.as_ref().expect("non-empty")
        ));
        let sub: SharedSet<i32> = [2, 4].into_iter().collect();
        big.merge(sub);
        assert!(
            Arc::ptr_eq(
                big.0.as_ref().expect("non-empty"),
                copy.0.as_ref().expect("non-empty")
            ),
            "merging a subset must keep shared storage intact"
        );
        let mut smaller: SharedSet<i32> = [2].into_iter().collect();
        smaller.merge(copy.clone());
        assert!(
            Arc::ptr_eq(
                smaller.0.as_ref().expect("non-empty"),
                copy.0.as_ref().expect("non-empty")
            ),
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
