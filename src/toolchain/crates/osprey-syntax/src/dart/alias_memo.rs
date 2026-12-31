//! What the scan worked out, for when it is asked again
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_caches::Cache;
use super::alias_heap::{add, Heap};
use super::alias_imports::{Given, Import};
use super::alias_later::Uses;
use super::alias_scan::{Point, Scan, Summary};
use super::alias_seen::Looked;
use super::alias_summaries::Effects;
use super::alias_things::{Held, Obj, Objs, Part, Thing, Things};
use super::alias_told::By;
use super::ast::DartExpr;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// How many functions a call may run for its effect to be remembered.
const FEW: usize = 8;

/// Where a call is made, and what each function it may run finds there: the
/// caller's things are the same for all of them.
pub(super) struct Found<'a> {
    pub(super) at: &'a Point,
    /// Whether what the functions do is remembered.
    pub(super) few: bool,
    pub(super) looked: Looked,
    /// What the call gives, once what it made before is told from what it makes.
    pub(super) older: Option<Given>,
    /// What things hold by then, and what is known of them.
    pub(super) aged: Option<(Point, Looked)>,
}

impl<'a> Found<'a> {
    pub(super) fn at(at: &'a Point, functions: usize) -> Self {
        Self {
            at,
            few: functions <= FEW,
            looked: Looked::default(),
            older: None,
            aged: None,
        }
    }

    /// What things hold once `site` has run again.
    pub(super) fn aged(&mut self, things: &mut Things, site: usize) -> &mut (Point, Looked) {
        self.aged.get_or_insert_with(|| {
            let mut at = self.at.clone();
            at.heap.age(things, site);
            (at, Looked::default())
        })
    }

    /// What things hold before the call, or, if it `ages` what it made before,
    /// by then; and what is known of them.
    pub(super) fn looks(
        &mut self,
        things: &mut Things,
        site: usize,
        ages: bool,
    ) -> (&Point, &mut Looked) {
        if ages {
            let (at, looked) = self.aged(things, site);
            (at, looked)
        } else {
            (self.at, &mut self.looked)
        }
    }
}

/// What is asked again and again, and was worked out before.
#[derive(Default)]
pub(super) struct Memo {
    /// What the last calls did, for when things are held the same way again.
    pub(super) effects: Effects,
    /// Which names each piece of the program uses.
    pub(super) uses: Uses,
    /// What the scan did so far, for the test that nothing is done twice.
    #[cfg(test)]
    pub(super) work: Work,
}

/// The work of a scan: each function scanned and each literal run, in order.
#[cfg(test)]
#[derive(Debug, Default)]
pub(super) struct Work {
    pub(super) scans: Vec<usize>,
    /// By the site of the literal.
    pub(super) runs: Vec<usize>,
    /// How many cell puts `put_all` performed across all calls.
    pub(super) puts: usize,
    /// How many summary applications `apply` ran across all calls.
    pub(super) applies: usize,
    /// How many changes were compared with others to find those alike.
    pub(super) compared: usize,
}

/// What a call puts in one part of one thing, after merging duplicate targets (#973).
pub(super) struct Store {
    pub(super) of: Obj,
    pub(super) part: Part,
    pub(super) objs: Held,
    pub(super) alone: bool,
}

/// One way a function ends: what it adds to what things hold.
#[derive(Default)]
pub(super) struct Way {
    /// Whether the call makes what an earlier one there made too.
    pub(super) ages: bool,
    pub(super) stores: Vec<Store>,
    pub(super) fields: Vec<(Obj, Rc<str>)>,
    pub(super) names: Vec<(String, Objs)>,
    pub(super) many: Objs,
    pub(super) escaped: Objs,
    pub(super) kept: Objs,
}

impl Way {
    pub(super) fn add_to(&self, things: &Things, heap: &mut Heap) {
        for (name, objs) in &self.names {
            if let Some(held) = heap.names.get_mut(name) {
                held.union_with(objs);
            }
        }
        add(&mut heap.many, &self.many);
        add(&mut heap.escaped, &self.escaped);
        heap.keep(things, &self.kept);
    }
}

/// Merged stores and side-effects collected from one summary heap (#973).
pub(super) struct BuiltStores {
    pub(super) stores: Vec<Store>,
    pub(super) fields: Vec<(Obj, Rc<str>)>,
    pub(super) kept: Objs,
    pub(super) many: Objs,
}

/// Collects and merges duplicate `(holder, part)` stores from one summary heap (#973).
#[derive(Default)]
pub(super) struct StoreBuilder {
    merged: BTreeMap<(Obj, Part), (Held, bool)>,
    fields: BTreeSet<(Obj, Rc<str>)>,
    kept: Objs,
    many: Objs,
}

impl StoreBuilder {
    /// Adds stores into every object of `targets` for `part`.
    pub(super) fn push(
        &mut self,
        things: &mut Things,
        targets: impl Iterator<Item = Obj>,
        part: &Part,
        objs: &Objs,
        field_one: bool,
    ) {
        for of in targets {
            self.push_one(things, of, part, objs, field_one);
        }
    }

    fn push_one(
        &mut self,
        things: &mut Things,
        of: Obj,
        part: &Part,
        objs: &Objs,
        field_one: bool,
    ) {
        let holder = things.holder(of, part);
        if let Part::Field(name) = part {
            let _new = self.fields.insert((holder, Rc::clone(name)));
        }
        if things.is_unfollowed(part) {
            return self.keep_known(things, objs);
        }
        let alone = field_one && things.is_single(of) && holder == of;
        self.merge_cell(things, (holder, part.clone()), objs, alone);
    }

    fn keep_known(&mut self, things: &Things, objs: &Objs) {
        let known = objs
            .iter()
            .copied()
            .filter(|obj| !matches!(things.root(*obj), Thing::World | Thing::This));
        self.kept.extend(known);
    }

    fn merge_cell(&mut self, things: &Things, key: (Obj, Part), objs: &Objs, alone: bool) {
        if alone {
            let held = objs.iter().map(|obj| (*obj, false)).collect();
            let _prev = self.merged.insert(key, (held, true));
            return;
        }
        let is_item = key.1 == Part::Item;
        let (held, _) = self.merged.entry(key).or_default();
        for obj in objs {
            let twice = is_item && things.is_single(*obj) && held.contains_key(*obj);
            if twice {
                let _new = self.many.insert(*obj);
            }
            held.hold(*obj, twice);
        }
    }

    pub(super) fn finish(self) -> BuiltStores {
        let stores = self
            .merged
            .into_iter()
            .map(|((of, part), (objs, alone))| Store {
                of,
                part,
                objs,
                alone,
            })
            .collect();
        BuiltStores {
            stores,
            fields: self.fields.into_iter().collect(),
            kept: self.kept,
            many: self.many,
        }
    }
}

struct RunTarget<'p, 'g> {
    id: usize,
    again: bool,
    summary: Rc<Summary>,
    given: Cow<'g, Given>,
    name: &'p str,
    cache: Option<Cache<'p>>,
}

impl<'p> Scan<'p> {
    /// Runs one of `functions` at `node`; which one cannot be told.
    pub(super) fn run_any(
        &mut self,
        functions: &[usize],
        given: &Given,
        node: &DartExpr,
        sure: bool,
        at: &mut Point,
    ) -> Objs {
        let site = self.ran_at(node);
        let (targets, has_noop) = self.collect_targets(functions, given, site);
        let (answers, mut ways) = self.run_targets(targets, site, sure, at);
        if has_noop {
            ways.push(at.clone());
        }
        at.reached &= functions.is_empty() || !ways.is_empty();
        self.go_on(node, ways, at);
        answers
    }

    fn run_targets(
        &mut self,
        targets: Vec<RunTarget<'p, '_>>,
        site: usize,
        sure: bool,
        at: &Point,
    ) -> (Objs, Vec<Point>) {
        let mut answers = Objs::new();
        let mut ways = Vec::new();
        let mut found = Found::at(at, targets.len());
        for target in targets {
            let (objs, left) = self.apply_target(&target, site, sure, &mut found);
            answers.union_with(&objs);
            ways.extend(left);
        }
        (answers, ways)
    }

    fn apply_target(
        &mut self,
        target: &RunTarget<'p, '_>,
        site: usize,
        sure: bool,
        found: &mut Found<'_>,
    ) -> (Objs, Vec<Point>) {
        let import = Import::of_function(&target.summary.opened, &target.given, site);
        let by = By::Call {
            function: target.name,
            sure,
            cache: target.cache,
        };
        self.apply(Some(target.id), &target.summary, import, by, found)
    }

    fn collect_targets<'g>(
        &mut self,
        functions: &[usize],
        given: &'g Given,
        site: usize,
    ) -> (Vec<RunTarget<'p, 'g>>, bool) {
        let (mut targets, mut has_noop) = (Vec::new(), false);
        let mut applied = self.since.applied.contains(&site);
        for &id in functions {
            self.called_here(id);
            applied = self.collect_one(id, given, site, applied, &mut targets, &mut has_noop);
        }
        (targets, has_noop)
    }

    fn collect_one<'g>(
        &mut self,
        id: usize,
        given: &'g Given,
        site: usize,
        applied: bool,
        targets: &mut Vec<RunTarget<'p, 'g>>,
        has_noop: &mut bool,
    ) -> bool {
        if let Some(target) = self.target_of(id, given, applied) {
            push_unique_target(targets, target);
            return true;
        }
        *has_noop = true;
        applied || self.note_noop(id, site, targets.is_empty())
    }

    fn note_noop(&mut self, id: usize, site: usize, before_active: bool) -> bool {
        if self.known.get(id).is_none() {
            return false;
        }
        if before_active {
            let _new = self.since.applied.insert(site);
        }
        true
    }

    fn target_of<'g>(
        &mut self,
        id: usize,
        given: &'g Given,
        again: bool,
    ) -> Option<RunTarget<'p, 'g>> {
        let (function, summary) = (self.project.functions.get(id)?, self.known.get(id)?);
        let summary = (!is_noop(summary)).then(|| Rc::clone(summary))?;
        let given = self.with_defaults(function.params, given);
        let (name, cache) = (function.name.as_str(), self.project.cache(function));
        Some(RunTarget {
            id,
            again,
            summary,
            given,
            name,
            cache,
        })
    }

    pub(super) fn run(
        &mut self,
        id: usize,
        given: &Given,
        site: usize,
        sure: bool,
        found: &mut Found<'_>,
    ) -> (Objs, Vec<Point>) {
        self.called_here(id);
        let Some(target) = self.any_target(id, given) else {
            return (Objs::new(), vec![found.at.clone()]);
        };
        self.apply_target(&target, site, sure, found)
    }

    fn any_target<'g>(&mut self, id: usize, given: &'g Given) -> Option<RunTarget<'p, 'g>> {
        let (function, summary) = (self.project.functions.get(id)?, self.known.get(id)?);
        let (summary, given) = (
            Rc::clone(summary),
            self.with_defaults(function.params, given),
        );
        let (name, cache) = (function.name.as_str(), self.project.cache(function));
        Some(RunTarget {
            id,
            again: false,
            summary,
            given,
            name,
            cache,
        })
    }
}

fn push_unique_target<'p, 'g>(targets: &mut Vec<RunTarget<'p, 'g>>, target: RunTarget<'p, 'g>) {
    if !targets.iter().any(|prev| same_target(prev, &target)) {
        targets.push(target);
    }
}

fn same_target(left: &RunTarget<'_, '_>, right: &RunTarget<'_, '_>) -> bool {
    left.again == right.again
        && left.name == right.name
        && left.cache.map(Cache::parts) == right.cache.map(Cache::parts)
        && left.given == right.given
        && (Rc::ptr_eq(&left.summary, &right.summary) || *left.summary == *right.summary)
}

fn is_noop(summary: &Summary) -> bool {
    summary.changes.is_empty()
        && summary.apart.is_empty()
        && summary.answers.is_empty()
        && summary.thrown.is_empty()
        && summary.thrown_heaps.is_empty()
        && summary.opened.is_empty()
        && summary.heaps.len() == 1
        && summary
            .heaps
            .first()
            .is_some_and(|heap| *heap == Heap::default())
}
