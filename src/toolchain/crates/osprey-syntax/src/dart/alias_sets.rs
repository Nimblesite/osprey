//! Sets of things ([FLAVOR-DART-COLLECTION-ALIASES]). Nearly all of them hold one
//! or two, and a scan copies and reads them all the time, so each is one sorted
//! list.
use super::alias_things::Obj;
use std::fmt::{self, Debug, Formatter};

#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub(super) struct Objs(Vec<Obj>);

/// What a part of a thing holds, and whether it holds it more than once.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Held(Vec<(Obj, bool)>);

impl Objs {
    pub(super) const fn new() -> Self {
        Self(Vec::new())
    }

    pub(super) fn iter(&self) -> std::slice::Iter<'_, Obj> {
        self.0.iter()
    }

    pub(super) fn as_slice(&self) -> &[Obj] {
        self.0.as_slice()
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn contains(&self, obj: Obj) -> bool {
        self.0.binary_search(&obj).is_ok()
    }

    /// Adds `obj`; answers whether it is new.
    pub(super) fn insert(&mut self, obj: Obj) -> bool {
        match self.0.binary_search(&obj) {
            Ok(_) => false,
            Err(place) => {
                self.0.insert(place, obj);
                true
            }
        }
    }

    pub(super) fn has_all(&self, others: &Self) -> bool {
        let mut own = self.iter();
        let mut others = others.iter();
        others.all(|other| own.find(|obj| *obj >= other) == Some(other))
    }

    pub(super) fn retain(&mut self, keep: impl FnMut(&Obj) -> bool) {
        self.0.retain(keep);
    }

    pub(super) fn is_disjoint(&self, other: &Self) -> bool {
        let (few, many) = if self.len() < other.len() {
            (self, other)
        } else {
            (other, self)
        };
        !few.iter().any(|obj| many.contains(*obj))
    }

    /// Adds all elements of `other` in sorted order without re-sorting (#973).
    pub(super) fn union_with(&mut self, other: &Self) {
        if other.is_empty() || self.has_all(other) {
            return;
        }
        if self.is_empty() {
            self.0.clone_from(&other.0);
            return;
        }
        self.0 = merge_sorted(&self.0, &other.0);
    }
}

/// Linear union of two strictly ascending slices.
fn merge_sorted(left: &[Obj], right: &[Obj]) -> Vec<Obj> {
    let mut out = Vec::with_capacity(left.len().saturating_add(right.len()));
    let (mut a, mut b) = (
        left.iter().copied().peekable(),
        right.iter().copied().peekable(),
    );
    while let (Some(&x), Some(&y)) = (a.peek(), b.peek()) {
        if x <= y {
            out.push(a.next().unwrap_or(x));
        }
        if y < x {
            out.push(b.next().unwrap_or(y));
        } else if y == x {
            let _dup = b.next();
        }
    }
    out.extend(a.chain(b));
    out
}

impl Debug for Objs {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self).finish()
    }
}

impl<const N: usize> From<[Obj; N]> for Objs {
    fn from(objs: [Obj; N]) -> Self {
        objs.into_iter().collect()
    }
}

impl FromIterator<Obj> for Objs {
    fn from_iter<I: IntoIterator<Item = Obj>>(objs: I) -> Self {
        let mut all: Vec<Obj> = objs.into_iter().collect();
        if !all.is_sorted_by(|before, after| before < after) {
            all.sort_unstable();
            all.dedup();
        }
        Self(all)
    }
}

impl Extend<Obj> for Objs {
    fn extend<I: IntoIterator<Item = Obj>>(&mut self, objs: I) {
        let before = self.0.len();
        self.0.extend(objs);
        if self.0.len() == before.saturating_add(1) {
            if let Some(one) = self.0.pop() {
                let _new = self.insert(one);
            }
            return;
        }
        if !self.0.is_sorted_by(|left, right| left < right) {
            self.0.sort_unstable();
            self.0.dedup();
        }
    }
}

impl<'o> Extend<&'o Obj> for Objs {
    fn extend<I: IntoIterator<Item = &'o Obj>>(&mut self, objs: I) {
        self.extend(objs.into_iter().copied());
    }
}

impl IntoIterator for Objs {
    type Item = Obj;
    type IntoIter = std::vec::IntoIter<Obj>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'o> IntoIterator for &'o Objs {
    type Item = &'o Obj;
    type IntoIter = std::slice::Iter<'o, Obj>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl Held {
    pub(super) fn iter(&self) -> impl Iterator<Item = (&Obj, &bool)> {
        self.0.iter().map(|(obj, twice)| (obj, twice))
    }

    pub(super) fn keys(&self) -> impl Iterator<Item = &Obj> {
        self.0.iter().map(|(obj, _)| obj)
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn get(&self, obj: Obj) -> Option<&bool> {
        let place = self.0.binary_search_by_key(&obj, |(obj, _)| *obj).ok()?;
        self.0.get(place).map(|(_, twice)| twice)
    }

    pub(super) fn contains_key(&self, obj: Obj) -> bool {
        self.get(obj).is_some()
    }

    /// Adds `obj`, held `twice` or as often as it was.
    pub(super) fn hold(&mut self, obj: Obj, twice: bool) {
        match self.0.binary_search_by_key(&obj, |(obj, _)| *obj) {
            Err(place) => self.0.insert(place, (obj, twice)),
            Ok(place) => {
                if let Some((_, known)) = self.0.get_mut(place) {
                    *known |= twice;
                }
            }
        }
    }
}

impl Debug for Held {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl FromIterator<(Obj, bool)> for Held {
    fn from_iter<I: IntoIterator<Item = (Obj, bool)>>(objs: I) -> Self {
        let mut held = Self::default();
        for (obj, twice) in objs {
            held.hold(obj, twice);
        }
        held
    }
}
