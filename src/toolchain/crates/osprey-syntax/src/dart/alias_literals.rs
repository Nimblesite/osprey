//! Function literals in a Dart function ([FLAVOR-DART-COLLECTION-ALIASES]). One
//! may run at once, later or never, and sees the locals around it change.
use super::alias_flow::{unhidden, ways_of};
use super::alias_frames::Declared;
use super::alias_frames::Frame;
use super::alias_heap::Heap;
use super::alias_scan::{Building, Point, Scan, Summary};
use super::alias_summaries::Given;
use super::alias_things::{Made, Obj, Objs, Part, Thing};
use super::alias_types::Value;
use super::ast::{DartExpr, DartFnBody, DartParam};
use super::static_cells::mentions_in;
use std::collections::BTreeSet;
use std::rc::Rc;

/// How many calls of local functions one function's scan follows.
const FOLLOWED: usize = 400;

/// A function literal the scan has met.
#[derive(Clone)]
pub(super) struct Literal<'p> {
    pub(super) body: &'p DartFnBody,
    pub(super) params: &'p [DartParam],
    pub(super) summary: Rc<Summary>,
    /// The sites in it.
    pub(super) own: BTreeSet<usize>,
    /// The locals around it that it uses and that may hold something. What it
    /// does depends on what they hold when it runs.
    pub(super) captures: Vec<String>,
    /// Those of `captures` that may hold a collection itself.
    held: Vec<String>,
    /// How many frames are around it.
    pub(super) outer: usize,
}

/// A local function the scan follows from its calls.
pub(super) struct Active {
    site: usize,
    /// What things held where it was entered, and where it was left.
    entered: Vec<Point>,
    left: Vec<Point>,
    answers: Objs,
    recursive: bool,
}

/// How many times a call may run a function literal it is given.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Runs {
    /// Once, or not at all.
    Once,
    Often,
}

impl<'p> Scan<'p> {
    /// The function literal `node`, whose parameters hold `held` when that is
    /// known. `by_name` says that each call of it can be told.
    pub(super) fn literal(
        &mut self,
        node: &'p DartExpr,
        calls: Option<(&[Objs], Runs)>,
        by_name: bool,
        at: &mut Point,
    ) -> Objs {
        let DartExpr::Lambda { params, body, .. } = node else {
            return Objs::new();
        };
        let site = self.runs(node, at);
        let made = self.function_at(site);
        self.age_own(site, at);
        let captures = self.captures(params, body, at);
        let may_hold = |name: &&String| {
            let kind = self.value_of(&DartExpr::Ident((*name).clone()));
            !matches!(kind, Value::Object(_))
        };
        let holding: Vec<_> = captures.iter().filter(may_hold).cloned().collect();
        // One that uses what is around it is followed from each call instead.
        let followed = usize::from(by_name && !captures.is_empty());
        let (given, runs) = match calls {
            Some((given, runs)) => (given.to_vec(), runs),
            None => (self.unknown(site, params), Runs::Once),
        };
        self.quiet = self.quiet.saturating_add(followed);
        let ways = loop {
            let ran = self.ran.clone();
            let building = Building::of(site, by_name, self.frames.len());
            self.building.push(building);
            let ways = self.turns(params, &given, body, runs, at);
            let (summary, _) = self.built();
            let literal = Literal {
                body,
                params,
                summary: Rc::new(summary),
                own: self.ran.difference(&ran).copied().collect(),
                captures: captures.clone(),
                held: holding.clone(),
                outer: self.frames.len(),
            };
            let same = self.met(site, literal, &ways);
            if same || !by_name {
                break ways;
            }
        };
        self.quiet = self.quiet.saturating_sub(followed);
        if followed == 0 {
            self.go_on(node, ways, at);
        }
        let answers = self.literals.get(&site);
        let answers = answers.map(|literal| literal.summary.answers.clone());
        at.heap.put(
            &mut self.things,
            made,
            Part::Answer,
            &answers.unwrap_or_default(),
            true,
        );
        Objs::from([made])
    }

    /// The function the literal at `site` makes.
    pub(super) fn function_at(&mut self, site: usize) -> Obj {
        self.things.id(Thing::Made(Made {
            site,
            nth: 0,
            older: false,
            open: false,
            function: true,
        }))
    }

    /// Tells what the literal at `site` made before from what it may make now,
    /// also for when it does not run.
    pub(super) fn age_own(&mut self, site: usize, at: &mut Point) {
        let literal = self.literals.get(&site);
        let own = literal.map(|literal| literal.own.clone());
        for site in own.into_iter().flatten() {
            at.heap.age(&mut self.things, site);
        }
    }

    /// What each of `params` holds when nothing is known of the calls.
    fn unknown(&mut self, site: usize, params: &[DartParam]) -> Vec<Objs> {
        let indexes = 0..params.len();
        indexes
            .map(|index| self.param(site, params, index))
            .collect()
    }

    /// The locals around here that a function uses, and that may hold something.
    fn captures(&self, params: &[DartParam], body: &DartFnBody, at: &Point) -> Vec<String> {
        let names = at.heap.names.keys();
        let used = names.filter(|name| {
            !params.iter().any(|param| param.name == **name) && mentions_in(body, name)
        });
        used.filter(|name| self.value_of(&DartExpr::Ident((*name).clone())) != Value::Plain)
            .cloned()
            .collect()
    }

    /// Runs `body` from `at` once or, when it runs often, until another turn
    /// leaves nothing new. It may not run at all.
    fn turns(
        &mut self,
        params: &'p [DartParam],
        given: &[Objs],
        body: &'p DartFnBody,
        runs: Runs,
        at: &Point,
    ) -> Vec<Point> {
        if runs == Runs::Often {
            self.frames.push(Frame::again(body));
            let ways = self.around(vec![at.clone()], |this, at| {
                this.turn(params, given, body, at)
            });
            let _done = self.frames.pop();
            return ways;
        }
        let mut ways = self.turn(params, given, body, at.clone());
        ways.push(at.clone());
        self.ways(ways)
    }

    /// Runs `body` once, and answers what things hold where it ends.
    fn turn(
        &mut self,
        params: &'p [DartParam],
        given: &[Objs],
        body: &'p DartFnBody,
        at: Point,
    ) -> Vec<Point> {
        let start = at.clone();
        self.body(params, given, body, at);
        let exits = self.building.last_mut();
        let mut exits = exits.map_or_else(Vec::new, |own| std::mem::take(&mut own.exits));
        for exit in &mut exits {
            unhidden(&start, exit);
        }
        exits
    }

    /// Keeps what the literal at `site` does; answers whether that was known.
    fn met(&mut self, site: usize, mut literal: Literal<'p>, ways: &[Point]) -> bool {
        let known = self.literals.get(&site);
        let own = known.into_iter().flat_map(|known| &known.own);
        literal.own.extend(own);
        let mut heap = Heap::default();
        heap.join(&mut self.things, ways.iter().map(|way| way.heap.clone()));
        let heap = self.touched(&heap, site, &literal.own);
        Rc::make_mut(&mut literal.summary).heaps = vec![heap];
        let known = self.literals.get(&site);
        let same = known.is_some_and(|known| known.summary == literal.summary);
        let _before = self.literals.insert(site, literal);
        same
    }

    /// The part of `heap` that is about what the literal at `site` is given, or
    /// makes at one of the sites `own`.
    fn touched(&self, heap: &Heap, site: usize, own: &BTreeSet<usize>) -> Heap {
        let is_its = |obj: &Obj| match self.things.root(*obj) {
            Thing::Param(scope, _) => *scope == site,
            Thing::Made(made) => own.contains(&made.site),
            _ => false,
        };
        let mut touched = Heap::default();
        for (name, objs) in &heap.names {
            let its: Objs = objs.iter().copied().filter(is_its).collect();
            if !its.is_empty() {
                let _new = touched.names.insert(name.clone(), its);
            }
        }
        for (key, held) in &heap.cells {
            let whole = is_its(&key.0);
            let its = held.iter().filter(|(obj, _)| whole || is_its(obj));
            let its: super::alias_things::Held = its.map(|(obj, twice)| (*obj, *twice)).collect();
            if !its.is_empty() {
                let _new = touched.cells.insert(key.clone(), its);
            }
        }
        touched
    }

    /// The site of the local function `name`, when a call of it by name can be
    /// followed: nothing was given that name since, and what it uses is around
    /// here too.
    pub(super) fn followed(&mut self, name: &str) -> Option<usize> {
        let Some(Declared::Var(var)) = self.declaration(name) else {
            return None;
        };
        let node = var.init.as_ref()?;
        let site = self.things.site(node);
        let literal = self.literals.get(&site)?;
        let known = !literal.captures.is_empty() && !self.rebound.contains(name);
        (known && self.inlined < FOLLOWED).then_some(site)
    }

    /// A name the literal at `site` uses that is another variable here.
    pub(super) fn hidden_from(&self, site: usize) -> Option<&str> {
        let literal = self.literals.get(&site)?;
        let since = self.frames.get(literal.outer..).unwrap_or(&[]);
        let active = self.active.iter().any(|active| active.site == site);
        let mut captures = literal.captures.iter().filter(|_| !active);
        let hidden = captures.find(|name| since.iter().any(|frame| frame.declares(name).is_some()));
        hidden.map(String::as_str)
    }

    /// Runs the local function at `site` with `given`, as `node` calls it.
    pub(super) fn follow(
        &mut self,
        site: usize,
        given: &Given,
        node: &DartExpr,
        at: &mut Point,
    ) -> Objs {
        let Some(literal) = self.literals.get(&site).cloned() else {
            return Objs::new();
        };
        self.inlined = self.inlined.saturating_add(1);
        let start = at.clone();
        let mut entry = at.clone();
        for index in 0..literal.params.len() {
            let held = given.param(literal.params, index);
            if let Some(param) = literal.params.get(index) {
                let _hidden = entry.heap.names.insert(param.name.clone(), held);
            }
        }
        let known = self.active.iter().position(|active| active.site == site);
        let (answers, mut ways) = match known {
            Some(known) => self.entered(known, entry),
            None => self.followed_from(site, &literal, entry),
        };
        for way in &mut ways {
            unhidden(&start, way);
        }
        at.reached &= !ways.is_empty();
        self.go_on(node, ways, at);
        answers
    }

    /// A call of a function from itself: its ways on are those found so far.
    fn entered(&mut self, known: usize, entry: Point) -> (Objs, Vec<Point>) {
        let Some(active) = self.active.get_mut(known) else {
            return Default::default();
        };
        active.recursive = true;
        let mut entered = std::mem::take(&mut active.entered);
        let found = (active.answers.clone(), active.left.clone());
        entered.push(entry);
        let entered = self.ways(entered);
        if let Some(active) = self.active.get_mut(known) {
            active.entered = entered;
        }
        found
    }

    /// Runs `literal` from `entry`, and from where it calls itself, until no
    /// call leaves a new way on.
    fn followed_from(
        &mut self,
        site: usize,
        literal: &Literal<'p>,
        entry: Point,
    ) -> (Objs, Vec<Point>) {
        self.active.push(Active {
            site,
            entered: vec![entry],
            left: Vec::new(),
            answers: Objs::new(),
            recursive: false,
        });
        self.building
            .push(Building::of(site, true, self.frames.len()));
        loop {
            let entered = self.active.last().map(|active| active.entered.clone());
            let entered = entered.unwrap_or_default();
            for entry in &entered {
                self.body(literal.params, &[], literal.body, entry.clone());
            }
            let Some((active, own)) = self.active.last_mut().zip(self.building.last()) else {
                break;
            };
            let same = active.left == own.exits
                && active.answers == own.summary.answers
                && active.entered == entered;
            active.left.clone_from(&own.exits);
            active.answers.clone_from(&own.summary.answers);
            if same || !active.recursive {
                break;
            }
        }
        let _own = self.built();
        let done = self.active.pop();
        done.map_or_else(Default::default, |done| (done.answers, done.left))
    }

    /// Runs the literal at `site` as code elsewhere may, now or never.
    pub(super) fn may_run(&mut self, site: usize, at: &mut Point) {
        let Some(literal) = self.literals.get(&site).cloned() else {
            return;
        };
        let idle = |name: &String| at.heap.names.get(name).is_none_or(Objs::is_empty);
        let active = self.active.iter().any(|active| active.site == site);
        if active
            || self.replaying.contains(&site)
            || self.frames.len() < literal.outer
            || literal.captures.iter().all(idle)
            || self.replayed.get(&site) == Some(&at.heap)
            || self.hidden_from(site).is_some()
        {
            return;
        }
        self.age_own(site, at);
        let given = self.unknown(site, literal.params);
        self.building
            .push(Building::of(site, false, self.frames.len()));
        self.replaying.push(site);
        let ways = self.turns(literal.params, &given, literal.body, Runs::Often, at);
        let _done = self.replaying.pop();
        let _own = self.built();
        *at = ways_of(ways, &mut self.things).unwrap_or_else(|| at.clone());
        let _before = self.replayed.insert(site, at.heap.clone());
    }

    /// Keeps, for whoever gets one of the function literals made here, what the
    /// locals it uses hold: the function is over, and they change no more.
    pub(super) fn keep_captured(&mut self, at: &mut Point) {
        let sites: Vec<_> = self.literals.iter().collect();
        let sites: Vec<_> = sites
            .into_iter()
            .map(|(site, literal)| (*site, literal.held.clone()))
            .collect();
        for (site, captures) in sites {
            let held = captures.iter().filter_map(|name| at.heap.names.get(name));
            let held: Objs = held.flatten().copied().collect();
            let made = self.function_at(site);
            if !held.is_empty() {
                at.heap
                    .put(&mut self.things, made, Part::Captured, &held, false);
            }
        }
    }
}
