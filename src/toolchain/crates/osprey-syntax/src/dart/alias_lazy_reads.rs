//! Changes to what lazy code still reads ([FLAVOR-DART-LAZY-READS]). A lazy
//! collection holds a `Thing::State` for each variable and field that its code
//! reads, and each collection a local among them holds. While something may
//! still ask it for an item, a change to one of them is refused.
use super::alias_events::Event;
use super::alias_frames::Frame;
use super::alias_given::plain;
use super::alias_lazy::{is_lazy, Spelled, UNKNOWN};
use super::alias_project::Code;
use super::alias_resizes::Touch;
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs, Part, Thing};
use super::alias_told::{Act, By, Cell};
use super::alias_types::Value;
use super::alias_wording::{given_refusal, lazy_refusal};
use super::ast::{DartArg, DartExpr};
use super::collection_ops::Kind;
use super::operator_calls::OperatorCalls;
use super::parser::YIELD_ACC;
use std::collections::BTreeSet;

/// The function of a `Thing::State` that any function with a name like that may
/// read, for lazy code that calls one which can't be followed.
const ANY: usize = usize::MAX;

/// What lazy code was found to read so far.
#[derive(Default)]
struct Found {
    objs: Objs,
    /// The names that no local has.
    outer: BTreeSet<String>,
    /// The function literals it calls.
    met: BTreeSet<usize>,
    /// The objects it names.
    objects: Objs,
}

/// What the lazy code of `views` reads for each item.
pub(super) fn read_by(views: &Objs, at: &Point) -> Objs {
    let read = |view: &Obj| at.heap.cells.get(&(*view, Part::Reads));
    let held = views.iter().filter_map(read);
    held.flat_map(|held| held.keys().copied()).collect()
}

impl<'p> Scan<'p> {
    /// Notes what the function among `args` reads each time that something asks
    /// for an item of `views`, which the method `name` of `target` made.
    pub(super) fn reads_later(
        &mut self,
        views: &Objs,
        (target, name, args): (&DartExpr, &str, &[DartArg]),
        at: &mut Point,
    ) {
        let kind = self.type_of(target, super::alias_types::STEPS);
        let is_map = kind.as_ref().and_then(Kind::of) == Some(Kind::Map);
        if is_lazy(name) && !is_map && !views.is_empty() {
            let read = self.read_in(Spelled::in_lazy(self.operators(), args), at);
            self.hold_read(views, &read, at);
        }
    }

    /// The same for the body around, which returns `value`, if that is a
    /// `sync*`: `views` are what it answers.
    pub(super) fn yields(&mut self, value: Option<&DartExpr>, views: &Objs, at: &mut Point) {
        if !matches!(value, Some(DartExpr::Ident(name)) if name == YIELD_ACC) {
            return;
        }
        if let Some(read) = self.read_by_body(at) {
            self.hold_read(views, &read, at);
        }
    }

    /// What the body around reads, its parameters included.
    fn read_by_body(&mut self, at: &Point) -> Option<Objs> {
        let is_own = |frame: &Frame<'_>| matches!(frame, Frame::Function(_));
        let own = self.frames.iter().rposition(is_own)?;
        let [Frame::Function(params), Frame::Block(stmts, _), ..] = *self.frames.get(own..)? else {
            return None;
        };
        let mut read = self.read_in(Spelled::in_code(self.operators(), stmts, &[]), at);
        let scope = self.building.last().map_or(0, |building| building.scope);
        for index in 0..params.len() {
            let given = self.param(scope, params, index);
            let is_read = |obj: &&Obj| !self.object_params.contains(**obj);
            read.extend(given.iter().filter(is_read));
        }
        Some(read)
    }

    pub(super) const fn operators(&self) -> &'p OperatorCalls {
        &self.project.index.shows.operators
    }

    fn hold_read(&mut self, views: &Objs, read: &Objs, at: &mut Point) {
        for view in views {
            let heap = &mut at.heap;
            heap.put(&mut self.things, *view, Part::Reads, read, false);
        }
    }

    /// What code reads that spells `code`.
    pub(super) fn read_in(&mut self, code: Spelled<'p>, at: &Point) -> Objs {
        self.read_with(Found::default(), vec![code], at)
    }

    /// What the functions among `given` read, and those, for the lazy code that
    /// calls them.
    pub(super) fn read_through(&mut self, given: &Objs, at: &Point) -> Objs {
        let mut found = Found::default();
        let functions = given.iter().map(|obj| self.function_code(*obj, &mut found));
        let code = functions.flatten().collect();
        let mut read = self.read_with(found, code, at);
        read.extend(given);
        read
    }

    fn read_with(&mut self, mut found: Found, mut left: Vec<Spelled<'p>>, at: &Point) -> Objs {
        if self.class.is_some() {
            found.objects = self.this(at);
        }
        while let Some(code) = left.pop() {
            left.extend(self.read_code(code, &mut found, at));
            if left.is_empty() {
                left = self.read_kept(&mut found, at);
            }
        }
        self.with_states(found)
    }

    /// Notes what `code` reads, and answers the code of the functions it calls.
    fn read_code(&mut self, code: Spelled<'p>, found: &mut Found, at: &Point) -> Vec<Spelled<'p>> {
        let is_local = |name: &str| at.heap.names.contains_key(name);
        found.outer.extend(code.far_from(is_local));
        found.outer.extend(code.members);
        let (own, outer): (Vec<_>, Vec<_>) = code.used.into_iter().partition(|name| is_local(name));
        found.outer.extend(outer);
        let mut called = Vec::new();
        for name in own {
            if self.project.lazy.is_read(&name) {
                let state = self.local_state(&name);
                let _new = found.objs.insert(self.things.id(state));
            }
            let is_called = code.called.contains(&name);
            called.extend(self.read_local(&name, is_called, found, at));
        }
        called
    }

    /// What was `found`, and the fields and variables outside among that.
    fn with_states(&mut self, found: Found) -> Objs {
        let mut objs = found.objs;
        let lazy = &self.project.lazy;
        if lazy.is_unknown(&found.outer) {
            for name in lazy.unknown() {
                let _new = objs.insert(self.things.id(Thing::State(name.clone(), ANY)));
            }
        }
        for name in lazy.read_by(&found.outer) {
            let _new = objs.insert(self.things.id(Thing::State(name.to_owned(), 0)));
        }
        objs
    }

    /// Notes what the fields it reads hold, and answers the code of the functions
    /// among that.
    fn read_kept(&mut self, found: &mut Found, at: &Point) -> Vec<Spelled<'p>> {
        let mut code = Vec::new();
        for field in self.project.lazy.functions_in(&found.outer) {
            let heap = &at.heap;
            let held = heap.read(&mut self.things, &found.objects, &Part::field(field));
            self.is_followed(&held, found);
            code.extend(self.read_held(&held, found));
        }
        code
    }

    /// Notes what the local `name` holds, and answers the code of the functions
    /// among that.
    fn read_local(
        &mut self,
        name: &str,
        is_called: bool,
        found: &mut Found,
        at: &Point,
    ) -> Vec<Spelled<'p>> {
        let held = at.heap.names.get(name).cloned().unwrap_or_default();
        let kind = self.value_of(&DartExpr::Ident(name.to_owned()));
        if matches!(kind, Value::Object(_)) {
            found.objects.extend(&held);
            return Vec::new();
        }
        if is_called {
            self.is_followed(&held, found);
        }
        self.read_held(&held, found)
    }

    /// Notes that what `held` stands for is called, which no function is known for.
    fn is_followed(&self, held: &Objs, found: &mut Found) {
        let is_known = |obj: &Obj| {
            let site = self.things.function_site(*obj);
            let is_code = |site| self.literals.contains_key(&site) || self.torn.contains_key(&site);
            site.map_or_else(|| self.things.is_given(*obj), is_code)
        };
        if held.is_empty() || !held.iter().all(is_known) {
            let _new = found.outer.insert(UNKNOWN.to_owned());
        }
    }

    fn read_held(&self, held: &Objs, found: &mut Found) -> Vec<Spelled<'p>> {
        let is_read = |obj: &&Obj| self.things.function_site(**obj).is_none();
        found.objs.extend(held.iter().filter(is_read));
        let functions = held.iter().map(|obj| self.function_code(*obj, found));
        functions.flatten().collect()
    }

    /// The code of `obj`, if that is a function which was not `found` yet.
    fn function_code(&self, obj: Obj, found: &mut Found) -> Option<Spelled<'p>> {
        let site = self.things.function_site(obj)?;
        if !found.met.insert(site) {
            return None;
        }
        let torn = self.torn.get(&site).into_iter().flatten();
        let torn = torn.filter_map(|id| self.project.functions.get(*id));
        found
            .outer
            .extend(torn.map(|function| function.name.clone()));
        let literal = self.literals.get(&site)?;
        Some(Spelled::of(self.operators(), literal.params, literal.body))
    }

    /// The variable `name` of the function that is scanned.
    fn local_state(&self, name: &str) -> Thing {
        Thing::State(name.to_owned(), self.current.saturating_add(1))
    }

    /// Another variable `name` starts: what read the one before keeps that.
    pub(super) fn starts_anew(&mut self, name: &str, at: &mut Point) {
        if let Some(state) = self.things.find(&self.local_state(name)) {
            at.heap.cells.forget(state);
        }
    }

    /// Notes that the local `name` gets another value.
    pub(super) fn local_changes(&mut self, name: &str, at: &mut Point) {
        if self.project.lazy.is_read(name) && !self.steps(name) {
            let own = self.local_state(name);
            self.state_changes(own, name, at);
        }
    }

    /// Whether `name` is the variable of a `for` that goes on to its next turn,
    /// which has a new one in Dart.
    fn steps(&self, name: &str) -> bool {
        self.loops.stepping
            && matches!(self.frames.last(), Some(frame @ Frame::Loop(_)) if frame.declares(name).is_some())
    }

    /// The same for a field or a variable outside, unless a constructor gives it
    /// to the object it makes.
    pub(super) fn field_changes(&mut self, cell: &Cell, at: &mut Point) {
        let Cell::Field(of, field) = cell else {
            return;
        };
        let code = self
            .project
            .functions
            .get(self.current)
            .map(|own| &own.code);
        let makes = matches!(code, Some(Code::Constructor(..)))
            && of.iter().all(|of| *self.things.get(*of) == Thing::This);
        if self.project.lazy.is_read(plain(field)) && !makes {
            self.state_changes(Thing::State(plain(field).to_owned(), 0), plain(field), at);
        }
    }

    fn state_changes(&mut self, state: Thing, name: &str, at: &mut Point) {
        let states = Objs::from([self.things.id(state)]);
        let by = By::Write {
            base: name,
            sure: true,
        };
        self.states_change(&states, Act { by, pos: self.near }, at);
    }

    /// Notes that the fields which hold `objs`, or what those are in, change.
    pub(super) fn holders_change(&mut self, objs: &Objs, act: Act<'_>, at: &mut Point) {
        if self.project.lazy.is_empty() || objs.is_empty() {
            return;
        }
        let above = at.heap.cells.above(&self.things, objs);
        let fields: BTreeSet<_> = above
            .iter()
            .flat_map(|obj| self.fields_of(*obj, at))
            .collect();
        let states = fields.into_iter().map(|field| Thing::State(field, 0));
        let states = states.chain(self.locals_of(&above, at));
        let states = states.map(|state| self.things.id(state)).collect();
        self.states_change(&states, act, at);
    }

    /// The locals that hold one of `objs`, as far as a function reads them that
    /// can't be followed.
    fn locals_of(&self, objs: &Objs, at: &Point) -> Vec<Thing> {
        let unknown = self.project.lazy.unknown();
        let names = at.heap.names.iter();
        let held = names.filter(|(name, held)| unknown.contains(*name) && !held.is_disjoint(objs));
        held.map(|(name, _)| self.local_state(name)).collect()
    }

    /// The fields that hold `obj`, as far as lazy code reads them.
    fn fields_of(&self, obj: Obj, at: &Point) -> Vec<String> {
        let parts = at.heap.cells.holders(obj).map(|(_, part)| part);
        let own = match self.things.get(obj) {
            Thing::Part(_, part) => Some(part),
            _ => None,
        };
        let fields = parts.chain(own).filter_map(Part::name);
        let fields = fields.map(|field| plain(&field).to_owned());
        fields
            .filter(|field| self.project.lazy.is_read(field))
            .collect()
    }

    /// Notes that `states` change, and refuses that when lazy code reads one
    /// later.
    pub(super) fn states_change(&mut self, states: &Objs, act: Act<'_>, at: &mut Point) {
        if states.is_empty() {
            return;
        }
        self.tell_touched(states, Touch::State, act.by);
        let states = &self.with_changed(states, at);
        self.reads_change(states, act, at);
        self.changes_given(self.loops.walks.iter(), states, act, at);
        self.tell_later(states, at);
        if self.reporting && self.is_read_later(&self.with_any(states), at) {
            self.refuse_call(lazy_refusal(act.by), act.pos);
        }
    }

    /// Notes that a function runs which can't be followed, and may change what any
    /// function does that is used as a value. Whoever calls this one is told, as
    /// it may be about a local there.
    pub(super) fn may_change_any(&mut self, at: &mut Point) {
        if self.project.lazy.changes_any {
            let any = Objs::from([self.things.id(Thing::State(UNKNOWN.to_owned(), 0))]);
            let act = Act {
                by: By::Other,
                pos: self.near,
            };
            self.states_change(&any, act, at);
        }
    }

    /// `states`, and, when a function that can't be followed is among what they
    /// stand for, all that it may change. It may be any that code elsewhere has.
    fn with_changed(&mut self, states: &Objs, at: &mut Point) -> Objs {
        let any = self.things.find(&Thing::State(UNKNOWN.to_owned(), 0));
        let mut all = states.clone();
        let Some(any) = any.filter(|any| states.contains(*any)) else {
            return all;
        };
        for name in &self.project.lazy.changed_by_any {
            if let Some(id) = self.things.find(&self.local_state(name)) {
                let _new = all.insert(id);
            }
            if let Some(id) = self.things.find(&Thing::State(name.clone(), 0)) {
                let _new = all.insert(id);
            }
        }
        let mut functions = self.functions_held(at);
        functions.extend(&*at.heap.escaped);
        self.may_run_each(&functions, any, at);
        all
    }

    /// The functions that something holds, which code elsewhere may call. An
    /// assignment gives one away as an argument does.
    fn functions_held(&self, at: &Point) -> Objs {
        if self.literals.is_empty() && self.torn.is_empty() {
            return Objs::new();
        }
        let sites = self.literals.keys().chain(self.torn.keys());
        let objs = sites.flat_map(|site| self.things.functions_at_site(*site));
        objs.copied()
            .filter(|obj| at.heap.kept.contains(*obj) || at.heap.cells.holds_any(*obj))
            .collect()
    }

    /// The collections that a function changes which can't be followed, if one is
    /// among what `changed` stands for. One that a call is given is told there.
    pub(super) fn touched_by_any(&mut self, changed: &Objs, at: &Point) -> Objs {
        let any = self.things.find(&Thing::State(UNKNOWN.to_owned(), 0));
        if !any.is_some_and(|any| changed.contains(any)) {
            return Objs::new();
        }
        let functions = self.functions_held(at);
        let touched = self.touched_by_each(&functions, &mut at.clone());
        touched.collections()
    }

    /// Tells whoever calls the functions around what is read after `states` changed.
    fn tell_later(&mut self, states: &Objs, at: &Point) {
        let is_given = |state: &Obj| self.may_be_given(*state);
        let given: Vec<Obj> = states.iter().copied().filter(is_given).collect();
        let later = self.given_later(at).into_iter();
        let later: Objs = later.flat_map(|(_, given)| given).collect();
        if !given.is_empty() && !later.is_empty() {
            self.happened(Event::Apart(given, later), None);
        }
    }

    /// Why a call of `function` is refused that has `changed` what it reads
    /// through another name.
    pub(super) fn apart_refusal(&self, changed: &Objs, function: &str, by: By<'_>) -> String {
        let is_state = |obj: &Obj| matches!(self.things.get(*obj), Thing::State(..));
        if changed.iter().any(is_state) {
            lazy_refusal(by)
        } else {
            given_refusal(function, "another name it reads")
        }
    }

    /// `objs`, and what a function that can't be followed may read of them.
    pub(super) fn with_any(&self, objs: &Objs) -> Objs {
        let mut all = objs.clone();
        for obj in objs {
            if let Thing::State(name, _) = self.things.get(*obj)
                && let Some(any) = self.things.find(&Thing::State(name.clone(), ANY))
            {
                let _new = all.insert(any);
            }
        }
        all
    }

    /// Whether a lazy collection that reads one of `states` may still be used.
    fn is_read_later(&self, states: &Objs, at: &Point) -> bool {
        let mut views = states
            .iter()
            .flat_map(|state| at.heap.cells.holders(*state));
        views.any(|(view, _)| self.is_alive(*view, at))
    }
}
