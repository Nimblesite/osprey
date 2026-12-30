//! What a Dart program gives a field or an item, and what a new object starts
//! as ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_frames::Frame;
use super::alias_implied::Asks;
use super::alias_imports::Given;
use super::alias_members::{spelled, Member};
use super::alias_resizes::Through;
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs, Part, Thing};
use super::alias_told::{Act, By, Cell, Place};
use super::alias_types::{item_type, Value, ITEM_OF, STEPS};
use super::ast::{DartClass, DartCtor, DartExpr, DartType, DartVar, ParamFormal};
use super::collection_ops::Kind;
use super::collection_writes::{named, written_base, MEMBERS};
use super::constants::outer;
use super::implied_calls::SET;
use osprey_ast::Position;

/// The field without the class a static one is kept under.
pub(super) fn plain(field: &str) -> &str {
    field.rsplit_once('.').map_or(field, |(_, name)| name)
}

impl<'p> Scan<'p> {
    pub(super) fn declared(&mut self, var: &'p DartVar, at: &mut Point) {
        self.near = var.pos;
        let objs = match &var.init {
            Some(init @ DartExpr::Lambda { .. }) => self.literal(init, None, true, at),
            Some(init) => self.value(init, at),
            None => Objs::new(),
        };
        let plain = self.value_of_type(var.ty.as_ref()) == Value::Plain;
        let objs = if plain { Objs::new() } else { objs };
        self.starts_anew(&var.name, at);
        drop(self.since.narrowed.remove(&var.name));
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
            Some(_) => objs = self.compounded_or_joined((op, name), value, [known, objs], at),
        }
        self.local_holds(name, &objs, at);
        objs
    }

    /// The value that `name op= value` gives, where `known` is what `name` held
    /// and `objs` what `value` answered.
    fn compounded_or_joined(
        &mut self,
        (op, name): (Option<&str>, &str),
        value: &DartExpr,
        [known, objs]: [Objs; 2],
        at: &mut Point,
    ) -> Objs {
        let held = Asks::new(&known, self.name_type(name, STEPS));
        let own = self.compounded(value, op, held, &objs, at);
        own.unwrap_or_else(|| self.combined(value, &[known, objs], at))
    }

    fn local_holds(&mut self, name: &str, objs: &Objs, at: &mut Point) {
        drop(self.since.narrowed.remove(name));
        let _before = at.heap.names.insert(name.to_owned(), objs.clone());
        self.local_changes(name, at);
    }

    /// Gives `name`, which is no local, what `value` answers.
    pub(super) fn outer_given(
        &mut self,
        name: &'p str,
        op: Option<&str>,
        value: &'p DartExpr,
        at: &mut Point,
    ) -> Objs {
        let class = self.class.map(|class| class.name.clone());
        let member = class.as_deref().and_then(|class| self.member(class, name));
        let outer = self.project.top_level(&setter(name)).to_vec();
        if member.is_none() && !outer.is_empty() {
            let objs = self.value(value, at);
            let given = Given::to(Objs::new(), vec![objs.clone()]);
            let _nothing = self.run_any(&outer, &given, value, true, at);
            return objs;
        }
        let cell = match (member, class) {
            (Some(Member::Field(owner, fixed)), _) => {
                let this = self.this(at);
                self.field_cell(&this, &owner, fixed, name)
            }
            (_, Some(class)) if !self.project.members(Some(&class), &setter(name)).is_empty() => {
                let this = self.this(at);
                return self.set(this, Some(&class), name, value, at);
            }
            _ => Cell::Field(self.world(), name.to_owned()),
        };
        self.field_given(&cell, (op, self.name_type(name, STEPS)), value, at)
    }

    /// Runs the setter `name` of `of`.
    fn set(
        &mut self,
        of: Objs,
        class: Option<&str>,
        name: &str,
        value: &'p DartExpr,
        at: &mut Point,
    ) -> Objs {
        let objs = self.value(value, at);
        let run = self.project.members(class, &setter(name));
        let given = Given::to(of, vec![objs.clone()]);
        let _nothing = self.run_any(&run, &given, value, class.is_some(), at);
        objs
    }

    /// `cell = value`, or `cell op= value`, for a field.
    fn field_given(
        &mut self,
        cell: &Cell,
        (op, ty): (Option<&str>, Option<DartType>),
        value: &'p DartExpr,
        at: &mut Point,
    ) -> Objs {
        let exempt = op.is_none().then(|| cell.clone());
        let before = std::mem::replace(&mut self.rebinding, exempt);
        let mut objs = self.value(value, at);
        self.rebinding = before;
        if let Some(sign) = op.filter(|op| *op != "??") {
            let known = self.cell_place(cell.clone(), at).objs;
            let held = Asks::new(&known, ty);
            let own = self.compounded(value, op, held, &objs, at);
            objs = match sign {
                _ if own.is_some() => own.unwrap_or_default(),
                "+" if self.value_of(value) != Value::Plain => {
                    self.combined(value, &[known, objs], at)
                }
                _ => Objs::new(),
            };
        }
        self.field_holds(cell, &objs, op != Some("??"), at);
        objs
    }

    /// Puts `objs` in the field `cell`, in place of what is there if it is `sure`.
    fn field_holds(&mut self, cell: &Cell, objs: &Objs, sure: bool, at: &mut Point) {
        if let Cell::Field(of, field) = cell {
            self.gets_another(of, field);
            let lone = sure && of.len() == 1;
            for holder in of {
                let alone = lone && self.things.is_single(*holder);
                self.store(*holder, field, objs, alone, at);
            }
        }
        self.field_changes(cell, at);
    }

    /// Notes that the field `field` of `of` is given another value.
    fn gets_another(&mut self, of: &Objs, field: &str) {
        let _new = self.rebound.insert(field.to_owned());
        if of.iter().any(|of| *self.things.get(*of) == Thing::World) {
            let _new = self.rebound.insert(outer(field));
        }
    }

    /// Puts `objs` in the field `field` of `of`.
    pub(super) fn store(&mut self, of: Obj, field: &str, objs: &Objs, alone: bool, at: &mut Point) {
        let part = Part::field(field);
        let of = self.things.holder(of, &part);
        let _before = self.stored.insert((of, field.to_owned()), self.near);
        at.heap.put(&mut self.things, of, part, objs, alone);
    }

    /// `target = value`, or `target op= value`, for an item or a member.
    pub(super) fn member_given(
        &mut self,
        target: &'p DartExpr,
        op: Option<&str>,
        value: &'p DartExpr,
        pos: Position,
        at: &mut Point,
    ) -> Objs {
        let ty = self.type_of(target, STEPS);
        match target {
            DartExpr::NullCheck(inner, _) => self.member_given(inner, op, value, pos, at),
            DartExpr::Index { target, index, .. } => {
                self.index_given((target, index), op, (value, pos), at)
            }
            DartExpr::Field { target, field } => {
                if let Some(owner) = self.static_owner(target).map(str::to_owned) {
                    let world = self.world();
                    let cell = self.field_cell(&world, &owner, true, field);
                    return self.field_given(&cell, (op, ty), value, at);
                }
                let kind = self.value_of(target);
                let place = self.before(vec![value], |this| this.place(target, at));
                let own = MEMBERS.iter().any(|(name, _)| name == field);
                if own && !matches!(kind, Value::Object(_)) {
                    let objs = self.value(value, at);
                    self.written(&place, target, pos, at);
                    if field == "length" {
                        self.resized_there(&place, target, pos, at);
                    } else {
                        self.reset_there(&place, (target, None), pos, at);
                    }
                    self.put_items(&place.objs, &objs, at);
                    return objs;
                }
                let class = match &kind {
                    Value::Object(class) => Some(class.as_str()),
                    _ => None,
                };
                let member = class.and_then(|class| self.member(class, field));
                let set = !self.project.members(class, &setter(field)).is_empty();
                if set && !matches!(member, Some(Member::Field(..))) {
                    return self.set(place.objs, class, field, value, at);
                }
                let cell = self.cell_of(&place.objs, field);
                self.field_given(&cell, (op, ty), value, at)
            }
            _ => self.value(value, at),
        }
    }

    /// `target[index] op= value`, at `pos`.
    fn index_given(
        &mut self,
        (target, index): (&'p DartExpr, &'p DartExpr),
        op: Option<&str>,
        (value, pos): (&'p DartExpr, Position),
        at: &mut Point,
    ) -> Objs {
        let place = self.before(vec![index, value], |this| this.place(target, at));
        let key = self.before(vec![value], |this| this.value(index, at));
        let mut objs = self.before(self.read_by_write(target), |this| this.value(value, at));
        if op.is_some() {
            objs = self.item_compounded((target, &place), (op, value), (&key, objs), at);
        }
        if !self.item_set((target, &place), [&key, &objs], value, at) {
            self.item_written(&place, (target, index), pos, at);
            self.put_items(&place.objs, &objs, at);
        }
        objs
    }

    /// The operator `[]=` of `target`, and whether that is an object, which has
    /// no items of its own.
    fn item_set(
        &mut self,
        (target, place): (&DartExpr, &Place),
        [key, objs]: [&Objs; 2],
        node: &DartExpr,
        at: &mut Point,
    ) -> bool {
        let ty = self.type_of(target, STEPS);
        let given = Given::to(place.objs.clone(), vec![key.clone(), objs.clone()]);
        let _nothing = self.operated(node, (SET, ty.as_ref()), &given, at);
        matches!(self.value_of_type(ty.as_ref()), Value::Object(_))
    }

    /// The value that `target[key] op= value` gives, once `value` answered `objs`.
    fn item_compounded(
        &mut self,
        (target, place): (&DartExpr, &Place),
        (op, value): (Option<&str>, &DartExpr),
        (key, objs): (&Objs, Objs),
        at: &mut Point,
    ) -> Objs {
        let given = Given::to(place.objs.clone(), vec![key.clone()]);
        let got = self.item_got(target, target, &given, at);
        let known = got.unwrap_or_else(|| self.items(&place.objs, at));
        let ty = self.type_of(target, STEPS).as_ref().and_then(item_type);
        let own = self.compounded(value, op, Asks::new(&known, ty), &objs, at);
        own.unwrap_or(objs)
    }

    /// Notes the write to the item `index` of `target` at `pos`.
    fn item_written(
        &mut self,
        place: &Place,
        (target, index): (&DartExpr, &DartExpr),
        pos: Position,
        at: &mut Point,
    ) {
        self.written(place, target, pos, at);
        if self.may_add(target, &place.objs, index) {
            self.resized_there(place, target, pos, at);
        } else {
            self.reset_there(place, (target, Some(index)), pos, at);
        }
    }

    /// What a write to an item of `target` reads. A place past the end is an error,
    /// so it reads how long the list is by then. Any key of a map can be written.
    fn read_by_write(&self, target: &'p DartExpr) -> Vec<&'p DartExpr> {
        let kind = self.type_of(target, STEPS).as_ref().and_then(Kind::of);
        let is_map = kind == Some(Kind::Map);
        (!is_map).then_some(target).into_iter().collect()
    }

    /// Puts `objs` among the items of each collection of `into`.
    pub(super) fn put_items(&mut self, into: &Objs, objs: &Objs, at: &mut Point) {
        for obj in into {
            at.heap.put(&mut self.things, *obj, Part::Item, objs, false);
        }
    }

    /// Notes the in-place write to `place`, which `target` spells.
    pub(super) fn written(&mut self, place: &Place, target: &DartExpr, pos: Position, at: &Point) {
        let Some((base, sure, pos)) = self.write_to(place, target, pos) else {
            return;
        };
        if let Cell::Field(_, field) = &place.cell {
            let owner = self.owner_of(target);
            let _new = self
                .grown
                .insert((owner, plain(field).to_owned(), place.inside));
        }
        let by = By::Write { base: &base, sure };
        self.changes(place, by, pos, at);
    }

    /// The same for one that may change how many items there are.
    pub(super) fn resized_there(
        &mut self,
        place: &Place,
        target: &DartExpr,
        pos: Position,
        at: &mut Point,
    ) {
        if let Some((base, sure, pos)) = self.write_to(place, target, pos) {
            let by = By::Write { base: &base, sure };
            self.resized(&place.objs, Act { by, pos }, at);
        }
    }

    /// The same for one that puts other items in place, only the one at `index` where that is known.
    pub(super) fn reset_there(
        &mut self,
        place: &Place,
        (target, index): (&DartExpr, Option<&DartExpr>),
        pos: Position,
        at: &mut Point,
    ) {
        if let Some((base, sure, pos)) = self.write_to(place, target, pos) {
            let by = By::Write { base: &base, sure };
            let places = std::slice::from_ref(place);
            self.reset(&place.objs, Through { index, places }, Act { by, pos }, at);
        }
    }

    /// How the write at `pos` to `place` names `target`, whether that is surely a
    /// collection, and where it is told. Nothing for a target that is none.
    fn write_to(
        &self,
        place: &Place,
        target: &DartExpr,
        pos: Position,
    ) -> Option<(String, bool, Position)> {
        let kind = self.value_of(target);
        if matches!(kind, Value::Object(_) | Value::Plain) {
            return None;
        }
        let (named, pos) = match (target, self.receivers.last()) {
            (DartExpr::CascadeReceiver(_), Some((_, cascade, receiver))) => (*receiver, *cascade),
            _ => (item_owner(place, target), pos),
        };
        Some((self.known_as(named), kind == Value::Collection, pos))
    }

    /// How a message names `target`.
    fn known_as(&self, target: &DartExpr) -> String {
        let name = spelled(target);
        let known = self.stands_for.get(&name);
        known.map_or(name, |known| known.spelled.clone())
    }

    /// The class that declares the field `target` names, or an empty name.
    fn owner_of(&self, target: &DartExpr) -> String {
        let (class, field) = match written_base(target) {
            DartExpr::Ident(name) => (self.class.map(|class| class.name.clone()), name),
            DartExpr::Field { target, field } => match self.value_of(target) {
                Value::Object(class) => (Some(class), field),
                _ => (None, field),
            },
            _ => return String::new(),
        };
        match class.and_then(|class| self.member(&class, field)) {
            Some(Member::Field(owner, _)) => owner,
            _ => String::new(),
        }
    }

    /// What the fields of a new object start as.
    pub(super) fn fields_start(&mut self, class: &'p DartClass, at: &mut Point) {
        let this = self.things.id(Thing::This);
        for field in class.fields.iter().filter(|field| !field.is_static) {
            self.field_starts(this, &field.name, field.init.as_ref(), field.pos, at);
        }
    }

    pub(super) fn field_starts(
        &mut self,
        of: Obj,
        name: &'p str,
        init: Option<&'p DartExpr>,
        pos: Position,
        at: &mut Point,
    ) {
        let Some(init) = init else {
            return;
        };
        self.near = pos;
        let objs = self.value(init, at);
        self.store(of, name, &objs, true, at);
    }

    pub(super) fn constructor(
        &mut self,
        class: &'p DartClass,
        ctor: &'p DartCtor,
        held: &[Objs],
        mut at: Point,
    ) {
        self.near = ctor.pos;
        let this = self.things.id(Thing::This);
        self.fields_start(class, &mut at);
        let bound = ctor.params.iter().zip(held);
        let bound: Vec<_> = bound
            .map(|(param, objs)| (param.name.clone(), objs.clone()))
            .collect();
        self.frames.push(Frame::Function(&ctor.params));
        self.scoped(&bound, &mut at, |scan, at| {
            for (param, objs) in ctor.params.iter().zip(held) {
                if param.formal != ParamFormal::Plain {
                    scan.store(this, &param.name, objs, true, at);
                }
            }
            for init in &ctor.initializers {
                match init {
                    DartExpr::Assign { target, value, .. } => {
                        let objs = scan.value(value, at);
                        if let Some(field) = field_name(target) {
                            scan.store(this, field, &objs, true, at);
                        }
                    }
                    _ => drop(scan.value(init, at)),
                }
            }
        });
        let _done = self.frames.pop();
        match &ctor.body {
            Some(body) => self.body(&ctor.params, held, body, at),
            None => self.left(at),
        }
    }
}

fn setter(name: &str) -> String {
    format!("set_{name}")
}

/// The field `items` or `this.items` names.
fn field_name(target: &DartExpr) -> Option<&str> {
    match target {
        DartExpr::Field { target, field } if named(target) == Some("this") => Some(field),
        _ => named(target),
    }
}

/// What a message names for a write at `place`: the collection itself, where
/// `target` is one of its items, such as `list.first`.
fn item_owner<'e>(place: &Place, target: &'e DartExpr) -> &'e DartExpr {
    match target {
        DartExpr::Field { target, field } if place.inside && ITEM_OF.contains(&field.as_str()) => {
            target
        }
        _ => target,
    }
}
