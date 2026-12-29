//! Follows each Dart function in order, noting what its names may hold at each
//! point, and what it changes that another name for the same collection would
//! miss ([FLAVOR-DART-COLLECTION-ALIASES]). What a call does comes from the
//! summary of the function it runs, so the functions are scanned until no
//! summary changes, and once more for what to refuse.
use super::alias_caches::Cache;
use super::alias_frames::{Declared, Frame};
use super::alias_heap::{Heap, Names};
use super::alias_later::Uses;
use super::alias_literals::{Active, Literal};
use super::alias_operands::{is_operands, Waiting};
use super::alias_project::{top_level_variables, Code, Project};
use super::alias_replays::Replays;
use super::alias_roles::Role;
use super::alias_summaries::Effects;
use super::alias_telling::Telling;
use super::alias_things::{Obj, Objs, Slot, Thing, Things};
use super::alias_told::{Cell, Place, Stands};
use super::alias_types::Value;
use super::ast::{DartClass, DartExpr, DartFnBody, DartParam, DartType, DartVar};
use super::collection_aliases::Refused;
use osprey_ast::Position;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// The parameter that holds what an extension's method is called on.
const RECEIVER: &str = "this";

/// What a function does to what it is given and to what outlives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Summary {
    pub(super) changes: BTreeSet<Change>,
    /// The things it changes, and those it reads later through a local.
    pub(super) apart: BTreeMap<Obj, Objs>,
    /// What things may hold when it is done, a heap for each way it can end.
    pub(super) heaps: Vec<Heap>,
    pub(super) answers: Objs,
    /// The new things nothing else has a part of, which `heaps` leaves out.
    pub(super) opened: Objs,
}

/// What is assumed of a function before its first scan: that it does nothing.
impl Default for Summary {
    fn default() -> Self {
        Self {
            changes: BTreeSet::new(),
            apart: BTreeMap::new(),
            heaps: vec![Heap::default()],
            answers: Objs::new(),
            opened: Objs::new(),
        }
    }
}

/// Something changed in place.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Change {
    /// A collection the caller holds, which does not see the change.
    Lost(Obj),
    /// The first thing, through this field of the second.
    In(Obj, Obj, String),
    /// What a local around a function literal holds, or an item of that.
    Name(String, bool),
}

/// The function, or the function literal, the scan is in.
pub(super) struct Building {
    /// The literal's site, or 0.
    pub(super) scope: usize,
    /// Whether each call of it can be told.
    pub(super) by_name: bool,
    /// How many frames are around it.
    pub(super) outer: usize,
    pub(super) summary: Summary,
    /// What things held at each place it ends.
    pub(super) exits: Vec<Point>,
    /// What names hold around a literal that is met, and what its own do where
    /// it calls something.
    pub(super) around: Option<Names>,
    pub(super) holds: Objs,
}

impl Building {
    pub(super) fn of(scope: usize, by_name: bool, outer: usize) -> Self {
        Self {
            scope,
            by_name,
            outer,
            summary: Summary::default(),
            exits: Vec::new(),
            around: None,
            holds: Objs::new(),
        }
    }

    /// Notes what the names of the literal hold where it calls something.
    pub(super) fn calls(&mut self, names: &Names) {
        let Some(around) = &self.around else {
            return;
        };
        for (name, held) in names.iter() {
            if around.get(name) != Some(held) && !self.holds.has_all(held) {
                self.holds.extend(held);
            }
        }
    }
}

/// What names hold at a point, and whether code gets there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Point {
    pub(super) heap: Heap,
    pub(super) reached: bool,
}

/// The work of a scan: each function scanned and each literal run, in order.
#[cfg(test)]
#[derive(Debug, Default)]
pub(super) struct Work {
    pub(super) scans: Vec<usize>,
    /// By the site of the literal.
    pub(super) runs: Vec<usize>,
}

pub(super) struct Scan<'p> {
    pub(super) project: &'p Project<'p>,
    pub(super) things: Things,
    pub(super) known: Vec<Rc<Summary>>,
    /// The functions that call each function.
    pub(super) callers: Vec<BTreeSet<usize>>,
    pub(super) current: usize,
    /// Whether it says what to refuse, not only which fields are changed.
    pub(super) reporting: bool,
    pub(super) refused: Vec<Refused>,
    /// Names given another value after their first.
    pub(super) rebound: BTreeSet<String>,
    /// Fields whose collection is changed in place, or an item of it, with
    /// their class.
    pub(super) grown: BTreeSet<(String, String, bool)>,
    /// The class whose member the scan is in.
    pub(super) class: Option<&'p DartClass>,
    pub(super) building: Vec<Building>,
    pub(super) literals: BTreeMap<usize, Rc<Literal<'p>>>,
    pub(super) frames: Vec<Frame<'p>>,
    /// How much things held after what code can't come to was last left out.
    pub(super) swept: usize,
    /// The name an assignment is about to give another value.
    pub(super) rebinding: Option<Cell>,
    /// What waits for the rest of the expressions around.
    pub(super) waiting: Vec<Waiting>,
    /// What the receivers of `?.` chains stand for.
    pub(super) stands_for: BTreeMap<String, Stands>,
    pub(super) receivers: Vec<(Place, Position, &'p DartExpr)>,
    /// The class of the object each constructor call makes.
    pub(super) made_by: BTreeMap<usize, String>,
    /// Where each field was given what it holds.
    pub(super) stored: BTreeMap<(Obj, String), Position>,
    /// The things a change to which is refused already, and where.
    pub(super) told: BTreeMap<Obj, (u32, u32)>,
    /// Where a write may be to an item of a loop that nothing else holds.
    pub(super) unsure: BTreeSet<(u32, u32)>,
    /// The functions each expression that names one as a value may be.
    pub(super) torn: BTreeMap<usize, Vec<usize>>,
    /// The calls whose summaries were applied since the function started.
    pub(super) applied: BTreeSet<usize>,
    /// What the last calls did, for when things are held the same way again.
    pub(super) effects: Effects,
    /// The sites that ran since the function started.
    pub(super) ran: BTreeSet<usize>,
    /// What things held where each `break` or `continue` left a loop.
    pub(super) jumps: Vec<Point>,
    /// The call, or the function literal, that may leave more than one way on,
    /// and those ways but the first.
    pub(super) forking: Option<usize>,
    pub(super) forks: Vec<Point>,
    /// The local functions the scan is following from a call.
    pub(super) active: Vec<Active>,
    /// The function literals it runs as code elsewhere may.
    pub(super) replaying: Vec<usize>,
    /// How many calls it followed.
    pub(super) inlined: usize,
    /// How many function literals around are scanned only for their summary.
    pub(super) quiet: usize,
    /// The type a collection gives each untyped parameter of a callback.
    pub(super) given_types: BTreeMap<usize, DartType>,
    /// What function literals did when they ran elsewhere.
    pub(super) replays: Replays,
    /// What it did so far, for the test that nothing is done twice.
    #[cfg(test)]
    pub(super) work: Work,
    /// For each `try` body around: how many frames are around it, and what
    /// things may hold where a `throw` leaves it.
    pub(super) thrown: Vec<(usize, Point)>,
    /// The parameters that hold an object, not a collection.
    pub(super) object_params: Objs,
    /// The number of each role a new thing has had in a summary.
    pub(super) roles: BTreeMap<Role, usize>,
    /// Which names each piece of the program uses.
    pub(super) uses: Uses,
    /// What is known while changes that others make are told.
    pub(super) telling: Option<Telling>,
    /// The last call or statement the scan came to.
    pub(super) near: Position,
}

impl<'p> Scan<'p> {
    pub(super) fn new(project: &'p Project<'p>) -> Self {
        let functions = project.functions.len();
        Self {
            project,
            things: Things::default(),
            known: vec![Rc::default(); functions],
            callers: vec![BTreeSet::new(); functions],
            current: 0,
            reporting: false,
            refused: (0..functions).map(|_| Refused::default()).collect(),
            rebound: BTreeSet::new(),
            grown: BTreeSet::new(),
            class: None,
            building: Vec::new(),
            literals: BTreeMap::new(),
            frames: Vec::new(),
            swept: 0,
            rebinding: None,
            waiting: Vec::new(),
            stands_for: BTreeMap::new(),
            receivers: Vec::new(),
            made_by: BTreeMap::new(),
            stored: BTreeMap::new(),
            told: BTreeMap::new(),
            unsure: BTreeSet::new(),
            torn: BTreeMap::new(),
            applied: BTreeSet::new(),
            effects: Effects::default(),
            ran: BTreeSet::new(),
            jumps: Vec::new(),
            forking: None,
            forks: Vec::new(),
            active: Vec::new(),
            replaying: Vec::new(),
            inlined: 0,
            quiet: 0,
            given_types: BTreeMap::new(),
            replays: Replays::default(),
            #[cfg(test)]
            work: Work::default(),
            thrown: Vec::new(),
            object_params: Objs::new(),
            roles: BTreeMap::new(),
            uses: Uses::default(),
            telling: None,
            near: Position::default(),
        }
    }

    /// What the file of the function the scan is in is refused, once the
    /// summaries are settled.
    pub(super) fn refusals(&mut self) -> Option<&mut Refused> {
        let refused = self.refused.get_mut(self.current);
        refused.filter(|_| self.reporting && self.quiet == 0)
    }

    pub(super) fn made(&mut self, thing: Thing) -> Objs {
        Objs::from([self.things.id(thing)])
    }

    /// Scans the function `id` and answers its summary.
    pub(super) fn function(&mut self, id: usize) -> Summary {
        let project = self.project;
        let Some(function) = project.functions.get(id) else {
            return Summary::default();
        };
        self.current = id;
        #[cfg(test)]
        self.work.scans.push(id);
        if let Some(refused) = self.refused.get_mut(id) {
            *refused = Refused::default();
        }
        self.class = function.class;
        self.literals.clear();
        self.stored.clear();
        self.told.clear();
        self.object_params = Objs::new();
        self.torn.clear();
        self.applied.clear();
        self.ran.clear();
        self.replays = Replays::default();
        self.swept = 0;
        self.inlined = 0;
        // An assignment or an operator gives its argument without a call.
        let name = &function.name;
        let called = name
            .chars()
            .all(|c| c.is_alphanumeric() || "_$.".contains(c));
        self.building.push(Building::of(0, called, 0));
        let mut at = Point {
            heap: Heap::default(),
            reached: true,
        };
        let held: Vec<_> = (0..function.params.len())
            .map(|index| self.param(0, function.params, index))
            .collect();
        match &function.code {
            Code::Function(function) => match &function.body {
                Some(body) => self.body(&function.params, &held, body, at),
                None => self.left(at),
            },
            Code::Constructor(class, ctor) => self.constructor(class, ctor, &held, at),
            Code::Implicit(class) => {
                self.fields_start(class, &mut at);
                self.left(at);
            }
            Code::TopLevel(file) => {
                let world = self.things.id(Thing::World);
                for var in top_level_variables(file) {
                    self.field_starts(world, &var.name, var.init.as_ref(), var.pos, &mut at);
                }
                self.left(at);
            }
        }
        self.finished()
    }

    /// What the parameter `index` of the function `scope` holds.
    pub(super) fn param(&mut self, scope: usize, params: &[DartParam], index: usize) -> Objs {
        let Some(param) = params.get(index) else {
            return Objs::new();
        };
        let kind = self.value_of_type(self.param_type(param));
        if kind == Value::Plain {
            return Objs::new();
        }
        let given = self.made(Thing::Param(scope, slot_of(params, index)));
        if matches!(kind, Value::Object(_)) {
            self.object_params.extend(&given);
        }
        given
    }

    /// Runs `body`, whose parameters hold `held`, to each place it ends.
    pub(super) fn body(
        &mut self,
        params: &'p [DartParam],
        held: &[Objs],
        body: &'p DartFnBody,
        mut at: Point,
    ) {
        // In a constructor, the name of `this.items` is the field.
        let bound = params.iter().zip(held);
        let bound = bound.filter(|(param, _)| !param.initializes_field());
        for (param, objs) in bound {
            let _hidden = at.heap.names.insert(param.name.clone(), objs.clone());
        }
        let jumps = std::mem::take(&mut self.jumps);
        self.frames.push(Frame::Function(params));
        let ends = match body {
            DartFnBody::Expr(value) => {
                let answers = self.value(value, &mut at);
                self.answered(answers);
                vec![at]
            }
            DartFnBody::Block(stmts, _) => self.block(stmts, at),
        };
        for end in ends {
            self.left(end);
        }
        let _done = self.frames.pop();
        self.jumps = jumps;
    }

    pub(super) fn answered(&mut self, answers: Objs) {
        if let Some(building) = self.building.last_mut() {
            building.summary.answers.extend(answers);
        }
    }

    /// Notes what things hold where the function may end. Its own locals are
    /// gone from then on.
    pub(super) fn left(&mut self, mut at: Point) {
        let Some(building) = self.building.last().filter(|_| at.reached) else {
            return;
        };
        let own = self.frames.get(building.outer..).unwrap_or(&[]).to_vec();
        if building.scope == 0 {
            self.keep_captured(&mut at);
        }
        at.heap
            .names
            .retain(|name, _| !own.iter().any(|frame| frame.declares(name).is_some()));
        if self.building.len() == 1 {
            let answers = self
                .building
                .last()
                .map(|building| &building.summary.answers);
            let answers = answers.cloned().unwrap_or_default();
            at.heap = self.outliving(at.heap, &answers);
        }
        let Some(building) = self.building.last_mut() else {
            return;
        };
        let mut exits = std::mem::take(&mut building.exits);
        exits.push(at);
        let exits = self.ways(exits);
        if let Some(building) = self.building.last_mut() {
            building.exits = exits;
        }
    }

    /// The function the scan was in, and what things held where it ended.
    pub(super) fn built(&mut self) -> (Summary, Vec<Point>) {
        let building = self.building.pop();
        self.replays.left_in(self.building.len());
        building.map_or_else(Default::default, |building| {
            (building.summary, building.exits)
        })
    }

    pub(super) fn declared(&mut self, var: &'p DartVar, at: &mut Point) {
        self.near = var.pos;
        let objs = match &var.init {
            Some(init @ DartExpr::Lambda { .. }) => self.literal(init, None, true, at),
            Some(init) => self.value(init, at),
            None => Objs::new(),
        };
        let plain = self.value_of_type(var.ty.as_ref()) == Value::Plain;
        let objs = if plain { Objs::new() } else { objs };
        let _before = at.heap.names.insert(var.name.clone(), objs);
    }

    /// `name = value`, or `name op= value`.
    pub(super) fn assigned(
        &mut self,
        name: &'p str,
        op: Option<&str>,
        value: &'p DartExpr,
        at: &mut Point,
    ) -> Objs {
        let _new = self.rebound.insert(name.to_owned());
        if self.declaration(name).is_none() && !at.heap.names.contains_key(name) {
            return self.outer_given(name, op, value, at);
        }
        let exempt = (op.is_none() && self.thrown.is_empty()).then(|| Cell::Name(name.to_owned()));
        let before = std::mem::replace(&mut self.rebinding, exempt);
        let mut objs = self.value(value, at);
        self.rebinding = before;
        let known = at.heap.names.get(name).cloned().unwrap_or_default();
        match op {
            None => {}
            Some("??") => objs.extend(known),
            Some(_) => objs = self.combined(value, &[known, objs], at),
        }
        let _before = at.heap.names.insert(name.to_owned(), objs.clone());
        objs
    }

    /// What declares `name` in the functions around here.
    pub(super) fn declaration(&self, name: &str) -> Option<Declared<'p>> {
        let mut frames = self.frames.iter().rev();
        frames.find_map(|frame| frame.declares(name))
    }

    /// Whether anything that may still run reads the variable `name`.
    pub(super) fn read_later(&self, name: &str) -> bool {
        self.read_later_but(name, None)
    }

    /// The same, but for where `name` is the map of `cache`.
    pub(super) fn read_later_but(&self, name: &str, cache: Option<Cache<'_>>) -> bool {
        if is_operands(name) {
            return self.waits(name);
        }
        for frame in self.frames.iter().rev() {
            if frame.uses(name, cache, &self.uses) {
                return true;
            }
            if frame.declares(name).is_some() {
                return false;
            }
        }
        true
    }
}

/// How a call gives the parameter `index` of `params` its argument.
pub(super) fn slot_of(params: &[DartParam], index: usize) -> Slot {
    let positional = |param: &&DartParam| !param.is_named && param.name != RECEIVER;
    match params.get(index) {
        Some(param) if param.name == RECEIVER => Slot::Receiver,
        Some(param) if param.is_named => Slot::Named(param.argument_label().to_owned()),
        _ => Slot::At(params.iter().take(index).filter(positional).count()),
    }
}
