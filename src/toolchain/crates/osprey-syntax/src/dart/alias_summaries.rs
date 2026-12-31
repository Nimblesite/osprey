//! What running a function does to what it is given
//! ([FLAVOR-DART-COLLECTION-ALIASES]): its summary, as things of the call. Loops
//! in loops come to one call again and again, so what it does is worked out once
//! and then only repeated, as long as what that depends on is held the same.
use super::alias_elsewhere::Away;
use super::alias_events::Event;
use super::alias_heap::Heap;
use super::alias_imports::{Given, Import};
pub(super) use super::alias_memo::Found;
use super::alias_memo::{BuiltStores, Store, StoreBuilder, Way};
use super::alias_resizes::Touched;
use super::alias_scan::{Point, Scan, Summary};
use super::alias_seen::Seen;
use super::alias_things::{Obj, Objs, Part, Thing};
use super::alias_told::{Act, By, Place};
use super::alias_wording::kept_refusal;
use osprey_ast::fast_hash::FastMap;
use std::rc::Rc;

/// How many ways to one call are remembered: those of a loop in a loop.
const REMEMBERED: usize = 16;

/// What a function changes, and what it reads after that through another name.
struct Apart {
    changed: Objs,
    /// What it reads, once that is asked for.
    read: Option<Objs>,
}

/// What a call of a function does.
#[derive(Default)]
pub(super) struct Effect {
    summary: Rc<Summary>,
    given: Given,
    /// Whether an earlier call was made there.
    again: bool,
    /// What things held, as far as the rest depends on it, and what they held
    /// once those an earlier call made were told apart.
    seen: Seen,
    seen_aged: Seen,
    places: Vec<Place>,
    /// What of its caller's collections it changes.
    touched: Touched,
    apart: Vec<Apart>,
    answers: Objs,
    ways: Vec<Way>,
    thrown: Objs,
    thrown_ways: Vec<Way>,
}

/// The effects of the last calls, by the call and the function.
pub(super) type Effects = FastMap<(usize, usize), Vec<Effect>>;

impl Effect {
    /// Notes what the call saw, by which it is known again.
    fn saw(&mut self, found: &Found<'_>) {
        self.seen = Seen::of(&found.looked, &found.at.heap.cells);
        if let Some((at, looked)) = &found.aged {
            self.seen_aged = Seen::of(looked, &at.heap.cells);
        }
    }
}

impl Scan<'_> {
    /// Does what `summary` says, and answers what the call does and each way on
    /// from it. `function` is the one it is of, unless that is a literal.
    pub(super) fn apply(
        &mut self,
        function: Option<usize>,
        summary: &Rc<Summary>,
        import: Import<'_>,
        by: By<'_>,
        found: &mut Found<'_>,
    ) -> (Objs, Vec<Point>) {
        #[cfg(test)]
        {
            self.memo.work.applies = self.memo.work.applies.saturating_add(1);
        }
        let site = import.site;
        let again = !self.since.applied.insert(site);
        let key = function.filter(|_| found.few).map(|id| (site, id));
        let effects = key.and_then(|key| self.memo.effects.remove(&key));
        let mut effects = effects.unwrap_or_default();
        effects.retain(|effect| Rc::ptr_eq(&effect.summary, summary));
        let known = effects.iter_mut().position(|effect| {
            effect.again == again
                && effect.given == *import.given
                && self.is_same(effect, site, found)
        });
        let (effect, mut ways, thrown) = match known {
            Some(known) => self.replay_effect(effects.remove(known), found, site),
            None => self.effect(summary, import, again, found),
        };
        self.tell(&effect, by, found.at);
        let act = Act { by, pos: self.near };
        for at in &mut ways {
            self.touch_all(&effect.touched, &effect.places, act, at);
        }
        self.apply_thrown(&effect, thrown, act);
        let answers = effect.answers.clone();
        if let Some(key) = key {
            effects.truncate(REMEMBERED.saturating_sub(1));
            effects.insert(0, effect);
            let _none = self.memo.effects.insert(key, effects);
        }
        (answers, ways)
    }

    fn replay_effect(
        &mut self,
        effect: Effect,
        found: &mut Found<'_>,
        site: usize,
    ) -> (Effect, Vec<Point>, Vec<Point>) {
        let ways = effect
            .ways
            .iter()
            .map(|way| self.left_by(way, found, site))
            .collect();
        let thrown = effect
            .thrown_ways
            .iter()
            .map(|way| self.left_by(way, found, site))
            .collect();
        (effect, ways, thrown)
    }

    fn apply_thrown(&mut self, effect: &Effect, thrown: Vec<Point>, act: Act<'_>) {
        for mut at in thrown {
            self.touch_all(&effect.touched, &effect.places, act, &mut at);
            self.threw(&effect.thrown, &at);
        }
    }

    /// Whether things hold the same as for `effect`, as far as that depends on it.
    fn is_same(&mut self, effect: &mut Effect, site: usize, found: &mut Found<'_>) -> bool {
        if !effect.seen.is_in(&found.at.heap.cells) {
            return false;
        }
        self.read_apart(effect, site, found);
        let any_ages = effect
            .ways
            .iter()
            .chain(&effect.thrown_ways)
            .any(|way| way.ages);
        !any_ages
            || effect
                .seen_aged
                .is_in(&found.aged(&mut self.things, site).0.heap.cells)
    }

    /// Finds what a function reads, where only this scan asks for it.
    fn read_apart(&mut self, effect: &mut Effect, site: usize, found: &mut Found<'_>) {
        let summary = Rc::clone(&effect.summary);
        for (apart, read) in effect.apart.iter_mut().zip(summary.apart.values()) {
            if apart.read.is_none() && self.asks_what_is_read(&apart.changed) {
                let mut import = Import::of_function(&summary.opened, &effect.given, site);
                import.looked = std::mem::take(&mut found.looked);
                apart.read = Some(self.all_imported(read, &mut import, found.at));
                found.looked = import.looked;
                effect.seen.add(&found.looked, &found.at.heap.cells);
            }
        }
    }

    /// Notes what the call changes, and refuses that when something else would
    /// not see it.
    fn tell(&mut self, effect: &Effect, by: By<'_>, at: &Point) {
        for apart in &effect.apart {
            self.tell_apart(apart, by, at);
        }
        self.changes_all(&effect.places, by, at);
    }

    /// Works out what a call does, and what things hold after each way.
    fn effect(
        &mut self,
        summary: &Rc<Summary>,
        mut import: Import<'_>,
        again: bool,
        found: &mut Found<'_>,
    ) -> (Effect, Vec<Point>, Vec<Point>) {
        import.looked = std::mem::take(&mut found.looked);
        let mut effect = self.call_changes(summary, &mut import, again, found.at);
        found.looked = std::mem::take(&mut import.looked);
        let (ways, thrown) = self.call_leaves(&mut effect, import, found);
        if found.few {
            effect.saw(found);
        }
        (effect, ways, thrown)
    }

    /// What a call changes, before any way on from it is known.
    fn call_changes(
        &mut self,
        summary: &Rc<Summary>,
        import: &mut Import<'_>,
        again: bool,
        at: &Point,
    ) -> Effect {
        Effect {
            summary: Rc::clone(summary),
            given: import.given.clone(),
            again,
            places: self.places(summary, import, at),
            touched: self.touched_by(summary, import, at),
            apart: self.apart(summary, import, at),
            ..Effect::default()
        }
    }

    /// Whether the call may answer with something that it makes.
    fn answers_anew(&self, answers: &Objs, import: &mut Import<'_>) -> bool {
        let mut answers = answers.iter();
        answers.any(|obj| import.makes(&self.things, *obj))
    }

    /// Adds each way on from the call to `effect`, and answers what things hold
    /// after it (normal exits and uncaught throws).
    fn call_leaves(
        &mut self,
        effect: &mut Effect,
        mut import: Import<'_>,
        found: &mut Found<'_>,
    ) -> (Vec<Point>, Vec<Point>) {
        let sum = Rc::clone(&effect.summary);
        let new = self.answers_anew(&sum.answers, &mut import)
            || self.answers_anew(&sum.thrown, &mut import);
        let old = found.older.take();
        let old = old.unwrap_or_else(|| import.given.aged(&mut self.things, import.site));
        let ways = self.call_ways(effect, (new, false), (&mut import, &old), found);
        let thrown = self.call_ways(effect, (new, true), (&mut import, &old), found);
        found.older = Some(old);
        (ways, thrown)
    }

    fn call_ways(
        &mut self,
        effect: &mut Effect,
        (is_new, is_thrown): (bool, bool),
        (import, older): (&mut Import<'_>, &Given),
        found: &mut Found<'_>,
    ) -> Vec<Point> {
        let sum = Rc::clone(&effect.summary);
        let heaps = summary_heaps(&sum, is_thrown);
        let mut out = Vec::with_capacity(heaps.len());
        for heap in heaps {
            let ages = effect.again && (is_new || import.makes_any(&self.things, heap));
            let own = import.within(if ages { older } else { import.given });
            out.push(self.way(effect, (heap, ages, is_thrown), own, found));
        }
        out
    }

    /// Adds the way on that leaves `heap`, and `ages` what an earlier call made.
    fn way(
        &mut self,
        effect: &mut Effect,
        (heap, ages, is_thrown): (&Heap, bool, bool),
        mut import: Import<'_>,
        found: &mut Found<'_>,
    ) -> Point {
        let (at, looked) = found.looks(&mut self.things, import.site, ages);
        import.looked = std::mem::take(looked);
        let out = summary_out(&effect.summary, is_thrown);
        let imported = self.all_imported(out, &mut import, at);
        let (left, mut way) = self.way_left(heap, &mut import, at);
        way.ages = ages;
        record_way(effect, is_thrown, imported, way);
        *looked = import.looked;
        left
    }

    /// What things hold on the way that leaves `heap`.
    fn way_left(&mut self, heap: &Heap, import: &mut Import<'_>, at: &Point) -> (Point, Way) {
        let mut left = at.clone();
        let built = self.stores(heap, import, at);
        let mut way = Way {
            stores: built.stores,
            fields: built.fields,
            ..Way::default()
        };
        self.put_all(&way.stores, &way.fields, &mut left.heap);
        self.names_left(heap, &mut way, import, at);
        way.kept.union_with(&built.kept);
        way.many.union_with(&built.many);
        way.add_to(&self.things, &mut left.heap);
        (left, way)
    }

    /// What a call that left things as `heap` puts in the parts of things,
    /// merged by resolved `(holder, part)` (#973).
    fn stores(&mut self, heap: &Heap, import: &mut Import<'_>, at: &Point) -> BuiltStores {
        let mut builder = StoreBuilder::default();
        for ((of, part), held) in heap.cells.iter() {
            let into = self.imported(*of, import, at);
            let objs = self.store_values((*of, part), held, import, at);
            let field_one = matches!(part, Part::Field(_)) && into.is_one();
            builder.push(
                &mut self.things,
                into.iter().copied(),
                part,
                &objs,
                field_one,
            );
        }
        builder.finish()
    }

    fn store_values(
        &mut self,
        (of, part): (Obj, &Part),
        held: &super::alias_things::Held,
        import: &mut Import<'_>,
        at: &Point,
    ) -> Objs {
        // What an item of `of` was before is still there.
        let start = |obj: &Obj| {
            *part == Part::Item
                && matches!(self.things.get(*obj), Thing::Part(from, Part::Item) if *from == of)
        };
        let new: Vec<Obj> = held.keys().filter(|obj| !start(obj)).copied().collect();
        let objs = self.all_imported(&new, import, at);
        if *part == Part::Reads {
            self.read_through(&objs, at)
        } else {
            objs
        }
    }

    /// What it adds to what names hold, and to what outlives the caller.
    fn names_left(&mut self, heap: &Heap, way: &mut Way, import: &mut Import<'_>, at: &Point) {
        for (name, objs) in heap.names.iter() {
            let objs = self.all_imported(objs, import, at);
            way.names.push((name.clone(), objs));
        }
        way.many = self.all_imported(&*heap.many, import, at);
        way.escaped = self.all_imported(&*heap.escaped, import, at);
        way.kept = self.all_imported(&*heap.kept, import, at);
    }

    /// What things hold after a call that ended this `way`.
    fn left_by(&mut self, way: &Way, found: &mut Found<'_>, site: usize) -> Point {
        let mut left = if way.ages {
            found.aged(&mut self.things, site).0.clone()
        } else {
            found.at.clone()
        };
        self.put_all(&way.stores, &way.fields, &mut left.heap);
        way.add_to(&self.things, &mut left.heap);
        left
    }

    fn put_all(&mut self, stores: &[Store], fields: &[(Obj, Rc<str>)], heap: &mut Heap) {
        for (holder, name) in fields {
            let _known = self
                .stored
                .entry((*holder, name.to_string()))
                .or_insert(self.near);
        }
        for store in stores {
            #[cfg(test)]
            {
                self.memo.work.puts = self.memo.work.puts.saturating_add(1);
            }
            let part = store.part.clone();
            heap.put_held(&mut self.things, store.of, part, &store.objs, store.alone);
        }
    }

    /// What a function changes and then reads through another name, when a call
    /// may give it one collection twice.
    fn apart(&mut self, summary: &Summary, import: &mut Import<'_>, at: &Point) -> Vec<Apart> {
        let mut all = Vec::new();
        for (changed, read) in &summary.apart {
            let changed = self.imported(*changed, import, at).objs();
            let asked = self.asks_what_is_read(&changed);
            all.push(Apart {
                read: asked.then(|| self.all_imported(read, import, at)),
                changed,
            });
        }
        all
    }

    /// Most calls change nothing the caller was given.
    fn asks_what_is_read(&self, changed: &Objs) -> bool {
        self.reporting || changed.iter().any(|obj| self.things.is_given(*obj))
    }

    /// Refuses a call that gives a function one collection twice, when the
    /// function changes it through one and reads it through the other.
    fn tell_apart(&mut self, apart: &Apart, by: By<'_>, at: &Point) {
        let Some(read) = apart
            .read
            .as_ref()
            .filter(|_| self.asks_what_is_read(&apart.changed))
        else {
            return;
        };
        if let By::Call { function, .. } = by
            && self.reporting
            && self.quiet == 0
        {
            self.refuse_apart((&apart.changed, read), function, by, at);
        }
        self.record_apart(&apart.changed, read);
    }

    fn record_apart(&mut self, changed: &Objs, read: &Objs) {
        let is_given = |obj: &Obj| self.things.is_given(*obj);
        let given: Vec<_> = changed.iter().copied().filter(is_given).collect();
        if given.is_empty() {
            return;
        }
        let read: Objs = read
            .iter()
            .copied()
            .filter(|o| self.may_be_given(*o))
            .collect();
        if !read.is_empty() {
            self.happened(Event::Apart(given, read), None);
        }
    }

    /// Refuses the call of `function` if what it `changed` may be what it `read`.
    fn refuse_apart(
        &mut self,
        (changed, read): (&Objs, &Objs),
        function: &str,
        by: By<'_>,
        at: &Point,
    ) {
        if self.may_meet(changed, read, at) {
            self.refuse_call(self.apart_refusal(changed, function, by), self.near);
            return;
        }
        let touched = self.touched_by_any(changed, at);
        if self.may_meet(&touched, read, at) {
            self.refuse_call(kept_refusal(function), self.near);
        }
    }

    /// Whether one of `some` may be one of `others`, for all that is known.
    fn may_meet(&self, some: &Objs, others: &Objs, at: &Point) -> bool {
        if some.is_empty() || others.is_empty() {
            return false;
        }
        let away = Away::default();
        let some = self.with_any(some);
        at.heap.meeting(&self.things, &away, &some).is_with(others)
    }

    /// Whether `obj` may be a collection the caller has.
    pub(super) fn may_be_given(&self, obj: Obj) -> bool {
        self.things.is_given(obj)
            && !matches!(self.things.get(obj), Thing::World | Thing::This)
            && !self.things.is_object(obj)
            && !self.object_params.contains(obj)
    }
}

fn summary_heaps(summary: &Summary, is_thrown: bool) -> &[Heap] {
    if is_thrown {
        &summary.thrown_heaps
    } else {
        &summary.heaps
    }
}

fn summary_out(summary: &Summary, is_thrown: bool) -> &Objs {
    if is_thrown {
        &summary.thrown
    } else {
        &summary.answers
    }
}

fn record_way(effect: &mut Effect, is_thrown: bool, imported: Objs, way: Way) {
    if is_thrown {
        effect.thrown.extend(imported);
        effect.thrown_ways.push(way);
    } else {
        effect.answers.extend(imported);
        effect.ways.push(way);
    }
}
