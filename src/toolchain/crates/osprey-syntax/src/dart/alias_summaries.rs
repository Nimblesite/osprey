//! What running a function does to what it is given
//! ([FLAVOR-DART-COLLECTION-ALIASES]): its summary, as things of the call. Loops
//! in loops come to one call again and again, so what it does is worked out once
//! and then only repeated, as long as what that depends on is held the same.
use super::alias_elsewhere::Away;
use super::alias_events::Event;
use super::alias_heap::{add, Heap};
use super::alias_imports::{Given, Import, Known, Meant};
use super::alias_scan::{Point, Scan, Summary};
use super::alias_seen::{Looked, Seen};
use super::alias_things::{Obj, Objs, Part, Thing, Things};
use super::alias_told::{By, Place};
use super::alias_wording::given_refusal;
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
        let again = !self.applied.insert(site);
        let key = function.filter(|_| found.few).map(|id| (site, id));
        let effects = key.and_then(|key| self.effects.remove(&key));
        let mut effects = effects.unwrap_or_default();
        effects.retain(|effect| Rc::ptr_eq(&effect.summary, summary));
        let known = effects.iter_mut().position(|effect| {
            effect.again == again
                && effect.given == *import.given
                && self.is_same(effect, site, found)
        });
        let (effect, ways) = match known {
            Some(known) => {
                let effect = effects.remove(known);
                let ways = effect.ways.iter();
                let ways = ways.map(|way| self.left_by(way, found, site)).collect();
                (effect, ways)
            }
            None => self.effect(summary, import, again, found),
        };
        self.tell(&effect, by, found.at);
        let answers = effect.answers.clone();
        if let Some(key) = key {
            effects.truncate(REMEMBERED.saturating_sub(1));
            effects.insert(0, effect);
            let _none = self.effects.insert(key, effects);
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
        let at = found.at;
        let site = import.site;
        import.looked = std::mem::take(&mut found.looked);
        let mut effect = Effect {
            summary: Rc::clone(summary),
            given: import.given.clone(),
            again,
            seen: Seen::default(),
            seen_aged: Seen::default(),
            places: self.places(summary, &mut import, at),
            apart: self.apart(summary, &mut import, at),
            answers: Objs::new(),
            ways: Vec::new(),
        };
        let mut answered = summary.answers.iter();
        let answers_new = answered.any(|obj| import.makes(&self.things, *obj));
        // What it makes is told from what an earlier call made there.
        let older = found.older.take();
        let older = older.unwrap_or_else(|| import.given.aged(&mut self.things, site));
        found.looked = std::mem::take(&mut import.looked);
        let mut ways = Vec::new();
        for heap in &summary.heaps {
            let ages = again && (answers_new || import.makes_any(&self.things, heap));
            let (at, looked) = if ages {
                let (at, looked) = found.aged(&mut self.things, site);
                (&*at, looked)
            } else {
                (at, &mut found.looked)
            };
            let mut import = Import {
                made: std::mem::take(&mut import.made),
                looked: std::mem::take(looked),
                new: Known::default(),
                given: if ages { &older } else { import.given },
                ..import
            };
            let answers = self.all_imported(&summary.answers, &mut import, at);
            effect.answers.extend(answers);
            let mut left = at.clone();
            let mut way = Way {
                ages,
                stores: self.stores(heap, &mut import, at),
                ..Way::default()
            };
            self.put_all(&way.stores, &mut left.heap);
            self.names_left(heap, &mut way, &mut import, at);
            way.add_to(&self.things, &mut left.heap);
            *looked = import.looked;
            ways.push(left);
            effect.ways.push(way);
        }
        found.older = Some(older);
        if found.few {
            effect.seen = Seen::of(&found.looked, &found.at.heap.cells);
            if let Some((at, looked)) = &found.aged {
                effect.seen_aged = Seen::of(looked, &at.heap.cells);
            }
        }
        (effect, ways)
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
            stores.push(Store {
                into,
                part: part.clone(),
                objs: self.all_imported(&new, import, at),
            });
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
        let Some(read) = apart.read.as_ref() else {
            return;
        };
        if !self.asks_what_is_read(&apart.changed) {
            return;
        }
        if let By::Call { function, .. } = by
            && self.reporting
            && self.may_meet(&apart.changed, read, at)
        {
            let message = given_refusal(function, "another name it reads");
            self.refuse_call(message, self.near);
        }
        let changed = apart.changed.iter();
        let given: Vec<Obj> = changed
            .filter(|obj| self.things.is_given(**obj))
            .copied()
            .collect();
        if given.is_empty() {
            return;
        }
        let read = read.iter().copied();
        let read: Objs = read.filter(|obj| self.may_be_given(*obj)).collect();
        if read.is_empty() {
            return;
        }
        self.happened(Event::Apart(given, read), None);
    }

    /// Whether one of `some` may be one of `others`, for all that is known.
    fn may_meet(&self, some: &Objs, others: &Objs, at: &Point) -> bool {
        let away = Away::default();
        at.heap.meeting(&self.things, &away, some).is_with(others)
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
        if let Some(callers) = self.callers.get_mut(id) {
            let _new = callers.insert(self.current);
        }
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
