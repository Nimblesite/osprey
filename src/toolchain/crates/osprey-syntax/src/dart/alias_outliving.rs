//! What outlives a Dart function ([FLAVOR-DART-COLLECTION-ALIASES]): the
//! summary its callers read. It leaves out what no caller could tell apart, so
//! that it stays small.
use super::alias_heap::Heap;
use super::alias_scan::{Scan, Summary};
use super::alias_things::{Held, Kind, Made, Obj, Objs, Part, Thing, Things};
use std::collections::BTreeMap;
use std::rc::Rc;

/// The things taken as another one.
pub(super) type Taken = BTreeMap<Obj, Obj>;

impl Scan<'_> {
    /// The summary of the function the scan was in.
    pub(super) fn finished(&mut self) -> Summary {
        let (mut summary, exits) = self.built();
        let unsure = std::mem::take(&mut self.unsure);
        if let Some(refused) = self.refusals() {
            refused.changes.retain(|pos, _| !unsure.contains(pos));
        }
        summary.heaps = exits.into_iter().map(|exit| exit.heap).collect();
        if self.reporting {
            for heap in summary.heaps.clone() {
                self.refuse_shared(&heap);
            }
        }
        self.answer_as_one(&mut summary);
        for mut heap in std::mem::take(&mut summary.heaps) {
            if !self.by_role(&mut heap, &mut summary) {
                while self.take_as_one(&mut heap, &mut summary) {}
            }
            self.leave_out(&mut heap, &mut summary);
            if !summary.heaps.contains(&heap) {
                summary.heaps.push(heap);
            }
        }
        summary
    }

    /// The part of `heap` that whoever called the function can still reach.
    pub(super) fn outliving(&self, mut heap: Heap, answers: &Objs) -> Heap {
        let mut kept = answers.clone();
        let names = heap.names.values().flatten();
        kept.extend(names.chain(&*heap.escaped).chain(&*heap.kept));
        let owners = heap.cells.keys().map(|(of, _)| *of);
        kept.extend(owners.filter(|of| self.things.is_given(*of)));
        let mut left: Vec<Obj> = kept.iter().copied().collect();
        while let Some(obj) = left.pop() {
            for (_, held) in heap.cells.of(obj) {
                left.extend(held.keys().filter(|held| kept.insert(**held)));
            }
        }
        let things = &self.things;
        heap.cells.change().retain(|(of, part), held| {
            let same = |obj: &Obj| matches!(things.get(*obj), Thing::Part(from, own) if from == of && own == part);
            let unchanged = held.len() == 1 && held.keys().all(same);
            kept.contains(*of) && !unchanged
        });
        Rc::make_mut(&mut heap.many).retain(|obj| kept.contains(*obj));
        heap
    }

    fn is_new(&self, obj: Obj) -> bool {
        matches!(self.things.get(obj), Thing::Made(_))
    }

    /// Takes the new things that only an answer is as one: a call answers one
    /// thing.
    fn answer_as_one(&mut self, summary: &mut Summary) {
        let heaps = summary.heaps.iter();
        let held: Objs = heaps
            .flat_map(|heap| heap.cells.values().flat_map(|held| held.keys()))
            .copied()
            .collect();
        let alone = summary.answers.iter().copied();
        let alone: Vec<_> = alone
            .filter(|obj| self.is_new(*obj) && !held.contains(*obj))
            .collect();
        let mut taken = Taken::new();
        self.group(&alone, false, &mut taken);
        if taken.is_empty() {
            return;
        }
        let heaps = std::mem::take(&mut summary.heaps).into_iter();
        summary.heaps = heaps.map(|heap| self.renamed(&heap, &taken)).collect();
        let answers = std::mem::take(&mut summary.answers).into_iter();
        summary.answers = answers
            .map(|obj| taken.get(&obj).copied().unwrap_or(obj))
            .collect();
        rename_opened(summary, &taken);
    }

    /// Takes the first of `alone` for all others; function literals apart. A
    /// place that holds `several` of them holds more than that one.
    fn group(&mut self, alone: &[Obj], several: bool, taken: &mut Taken) {
        for functions in [false, true] {
            let made = alone.iter().filter_map(|obj| match self.things.get(*obj) {
                Thing::Made(made) if made.is_function() == functions => Some((*obj, *made)),
                _ => None,
            });
            let made: Vec<_> = made.collect();
            if let [(_, first), _, ..] = made.as_slice() {
                let one = self.things.id(Thing::Made(Made {
                    older: several || made.iter().any(|(_, made)| made.older),
                    open: made.iter().any(|(_, made)| made.open),
                    kind: Kind::one_of(made.iter().map(|(_, made)| made.kind)),
                    ..*first
                }));
                taken.extend(made.iter().map(|(obj, _)| (*obj, one)));
            }
        }
    }

    /// Takes the new things that only one cell holds as one: whoever reads it
    /// cannot tell which it gets. Answers whether there were any.
    fn take_as_one(&mut self, heap: &mut Heap, summary: &mut Summary) -> bool {
        let places = places(heap, summary);
        let mut taken = Taken::new();
        for ((_, part), held) in heap.cells.iter() {
            let alone = held.keys().copied();
            let alone: Vec<_> = alone
                .filter(|obj| self.is_new(*obj) && places.get(obj) == Some(&1))
                .collect();
            self.group(&alone, *part == Part::Item, &mut taken);
        }
        if taken.is_empty() {
            return false;
        }
        *heap = self.renamed(heap, &taken);
        rename_opened(summary, &taken);
        true
    }

    /// `heap`, where each of `taken` is the thing it is taken as.
    pub(super) fn renamed(&mut self, heap: &Heap, taken: &Taken) -> Heap {
        let mut known = BTreeMap::new();
        let mut renamed = Heap::default();
        // How many of those taken as each thing may hold what was not seen.
        let is_open =
            |things: &Things, obj: Obj| matches!(things.get(obj), Thing::Made(made) if made.open);
        let mut open: BTreeMap<Obj, usize> = BTreeMap::new();
        for (_, one) in taken.iter().filter(|(obj, _)| is_open(&self.things, **obj)) {
            let count = open.entry(*one).or_insert(0);
            *count = count.saturating_add(1);
        }
        let mut seen: BTreeMap<(Obj, Part), usize> = BTreeMap::new();
        let mut cells: BTreeMap<(Obj, Part), Held> = BTreeMap::new();
        for ((from, part), held) in heap.cells.iter() {
            let of = self.taken_as(*from, taken, &mut known);
            let key = (of, part.clone());
            if is_open(&self.things, *from) {
                let count = seen.entry(key.clone()).or_insert(0);
                *count = count.saturating_add(1);
            }
            let cell = cells.entry(key).or_default();
            for (obj, twice) in held.iter() {
                let one = self.taken_as(*obj, taken, &mut known);
                cell.hold(one, *twice);
            }
        }
        for ((of, part), held) in &mut cells {
            let count = seen.get(&(*of, part.clone())).copied().unwrap_or(0);
            if count < open.get(of).copied().unwrap_or(0)
                && let Some(obj) = self.things.unseen(*of, part)
            {
                held.hold(obj, false);
            }
        }
        renamed.cells = cells.into_iter().collect();
        let mut all = |objs: &Objs| -> Rc<Objs> {
            let objs = objs.iter();
            let objs = objs.map(|obj| self.taken_as(*obj, taken, &mut known));
            Rc::new(objs.collect())
        };
        renamed.many = all(&heap.many);
        renamed.escaped = all(&heap.escaped);
        renamed.kept = all(&heap.kept);
        renamed
    }

    fn taken_as(&mut self, obj: Obj, taken: &Taken, known: &mut Taken) -> Obj {
        // A thing taken as another is no part of one.
        if !taken.contains_key(&self.things.root_of(obj)) {
            return obj;
        }
        if let Some(one) = taken.get(&obj).or_else(|| known.get(&obj)) {
            return *one;
        }
        let one = match self.things.get(obj).clone() {
            Thing::Part(of, part) => {
                let of = self.taken_as(of, taken, known);
                self.things.id(Thing::Part(of, part))
            }
            Thing::Inside(of) => {
                let of = self.taken_as(of, taken, known);
                self.things.id(Thing::Inside(of))
            }
            _ => obj,
        };
        let _new = known.insert(obj, one);
        one
    }

    /// Leaves out what the function's new things hold, as far as that is new
    /// too and nothing else holds it: a caller has no other way to it.
    fn leave_out(&self, heap: &mut Heap, summary: &mut Summary) {
        let places = places(heap, summary);
        loop {
            let owners = owners(heap);
            let is_alone = |obj: &Obj| {
                self.is_new(*obj) && places.get(obj) == Some(&1) && !owners.contains(*obj)
            };
            let count = heap.cells.len();
            heap.cells.change().retain(|(of, part), held| {
                let inner = matches!(part, Part::Item | Part::Field(_));
                let new = matches!(self.things.root(*of), Thing::Made(_));
                let alone = inner && new && held.keys().all(is_alone);
                if alone {
                    let _new = summary.opened.insert(*of);
                }
                !alone
            });
            if heap.cells.len() == count {
                break;
            }
        }
        let owners = owners(heap);
        Rc::make_mut(&mut heap.kept)
            .retain(|obj| owners.contains(*obj) || self.things.is_given(*obj));
        Rc::make_mut(&mut heap.escaped).retain(|obj| owners.contains(*obj));
    }
}

fn owners(heap: &Heap) -> Objs {
    heap.cells.keys().map(|(of, _)| *of).collect()
}

/// In how many places each thing is: cells, and what the function answers.
fn places(heap: &Heap, summary: &Summary) -> BTreeMap<Obj, usize> {
    let mut places = BTreeMap::new();
    let mut hold = |obj: Obj, count: usize| {
        let known: &mut usize = places.entry(obj).or_insert(0);
        *known = known.saturating_add(count);
    };
    for (obj, twice) in heap.cells.values().flat_map(|held| held.iter()) {
        let twice = *twice || heap.many.contains(*obj);
        hold(*obj, if twice { 2 } else { 1 });
    }
    for obj in summary.answers.iter().chain(&*heap.escaped) {
        hold(*obj, 1);
    }
    places
}

pub(super) fn rename_opened(summary: &mut Summary, taken: &Taken) {
    let opened = summary.opened.iter().filter_map(|obj| taken.get(obj));
    let opened: Objs = opened.copied().collect();
    summary.opened.extend(opened);
}
