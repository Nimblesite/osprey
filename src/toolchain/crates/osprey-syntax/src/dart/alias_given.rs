//! What a Dart program gives a field or an item, and what a new object starts
//! as ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_frames::Frame;
use super::alias_imports::Given;
use super::alias_members::{spelled, Member};
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs, Part, Thing};
use super::alias_told::{By, Cell, Place};
use super::alias_types::{Value, ITEM_OF, STEPS};
use super::ast::{DartClass, DartCtor, DartExpr, ParamFormal};
use super::collection_ops::Kind;
use super::collection_writes::{named, written_base, MEMBERS};
use super::constants::outer;
use osprey_ast::Position;

/// The field without the class a static one is kept under.
pub(super) fn plain(field: &str) -> &str {
    field.rsplit_once('.').map_or(field, |(_, name)| name)
}

impl<'p> Scan<'p> {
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
        self.field_given(&cell, op, value, at)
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
        op: Option<&str>,
        value: &'p DartExpr,
        at: &mut Point,
    ) -> Objs {
        let exempt = op.is_none().then(|| cell.clone());
        let before = std::mem::replace(&mut self.rebinding, exempt);
        let mut objs = self.value(value, at);
        self.rebinding = before;
        if let Some(op) = op.filter(|op| *op != "??") {
            let known = self.cell_place(cell.clone(), at).objs;
            objs = match op {
                "+" if self.value_of(value) != Value::Plain => {
                    self.combined(value, &[known, objs], at)
                }
                _ => Objs::new(),
            };
        }
        if let Cell::Field(of, field) = cell {
            self.gets_another(of, field);
            let lone = op != Some("??") && of.len() == 1;
            for holder in of {
                let alone = lone && self.things.is_single(*holder);
                self.store(*holder, field, &objs, alone, at);
            }
        }
        objs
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
        match target {
            DartExpr::NullCheck(inner, _) => self.member_given(inner, op, value, pos, at),
            DartExpr::Index { target, index, .. } => {
                let kind = self.value_of(target);
                let place = self.before(vec![index, value], |this| this.place(target, at));
                let key = self.before(vec![value], |this| this.value(index, at));
                // A place past the end is an error, so the write reads how long
                // the list is by then. Any key of a map can be written.
                let is_map =
                    self.type_of(target, STEPS).as_ref().and_then(Kind::of) == Some(Kind::Map);
                let read = if is_map {
                    vec![]
                } else {
                    vec![target.as_ref()]
                };
                let objs = self.before(read, |this| this.value(value, at));
                if let Value::Object(class) = &kind {
                    let run = self.project.members(Some(class), "[]=");
                    let given = Given::to(place.objs, vec![key, objs.clone()]);
                    let _nothing = self.run_any(&run, &given, value, true, at);
                    return objs;
                }
                self.written(&place, target, pos, at);
                self.put_items(&place.objs, &objs, at);
                objs
            }
            DartExpr::Field { target, field } => {
                if let Some(owner) = self.static_owner(target).map(str::to_owned) {
                    let world = self.world();
                    let cell = self.field_cell(&world, &owner, true, field);
                    return self.field_given(&cell, op, value, at);
                }
                let kind = self.value_of(target);
                let place = self.before(vec![value], |this| this.place(target, at));
                let own = MEMBERS.iter().any(|(name, _)| name == field);
                if own && !matches!(kind, Value::Object(_)) {
                    let objs = self.value(value, at);
                    self.written(&place, target, pos, at);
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
                self.field_given(&cell, op, value, at)
            }
            _ => self.value(value, at),
        }
    }

    /// Puts `objs` among the items of each collection of `into`.
    pub(super) fn put_items(&mut self, into: &Objs, objs: &Objs, at: &mut Point) {
        for obj in into {
            at.heap.put(&mut self.things, *obj, Part::Item, objs, false);
        }
    }

    /// Notes the in-place write to `place`, which `target` spells.
    pub(super) fn written(&mut self, place: &Place, target: &DartExpr, pos: Position, at: &Point) {
        let kind = self.value_of(target);
        let sure = kind == Value::Collection;
        if matches!(kind, Value::Object(_) | Value::Plain) {
            return;
        }
        let pos = match (target, self.receivers.last()) {
            (DartExpr::CascadeReceiver(_), Some((_, cascade, _))) => *cascade,
            _ => pos,
        };
        if let Cell::Field(_, field) = &place.cell {
            let owner = self.owner_of(target);
            let _new = self
                .grown
                .insert((owner, plain(field).to_owned(), place.inside));
        }
        let base = match (target, self.receivers.last()) {
            (DartExpr::CascadeReceiver(_), Some((_, _, receiver))) => spelled(receiver),
            (DartExpr::Field { target, field }, _)
                if place.inside && ITEM_OF.contains(&field.as_str()) =>
            {
                spelled(target)
            }
            _ => spelled(target),
        };
        let known = self
            .stands_for
            .get(&base)
            .map(|known| known.spelled.clone());
        let base = known.unwrap_or(base);
        let by = By::Write { base: &base, sure };
        self.changes(place, by, pos, at);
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
