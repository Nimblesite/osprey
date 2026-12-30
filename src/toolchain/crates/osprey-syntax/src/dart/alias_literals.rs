//! Function literals in a Dart function ([FLAVOR-DART-COLLECTION-ALIASES]). One
//! may run at once, later or never, and sees the locals around it change.
use super::alias_flow::unhidden;
use super::alias_frames::Declared;
use super::alias_frames::Frame;
use super::alias_heap::Heap;
use super::alias_imports::Given;
use super::alias_scan::{Building, Point, Scan, Summary};
use super::alias_things::{Kind, Made, Obj, Objs, Part, Thing};
use super::alias_types::Value;
use super::ast::{DartExpr, DartFnBody, DartParam};
use super::static_cells::mentions_in;
use std::collections::BTreeSet;
use std::rc::Rc;

/// How many calls of local functions one function's scan follows.
const FOLLOWED: usize = 400;

/// How often what a literal does may change before what it did also counts.
const SETTLING: usize = 1;

/// A function literal the scan has met.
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
    /// What its names hold where it calls something.
    pub(super) holds: Objs,
    /// How often it was found to do something else than before.
    changed: usize,
}

/// A local function the scan follows from its calls.
pub(super) struct Active {
    pub(super) site: usize,
    /// What things held where it was entered, and where it was left.
    entered: Vec<Point>,
    left: Vec<Point>,
    answers: Objs,
    recursive: bool,
}

/// The code of a function literal.
#[derive(Clone, Copy)]
struct Code<'p> {
    site: usize,
    params: &'p [DartParam],
    body: &'p DartFnBody,
    /// Whether each call of it can be told.
    by_name: bool,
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
        let code = Code {
            site,
            params,
            body,
            by_name,
        };
        let (followed, ways) = self.clear_narrowed(|this| {
            let captures = this.captures(params, body, at);
            let followed = usize::from(by_name && !captures.is_empty());
            this.quiet = this.quiet.saturating_add(followed);
            let ways = this.literal_turns(code, calls, &captures, at);
            this.quiet = this.quiet.saturating_sub(followed);
            (followed, ways)
        });
        if followed == 0 {
            self.go_on_past(node, ways, calls.is_none(), at);
        }
        let answers = self.literals.get(&site);
        let answers = answers.map_or_else(Objs::new, |lit| lit.summary.answers.clone());
        at.heap
            .put(&mut self.things, made, Part::Answer, &answers, true);
        Objs::from([made])
    }

    /// Runs the literal `code` until what it does is known.
    fn literal_turns(
        &mut self,
        code: Code<'p>,
        calls: Option<(&[Objs], Runs)>,
        captures: &[String],
        at: &Point,
    ) -> Vec<Point> {
        let unknown = match calls {
            Some(_) => Vec::new(),
            None => self.unknown(code.site, code.params),
        };
        let (given, runs) = calls.unwrap_or((&unknown, Runs::Once));
        loop {
            let (literal, ways) = self.literal_turn(code, given, runs, captures, at);
            if self.met(code.site, literal, &ways) || !code.by_name {
                return ways;
            }
        }
    }

    /// Runs the literal `code`, which uses the names `captures`, and answers what
    /// it does.
    fn literal_turn(
        &mut self,
        code: Code<'p>,
        given: &[Objs],
        runs: Runs,
        captures: &[String],
        at: &Point,
    ) -> (Literal<'p>, Vec<Point>) {
        let ran = self.since.ran.clone();
        self.building.push(Building {
            around: Some(at.heap.names.clone()),
            ..Building::of(code.site, code.by_name, self.frames.len())
        });
        let ways = self.turns(code.params, given, code.body, runs, at);
        let own = self.since.ran.difference(&ran).copied().collect();
        (self.literal_built(code, own, captures), ways)
    }

    /// Takes what the literal that is being built holds.
    fn taken_holds(&mut self) -> Objs {
        let building = self.building.last_mut();
        building.map_or_else(Objs::new, |own| std::mem::take(&mut own.holds))
    }

    /// What was built of the literal `code`, which runs what is at the sites
    /// `own`.
    fn literal_built(
        &mut self,
        code: Code<'p>,
        own: BTreeSet<usize>,
        captures: &[String],
    ) -> Literal<'p> {
        let holds = self.taken_holds();
        Literal {
            body: code.body,
            params: code.params,
            summary: Rc::new(self.built().0),
            own,
            captures: captures.to_vec(),
            held: self.holding(captures),
            outer: self.scopes(),
            holds,
            changed: 0,
        }
    }

    /// Those of `names` that may hold a collection itself.
    fn holding(&self, names: &[String]) -> Vec<String> {
        let may_hold = |name: &&String| {
            let kind = self.value_of(&DartExpr::Ident((*name).clone()));
            !matches!(kind, Value::Object(_))
        };
        names.iter().filter(may_hold).cloned().collect()
    }

    /// The function the literal at `site` makes.
    pub(super) fn function_at(&mut self, site: usize) -> Obj {
        self.things.id(Thing::Made(Made {
            site,
            nth: 0,
            older: false,
            open: false,
            kind: Kind::Function,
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
    pub(super) fn unknown(&mut self, site: usize, params: &[DartParam]) -> Vec<Objs> {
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
    pub(super) fn turns(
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

    /// What the literal at `site`, which runs those at `own`, touched and left on
    /// its `ways`.
    fn left_on(&mut self, ways: &[Point], site: usize, own: &BTreeSet<usize>) -> Heap {
        let mut heap = Heap::default();
        heap.join(&mut self.things, ways.iter().map(|way| way.heap.clone()));
        self.touched(&heap, site, own)
    }

    /// Adds what was `known` of the literal at `site` to what it does now, and
    /// what it left on its `ways`.
    fn keep_known(
        &mut self,
        site: usize,
        literal: &mut Literal<'p>,
        known: Option<&Literal<'p>>,
        ways: &[Point],
    ) {
        if let Some(known) = known {
            literal.own.extend(&known.own);
            literal.holds.extend(&known.holds);
            literal.changed = known.changed;
        }
        let heap = self.left_on(ways, site, &literal.own);
        let summary = Rc::make_mut(&mut literal.summary);
        summary.heaps = vec![heap];
        if let Some(known) = known.filter(|known| known.changed > SETTLING) {
            summary.join(self, &known.summary);
        }
    }

    /// Keeps what the literal at `site` does; answers whether that was known.
    fn met(&mut self, site: usize, mut literal: Literal<'p>, ways: &[Point]) -> bool {
        let known = self.literals.get(&site).cloned();
        self.keep_known(site, &mut literal, known.as_deref(), ways);
        let is_known = known.is_some();
        let same = known.is_some_and(|known| known.summary == literal.summary);
        self.replays.used.extend(literal.captures.iter().cloned());
        literal.changed = literal.changed.saturating_add(usize::from(!same));
        let _before = self.literals.insert(site, Rc::new(literal));
        // Nothing ran one that was not known yet.
        if is_known && !same {
            self.does_more(site);
        }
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
        for (name, objs) in heap.names.iter() {
            let its: Objs = objs.iter().copied().filter(is_its).collect();
            if !its.is_empty() {
                let _new = touched.names.insert(name.clone(), its);
            }
        }
        for (key, held) in heap.cells.iter() {
            let whole = is_its(&key.0);
            let its = held.iter().filter(|(obj, _)| whole || is_its(obj));
            let its: super::alias_things::Held = its.map(|(obj, twice)| (*obj, *twice)).collect();
            if !its.is_empty() {
                touched.cells.set(key.clone(), Rc::new(its));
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
        let entry = self.entry_of(&literal, given, at);
        let known = self.active.iter().position(|active| active.site == site);
        let (answers, mut ways) = match known {
            Some(known) => self.entered(known, entry),
            None => self.clear_narrowed(|this| this.followed_from(site, &literal, entry)),
        };
        for way in &mut ways {
            unhidden(&start, way);
        }
        at.reached &= !ways.is_empty();
        self.go_on(node, ways, at);
        answers
    }

    /// What names hold where a call of `literal` with `given` starts.
    fn entry_of(&mut self, literal: &Literal<'_>, given: &Given, at: &Point) -> Point {
        let given = self.with_defaults(literal.params, given);
        let mut entry = at.clone();
        for (index, param) in literal.params.iter().enumerate() {
            let held = given.param(literal.params, index);
            let _hidden = entry.heap.names.insert(param.name.clone(), held);
        }
        entry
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

    /// How many frames there are up to the last that declares names. What the
    /// expression around a literal reads next is over long before the literal.
    fn scopes(&self) -> usize {
        let last = self.frames.iter().rposition(Frame::is_scope);
        last.map_or(0, |last| last.saturating_add(1))
    }

    /// Whether code elsewhere may run the literal at `site` here, and that may
    /// do something: some of the locals it uses hold something.
    pub(super) fn may_run(&self, site: usize, at: &Point) -> bool {
        let Some(literal) = self.literals.get(&site) else {
            return false;
        };
        let names = &at.heap.names;
        let holds = |name: &String| names.get(name).is_some_and(|held| !held.is_empty());
        literal.captures.iter().any(holds)
            && !self.active.iter().any(|active| active.site == site)
            && self.replaying.last() != Some(&site)
            && self.frames.len() >= literal.outer
            && self.hidden_from(site).is_none()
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
