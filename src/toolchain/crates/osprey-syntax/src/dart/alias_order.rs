//! In which order the functions of a project are scanned
//! ([FLAVOR-DART-COLLECTION-ALIASES]). A function comes after all it calls, so
//! that one scan is enough unless it calls itself in the end.
use std::collections::BTreeSet;

/// For each function, whom it comes after: those with a smaller number, and
/// maybe those with the same, which call each other.
pub(super) fn ranks(callers: &[BTreeSet<usize>]) -> Vec<usize> {
    let called = called_by(callers);
    let callers = callers.iter().map(|own| own.iter().copied().collect());
    let callers: Vec<Vec<usize>> = callers.collect();
    let mut seen = vec![false; callers.len()];
    let mut left = Vec::new();
    for function in 0..callers.len() {
        left.extend(reached(function, &callers, &mut seen));
    }
    let mut seen = vec![false; callers.len()];
    let left = left.into_iter().rev();
    let groups = left.map(|function| reached(function, &called, &mut seen));
    numbered(groups, callers.len())
}

/// The number of its group for each of `count` functions.
fn numbered(groups: impl Iterator<Item = Vec<usize>>, count: usize) -> Vec<usize> {
    let mut ranks = vec![0; count];
    let numbers = groups.enumerate();
    for (rank, one) in numbers.flat_map(|(rank, all)| all.into_iter().map(move |one| (rank, one))) {
        if let Some(own) = ranks.get_mut(one) {
            *own = rank;
        }
    }
    ranks
}

/// The functions that each function calls.
fn called_by(callers: &[BTreeSet<usize>]) -> Vec<Vec<usize>> {
    let mut called = vec![Vec::new(); callers.len()];
    for (function, callers) in callers.iter().enumerate() {
        for caller in callers {
            if let Some(called) = called.get_mut(*caller) {
                called.push(function);
            }
        }
    }
    called
}

/// What can be come to from `start` by `next` and was not `seen` before, each
/// after all that can be come to from it.
fn reached(start: usize, next: &[Vec<usize>], seen: &mut [bool]) -> Vec<usize> {
    let mut done = Vec::new();
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut is_new = |one: &usize| {
        let seen = seen.get_mut(*one);
        seen.is_some_and(|seen| !std::mem::replace(seen, true))
    };
    open.extend(Some(start).filter(&mut is_new).map(|one| (one, 0)));
    while let Some((one, index)) = open.last_mut() {
        let following = next.get(*one).and_then(|next| next.get(*index)).copied();
        *index = index.saturating_add(1);
        if let Some(following) = following {
            open.extend(Some(following).filter(&mut is_new).map(|one| (one, 0)));
        } else {
            done.extend(open.pop().map(|(one, _)| one));
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::ranks;
    use std::collections::BTreeSet;

    /// The ranks where each of `calls` is a caller and what it calls.
    fn of(count: usize, calls: &[(usize, usize)]) -> Vec<usize> {
        let mut callers = vec![BTreeSet::new(); count];
        for (caller, callee) in calls {
            let _new = callers
                .get_mut(*callee)
                .expect("a function")
                .insert(*caller);
        }
        ranks(&callers)
    }

    #[test]
    fn a_function_comes_after_all_it_calls() {
        for calls in [
            vec![(0, 1), (1, 2), (2, 3), (3, 4)],
            vec![(4, 3), (3, 2), (2, 1), (1, 0)],
            vec![(0, 1), (0, 2), (1, 3), (2, 3), (4, 0), (4, 3)],
            vec![],
        ] {
            let ranks = of(5, &calls);
            for (caller, callee) in &calls {
                assert!(
                    ranks.get(*caller) > ranks.get(*callee),
                    "{calls:?} {ranks:?}"
                );
            }
            let different: BTreeSet<_> = ranks.iter().collect();
            assert_eq!(different.len(), 5, "{calls:?} {ranks:?}");
        }
    }

    #[test]
    fn functions_that_call_each_other_come_together() {
        // 1, 2 and 3 call each other, 0 calls them, and they call 4. 5 calls
        // itself only.
        let ranks = of(6, &[(0, 2), (1, 2), (2, 3), (3, 1), (3, 4), (5, 5)]);
        assert_eq!((ranks.get(1), ranks.get(2)), (ranks.get(2), ranks.get(3)));
        assert!(
            ranks.first() > ranks.get(1) && ranks.get(1) > ranks.get(4),
            "{ranks:?}"
        );
        let different: BTreeSet<_> = ranks.iter().collect();
        assert_eq!(different.len(), 4, "{ranks:?}");
    }
}
