//! Where an owner may give its value away [GC-ARC-PERCEUS]
//! (docs/specs/compiler/0018-MemoryManagement.md).
//!
//! An owner's slot holds one reference. It is null on every path that skips
//! the code filling it, such as a binding made in another arm of a `match`,
//! and on every path that already gave the reference away. Clearing a null slot
//! moves nothing: some other owner then frees the value, and whoever received
//! it reads freed memory. So an owner gives its value away only on the path it
//! was made on, and at most once on any path.
use super::Codegen;
use std::collections::{BTreeMap, BTreeSet};

/// Code only some runs of the function reach.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Path {
    id: usize,
    /// One arm of the `match` its parent path is: no run takes two of them.
    arm: bool,
}

/// The paths of the function being lowered.
#[derive(Clone, Default)]
pub(super) struct Paths {
    /// Those open where the lowering is, innermost last.
    open: Vec<Path>,
    entered: usize,
    /// Those each deferred arm exit continues.
    exits: BTreeMap<String, Vec<Path>>,
    /// Those that jump away, by `id`: no run comes out of their end.
    jumped: BTreeSet<usize>,
}

impl Paths {
    fn enter(&mut self, arm: bool) {
        self.entered = self.entered.saturating_add(1);
        let id = self.entered;
        self.open.push(Path { id, arm });
    }

    /// Enter code that may run or be skipped.
    pub(super) fn open(&mut self) {
        self.enter(false);
    }

    pub(super) fn close(&mut self) {
        let _ = self.open.pop();
    }

    /// The path being lowered: `None` where every run of the function goes.
    pub(super) fn here(&self) -> Option<Path> {
        self.open.last().copied()
    }

    /// Whether a run that took `path` can be where the lowering is.
    fn passed(&self, path: &Path) -> bool {
        !self.jumped.contains(&path.id) || self.open.contains(path)
    }

    /// How many paths are open.
    pub(super) fn depth(&self) -> usize {
        self.open.len()
    }

    /// Whether a slot filled on `path` is filled wherever the lowering is.
    pub(super) fn reaches(&self, path: Option<Path>) -> bool {
        path.is_none_or(|path| self.open.contains(&path))
    }
}

/// Where an owner gave its reference away.
#[derive(Clone)]
pub(super) struct Gift {
    at: Vec<Path>,
    /// The path ends there: what was given leaves the function with the run.
    ends: bool,
}

impl Gift {
    pub(super) fn here(paths: &Paths, ends: bool) -> Gift {
        let at = paths.open.clone();
        Gift { at, ends }
    }

    /// Whether some run gives the reference away here and then reaches the
    /// code being lowered.
    pub(super) fn reaches(&self, paths: &Paths) -> bool {
        if !self.at.iter().all(|path| paths.passed(path)) {
            return false;
        }
        let mut pairs = self.at.iter().zip(&paths.open);
        match pairs.find(|(gave, now)| gave != now) {
            Some((gave, now)) => !(self.ends || gave.arm && now.arm),
            None => !self.ends || self.at.len() <= paths.open.len(),
        }
    }
}

/// Lower one arm of the `match` whose path is open.
pub(crate) fn on_an_arm<T>(cg: &mut Codegen, lower: impl FnOnce(&mut Codegen) -> T) -> T {
    cg.arc.paths.enter(true);
    let out = lower(cg);
    cg.arc.paths.close();
    out
}

/// The path being lowered jumps back to a loop or returns from here.
pub(crate) fn jump_away(cg: &mut Codegen) {
    let here = cg.arc.paths.here();
    cg.arc.paths.jumped.extend(here.map(|path| path.id));
}

/// A label for code that continues the path being lowered later on.
pub(crate) fn defer_path(cg: &mut Codegen) -> String {
    let exit = cg.fresh_label();
    let open = cg.arc.paths.open.clone();
    drop(cg.arc.paths.exits.insert(exit.clone(), open));
    exit
}

/// Lower code in the block `exit`, on the path [`defer_path`] left it for.
pub(crate) fn on_deferred_path<T>(
    cg: &mut Codegen,
    exit: &str,
    lower: impl FnOnce(&mut Codegen) -> T,
) -> T {
    let Some(path) = cg.arc.paths.exits.get(exit).cloned() else {
        return lower(cg);
    };
    let outer = std::mem::replace(&mut cg.arc.paths.open, path);
    let out = lower(cg);
    cg.arc.paths.open = outer;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arc::{bind_owned, close_conditional, open_conditional, own, ArcLedger};
    use crate::llty::{LType, Value};

    fn function(name: &str) -> (Codegen, Value) {
        let mut cg = Codegen::new();
        cg.begin_function(name, None);
        (cg, Value::new("%value", LType::Ptr))
    }

    /// The owners of `value` that may give it away where the lowering is.
    fn givers(cg: &Codegen, value: &Value) -> usize {
        let entries = cg.arc.frames.iter().flatten();
        entries
            .filter(|entry| entry.gives(&cg.arc.paths, &value.operand))
            .count()
    }

    /// Lower `arms` arms of one `match`.
    fn arms(cg: &mut Codegen, arms: usize, mut lower: impl FnMut(&mut Codegen, usize)) {
        open_conditional(cg, 0);
        for arm in 0..arms {
            on_an_arm(cg, |cg| lower(cg, arm));
        }
        close_conditional(cg);
    }

    /// The first owner of `value` gives it away here.
    fn give(cg: &mut Codegen, ends: bool) {
        let ArcLedger { frames, paths, .. } = &mut cg.arc;
        let owner = frames.iter_mut().flatten().next();
        drop(owner.map(|owner| owner.give(paths, ends)));
    }

    #[test]
    fn an_owner_made_in_one_arm_gives_its_value_away_only_there() {
        let (mut cg, value) = function("named_in_one_arm");
        arms(&mut cg, 2, |cg, arm| {
            if arm == 0 {
                bind_owned(cg, "again", &value);
                assert_eq!(givers(cg, &value), 1, "the arm that made it");
                arms(cg, 1, |cg, _| {
                    assert_eq!(givers(cg, &value), 1, "code nested in that arm");
                });
            } else {
                assert_eq!(givers(cg, &value), 0, "a sibling arm");
            }
        });
        assert_eq!(givers(&cg, &value), 0, "the code after the arms");
        assert_eq!(cg.arc.frames.iter().flatten().count(), 1, "still released");
    }

    #[test]
    fn an_owner_made_before_the_arms_gives_its_value_away_in_all_of_them() {
        let (mut cg, value) = function("owned_before");
        own(&mut cg, &value);
        arms(&mut cg, 2, |cg, _| assert_eq!(givers(cg, &value), 1));
        assert_eq!(givers(&cg, &value), 1);
    }

    #[test]
    fn a_reference_given_in_one_arm_is_gone_after_the_arms_but_not_in_a_sibling() {
        let (mut cg, value) = function("given_in_one_arm");
        own(&mut cg, &value);
        arms(&mut cg, 2, |cg, arm| {
            assert_eq!(givers(cg, &value), 1, "arm {arm} of the match");
            if arm == 0 {
                arms(cg, 1, |cg, _| give(cg, false));
                assert_eq!(givers(cg, &value), 0, "after the nested match");
                arms(cg, 1, |cg, _| {
                    assert_eq!(givers(cg, &value), 0, "a later match");
                });
            }
        });
        assert_eq!(givers(&cg, &value), 0, "after the match");
    }

    #[test]
    fn a_path_that_ends_leaves_the_owner_to_the_others() {
        let (mut cg, value) = function("given_and_ended");
        own(&mut cg, &value);
        arms(&mut cg, 2, |cg, arm| {
            assert_eq!(givers(cg, &value), 1, "arm {arm} of the match");
            if arm == 0 {
                give(cg, true);
                assert_eq!(givers(cg, &value), 0, "a second hand-over on the way out");
            }
        });
        assert_eq!(givers(&cg, &value), 1, "no run that gave it gets here");
    }

    #[test]
    fn an_arm_that_jumps_back_leaves_the_owner_to_the_code_after_the_match() {
        let (mut cg, value) = function("jumped");
        own(&mut cg, &value);
        arms(&mut cg, 2, |cg, arm| {
            assert_eq!(givers(cg, &value), 1, "arm {arm} of the match");
            if arm == 0 {
                arms(cg, 1, |cg, _| give(cg, false));
                jump_away(cg);
                assert_eq!(givers(cg, &value), 0, "still on the way to the jump");
            }
        });
        assert_eq!(givers(&cg, &value), 1);
    }

    #[test]
    fn a_deferred_exit_continues_its_own_arm() {
        let (mut cg, value) = function("deferred");
        let mut exits = Vec::new();
        open_conditional(&mut cg, 0);
        for arm in 0..2 {
            exits.push(on_an_arm(&mut cg, |cg| {
                if arm == 0 {
                    own(cg, &value);
                }
                defer_path(cg)
            }));
        }
        let owned: Vec<usize> = exits
            .iter()
            .map(|exit| on_deferred_path(&mut cg, exit, |cg| givers(cg, &value)))
            .collect();
        assert_eq!(owned, [1, 0]);
        assert_eq!(givers(&cg, &value), 0, "the join before it merges them");
        close_conditional(&mut cg);
    }

    #[test]
    fn a_conditional_region_is_a_path_until_it_closes() {
        let (mut cg, value) = function("conditional");
        open_conditional(&mut cg, 0);
        bind_owned(&mut cg, "again", &value);
        assert_eq!(givers(&cg, &value), 1);
        close_conditional(&mut cg);
        assert_eq!(givers(&cg, &value), 0);
        own(&mut cg, &value);
        open_conditional(&mut cg, 0);
        let entries = cg.arc.frames.iter_mut().flatten();
        let newest = entries.last();
        drop(newest.map(|owner| owner.give(&cg.arc.paths, false)));
        close_conditional(&mut cg);
        open_conditional(&mut cg, 0);
        assert_eq!(givers(&cg, &value), 0, "both regions can run");
        close_conditional(&mut cg);
    }
}
