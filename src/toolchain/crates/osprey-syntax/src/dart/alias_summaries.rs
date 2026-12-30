//! What running a function does to what it is given
//! ([FLAVOR-DART-COLLECTION-ALIASES]): its summary, as things of the call. Loops
//! in loops come to one call again and again, so what it does is worked out once
//! and then only repeated, as long as what that depends on is held the same.
use super::alias_elsewhere::Away;
use super::alias_events::Event;
use super::alias_heap::{add, Heap};
use super::alias_imports::{Given, Import, Meant};
use super::alias_resizes::Touched;
use super::alias_scan::{Point, Scan, Summary};
use super::alias_seen::{Looked, Seen};
use super::alias_things::{Obj, Objs, Part, Thing, Things};
use super::alias_told::{Act, By, Place};
use super::alias_wording::kept_refusal;
use super::ast::DartExpr;
use osprey_ast::fast_hash::FastMap;
use std::rc::Rc;

/// How many ways to one call are remembered: those of a loop in a loop.
const REMEMBERED: usize = 16;
/// How many functions a call may run for that. With more, what each of them does
/// is seldom asked again.
const FEW: usize = 8;

/// What a function changes, and what it reads after that through another name.
struct Apart {
    changed: Objs,
    /// What it reads, once that is asked for.
    read: Option<Objs>,
}

/// What a function puts in a part of things.
struct Store {
    into: Meant,
    part: Part,
    objs: Objs,
}

/// One way a function ends: what it adds to what things hold.
#[derive(Default)]
struct Way {
    /// Whether the call makes what an earlier one there made too.
    ages: bool,
    stores: Vec<Store>,
    names: Vec<(String, Objs)>,
    many: Objs,
    escaped: Objs,
    kept: Objs,
}

impl Way {
    fn add_to(&self, things: &Things, heap: &mut Heap) {
        for (name, objs) in &self.names {
            if let Some(held) = heap.names.get_mut(name) {
                held.extend(objs);
            }
        }
        add(&mut heap.many, &self.many);
        add(&mut heap.escaped, &self.escaped);
        heap.keep(things, &self.kept);
    }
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
}

/// The effects of the last calls, by the call and the function.
pub(super) type Effects = FastMap<(usize, usize), Vec<Effect>>;

/// Where a call is made, and what each function it may run finds there: the
/// caller's things are the same for all of them.
pub(super) struct Found<'a> {
    at: &'a Point,
    /// Whether what the functions do is remembered.
    few: bool,
    looked: Looked,
    /// What the call gives, once what it made before is told from what it makes.
    older: Option<Given>,
    /// What things hold by then, and what is known of them.
    aged: Option<(Point, Looked)>,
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
    fn aged(&mut self, things: &mut Things, site: usize) -> &mut (Point, Looked) {
        self.aged.get_or_insert_with(|| {
            let mut at = self.at.clone();
            at.heap.age(things, site);
            (at, Looked::default())
        })
    }

    /// What things hold before the call, or, if it `ages` what it made before,
    /// by then; and what is known of them.
    fn looks(&mut self, things: &mut Things, site: usize, ages: bool) -> (&Point, &mut Looked) {
        if ages {
            let (at, looked) = self.aged(things, site);
            (at, looked)
        } else {
            (self.at, &mut self.looked)
        }
    }
}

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
        let (effect, mut ways) = match known {
            Some(known) => {
                let effect = effects.remove(known);
                let ways = effect.ways.iter();
                let ways = ways.map(|way| self.left_by(way, found, site)).collect();
                (effect, ways)
            }
            None => self.effect(summary, import, again, found),
        };
        self.tell(&effect, by, found.at);
        let act = Act { by, pos: self.near };
        for at in &mut ways {
            self.touch_all(&effect.touched, &effect.places, act, at);
        }
        let answers = effect.answers.clone();
        if let Some(key) = key {
            effects.truncate(REMEMBERED.saturating_sub(1));
            effects.insert(0, effect);
            let _none = self.memo.effects.insert(key, effects);
        }
        (answers, ways)
    }

    /// Whether things hold the same as for `effect`, as far as that depends on it.
    fn is_same(&mut self, effect: &mut Effect, site: usize, found: &mut Found<'_>) -> bool {
        if !effect.seen.is_in(&found.at.heap.cells) {
            return false;
        }
        self.read_apart(effect, site, found);
        !effect.ways.iter().any(|way| way.ages)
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
    ) -> (Effect, Vec<Point>) {
        import.looked = std::mem::take(&mut found.looked);
        let mut effect = self.call_changes(summary, &mut import, again, found.at);
        found.looked = std::mem::take(&mut import.looked);
        let ways = self.call_leaves(&mut effect, import, found);
        if found.few {
            effect.saw(found);
        }
        (effect, ways)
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
    /// after it.
    fn call_leaves(
        &mut self,
        effect: &mut Effect,
        mut import: Import<'_>,
        found: &mut Found<'_>,
    ) -> Vec<Point> {
        let summary = Rc::clone(&effect.summary);
        let is_new = self.answers_anew(&summary.answers, &mut import);
        // What it makes is told from what an earlier call made there.
        let older = found.older.take();
        let older = older.unwrap_or_else(|| import.given.aged(&mut self.things, import.site));
        let way = |heap| {
            let ages = effect.again && (is_new || import.makes_any(&self.things, heap));
            let own = import.within(if ages { &older } else { import.given });
            self.way(effect, (heap, ages), own, found)
        };
        let ways = summary.heaps.iter().map(way).collect();
        found.older = Some(older);
        ways
    }

    /// Adds the way on that leaves `heap`, and `ages` what an earlier call made.
    fn way(
        &mut self,
        effect: &mut Effect,
        (heap, ages): (&Heap, bool),
        mut import: Import<'_>,
        found: &mut Found<'_>,
    ) -> Point {
        let (at, looked) = found.looks(&mut self.things, import.site, ages);
        import.looked = std::mem::take(looked);
        let answers = self.all_imported(&effect.summary.answers, &mut import, at);
        effect.answers.extend(answers);
        let (left, mut way) = self.way_left(heap, &mut import, at);
        way.ages = ages;
        effect.ways.push(way);
        *looked = import.looked;
        left
    }

    /// What things hold on the way that leaves `heap`.
    fn way_left(&mut self, heap: &Heap, import: &mut Import<'_>, at: &Point) -> (Point, Way) {
        let mut left = at.clone();
        let mut way = Way {
            stores: self.stores(heap, import, at),
            ..Way::default()
        };
        self.put_all(&way.stores, &mut left.heap);
        self.names_left(heap, &mut way, import, at);
        way.add_to(&self.things, &mut left.heap);
        (left, way)
    }

    /// What a call that left things as `heap` puts in the parts of things.
    fn stores(&mut self, heap: &Heap, import: &mut Import<'_>, at: &Point) -> Vec<Store> {
        let mut stores = Vec::new();
        for ((of, part), held) in heap.cells.iter() {
            let into = self.imported(*of, import, at);
            // What an item of `of` was before is still there.
            let start = |obj: &Obj| {
                *part == Part::Item
                    && matches!(self.things.get(*obj), Thing::Part(from, Part::Item) if from == of)
            };
            let new: Vec<Obj> = held.keys().filter(|obj| !start(obj)).copied().collect();
            let mut objs = self.all_imported(&new, import, at);
            if *part == Part::Reads {
                objs = self.read_through(&objs, at);
            }
            let part = part.clone();
            stores.push(Store { into, part, objs });
        }
        stores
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
        self.put_all(&way.stores, &mut left.heap);
        way.add_to(&self.things, &mut left.heap);
        left
    }

    fn put_all(&mut self, stores: &[Store], heap: &mut Heap) {
        for Store { into, part, objs } in stores {
            let field = matches!(part, Part::Field(_)) && into.is_one();
            for of in into.iter() {
                let alone = field && self.things.is_single(*of);
                if let Part::Field(name) = part {
                    let field = (self.things.holder(*of, part), name.to_string());
                    let _known = self.stored.entry(field).or_insert(self.near);
                }
                heap.put(&mut self.things, *of, part.clone(), objs, alone);
            }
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
        let read = apart.read.as_ref();
        let Some(read) = read.filter(|_| self.asks_what_is_read(&apart.changed)) else {
            return;
        };
        if let By::Call { function, .. } = by
            && self.reporting
        {
            self.refuse_apart((&apart.changed, read), function, by, at);
        }
        let is_given = |obj: &Obj| self.things.is_given(*obj);
        let given: Vec<_> = apart.changed.iter().copied().filter(is_given).collect();
        let is_read = |obj: &Obj| self.may_be_given(*obj);
        let read: Objs = read.iter().copied().filter(is_read).collect();
        if !given.is_empty() && !read.is_empty() {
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
        let mut answers = Objs::new();
        let mut ways = Vec::new();
        let mut found = Found::at(at, functions.len());
        for id in functions {
            let (objs, left) = self.run(*id, given, site, sure, &mut found);
            answers.extend(objs);
            ways.extend(left);
        }
        at.reached &= functions.is_empty() || !ways.is_empty();
        self.go_on(node, ways, at);
        answers
    }

    pub(super) fn run(
        &mut self,
        id: usize,
        given: &Given,
        site: usize,
        sure: bool,
        found: &mut Found<'_>,
    ) -> (Objs, Vec<Point>) {
        let project = self.project;
        let (Some(function), Some(summary)) = (project.functions.get(id), self.known.get(id))
        else {
            return (Objs::new(), vec![found.at.clone()]);
        };
        let summary = Rc::clone(summary);
        self.called_here(id);
        let given = self.with_defaults(function.params, given);
        let import = Import::of_function(&summary.opened, &given, site);
        let by = By::Call {
            function: &function.name,
            sure,
            cache: project.cache(function),
        };
        self.apply(Some(id), &summary, import, by, found)
    }
}
