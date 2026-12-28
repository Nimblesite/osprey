//! What a name or a member stands for in a Dart project, and what is given to
//! a field ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_scan::{Point, Scan};
use super::alias_summaries::Given;
use super::alias_things::{Objs, Part, Thing};
use super::alias_told::{Cell, Place};
use super::alias_types::{Value, ITEM_OF, VIEWS};
use super::alias_values::nowhere;
use super::ast::DartExpr;
use super::collection_ops::is_mutator;

/// A member of a class, by the nearest class that has it.
pub(super) enum Member {
    /// The class that declares the field, and whether it is static.
    Field(String, bool),
    Getter,
    Method,
}

impl<'p> Scan<'p> {
    pub(super) fn world(&mut self) -> Objs {
        self.made(Thing::World)
    }

    /// What `this` names here.
    pub(super) fn this(&mut self, at: &Point) -> Objs {
        match at.heap.names.get("this") {
            Some(objs) => objs.clone(),
            None => self.made(Thing::This),
        }
    }

    pub(super) fn is_local(&self, name: &str, at: &Point) -> bool {
        at.heap.names.contains_key(name) || self.declaration(name).is_some()
    }

    pub(super) fn member(&self, class: &str, name: &str) -> Option<Member> {
        self.project.kin(class).into_iter().find_map(|owner| {
            let (_, class) = self.project.index.classes.get(&owner)?;
            if let Some(field) = class.fields.iter().find(|field| field.name == name) {
                return Some(Member::Field(owner, field.is_static));
            }
            let mut methods = class.methods.iter();
            let method = methods.find(|method| method.name == name && !method.is_setter)?;
            Some(if method.is_getter {
                Member::Getter
            } else {
                Member::Method
            })
        })
    }

    /// The thing and the field that hold `name`, of `owner` or static.
    pub(super) fn field_cell(
        &mut self,
        holders: &Objs,
        class: &str,
        fixed: bool,
        name: &str,
    ) -> Cell {
        if fixed {
            Cell::Field(self.world(), format!("{class}.{name}"))
        } else {
            self.cell_of(holders, name)
        }
    }

    /// The field `name` of `holders`.
    pub(super) fn cell_of(&mut self, holders: &Objs, name: &str) -> Cell {
        let part = Part::field(name);
        let holders = holders.iter();
        let holders = holders.map(|of| self.things.holder(*of, &part));
        Cell::Field(holders.collect(), name.to_owned())
    }

    pub(super) fn cell_place(&mut self, cell: Cell, at: &Point) -> Place {
        let objs = match &cell {
            Cell::Field(of, field) => {
                let part = Part::field(field);
                at.heap.read(&mut self.things, of, &part)
            }
            Cell::Name(_) | Cell::Nowhere => Objs::new(),
        };
        Place {
            objs,
            cell,
            inside: false,
        }
    }

    pub(super) fn name_place(&mut self, node: &'p DartExpr, name: &str, at: &mut Point) -> Place {
        if self.is_local(name, at) {
            let objs = at.heap.names.get(name).cloned().unwrap_or_default();
            self.called_elsewhere(name, &objs);
            let (cell, inside) = match self.stands_for.get(name) {
                Some(known) => (known.place.cell.clone(), known.place.inside),
                None => (Cell::Name(name.to_owned()), false),
            };
            return Place { objs, cell, inside };
        }
        if name == "this" || name == "super" {
            return nowhere(self.this(at));
        }
        if let Some(class) = self.class.map(|class| class.name.clone()) {
            match self.member(&class, name) {
                Some(Member::Field(owner, fixed)) => {
                    let this = self.this(at);
                    let cell = self.field_cell(&this, &owner, fixed, name);
                    return self.cell_place(cell, at);
                }
                Some(Member::Getter) => {
                    let run = self.project.members(Some(&class), name);
                    let given = Given::to(self.this(at), Vec::new());
                    return nowhere(self.run_any(&run, &given, node, true, at));
                }
                Some(Member::Method) => {
                    let ids = self.project.members(Some(&class), name);
                    let this = self.this(at);
                    return nowhere(self.torn_off(node, name, ids, &this, at));
                }
                None => {}
            }
        }
        if self.project.has_variable(name) {
            let cell = Cell::Field(self.world(), name.to_owned());
            return self.cell_place(cell, at);
        }
        let ids = self.project.top_level(name).to_vec();
        if self.project.index.top_getters.contains(name) && !ids.is_empty() {
            return nowhere(self.run_any(&ids, &Given::default(), node, true, at));
        }
        nowhere(self.torn_off(node, name, ids, &Objs::new(), at))
    }

    pub(super) fn member_place(
        &mut self,
        node: &'p DartExpr,
        target: &'p DartExpr,
        field: &'p str,
        at: &mut Point,
    ) -> Place {
        if let Some(owner) = self.static_owner(target).map(str::to_owned) {
            return self.static_place(node, &owner, field, at);
        }
        let kind = self.value_of(target);
        let place = self.place(target, at);
        if let Value::Object(class) = &kind {
            return match self.member(class, field) {
                Some(Member::Field(owner, fixed)) => {
                    let cell = self.field_cell(&place.objs, &owner, fixed, field);
                    self.cell_place(cell, at)
                }
                Some(Member::Method) => {
                    let ids = self.project.members(Some(class), field);
                    nowhere(self.torn_off(node, field, ids, &place.objs, at))
                }
                _ => {
                    let run = self.project.members(Some(class), field);
                    let given = Given::to(place.objs, Vec::new());
                    nowhere(self.run_any(&run, &given, node, true, at))
                }
            };
        }
        if matches!(field, "first" | "last") {
            let items = self.items(&place.objs, at);
            if kind == Value::Collection || !items.is_empty() {
                return Place {
                    objs: items,
                    inside: true,
                    ..place
                };
            }
        }
        let mut objs = self.answered_member(node, &place.objs, field, at);
        if kind == Value::Unknown {
            let part = Part::field(field);
            objs.extend(at.heap.read(&mut self.things, &place.objs, &part));
            if matches!(field, "key" | "value") {
                objs.extend(&place.objs);
            }
            let ids = self.project.members(None, field);
            let getters = ids.iter().copied().filter(|id| self.is_getter(*id));
            let getters: Vec<_> = getters.collect();
            let given = Given::to(place.objs, Vec::new());
            objs.extend(self.run_any(&getters, &given, node, false, at));
        }
        nowhere(objs)
    }

    fn is_getter(&self, id: usize) -> bool {
        use super::alias_project::Code;
        let function = self.project.functions.get(id);
        function.is_some_and(
            |function| matches!(&function.code, Code::Function(function) if function.is_getter),
        )
    }

    fn static_place(
        &mut self,
        node: &'p DartExpr,
        owner: &str,
        field: &str,
        at: &mut Point,
    ) -> Place {
        match self.member(owner, field) {
            Some(Member::Field(owner, _)) => {
                let world = self.world();
                let cell = self.field_cell(&world, &owner, true, field);
                self.cell_place(cell, at)
            }
            Some(Member::Getter) => {
                let run = self.project.members(Some(owner), field);
                nowhere(self.run_any(&run, &Given::default(), node, true, at))
            }
            Some(Member::Method) => {
                let ids = self.project.members(Some(owner), field);
                nowhere(self.torn_off(node, field, ids, &Objs::new(), at))
            }
            None => nowhere(Objs::new()),
        }
    }

    /// What the member `name` of a collection answers.
    fn answered_member(&mut self, node: &DartExpr, of: &Objs, name: &str, at: &mut Point) -> Objs {
        if of.is_empty() {
            return Objs::new();
        }
        if VIEWS.contains(&name) {
            return self.view(node, &[of], None, at);
        }
        if ITEM_OF.contains(&name) || matches!(name, "current" | "iterator") {
            self.items(of, at)
        } else {
            Objs::new()
        }
    }

    /// A lazy collection made at `node` that reads `sources`, with `items` of
    /// its own when it changes them.
    pub(super) fn view(
        &mut self,
        node: &DartExpr,
        sources: &[&Objs],
        items: Option<&Objs>,
        at: &mut Point,
    ) -> Objs {
        let site = self.runs(node, at);
        let made = self.make(site, 0, false);
        for source in sources {
            let source: Objs = source.iter().copied().filter(|of| *of != made).collect();
            at.heap
                .put(&mut self.things, made, Part::Source, &source, false);
        }
        if let Some(items) = items {
            at.heap
                .put(&mut self.things, made, Part::Item, items, false);
        }
        Objs::from([made])
    }
}

/// How a message names what `target` is.
pub(super) fn spelled(target: &DartExpr) -> String {
    match target {
        DartExpr::Ident(name) | DartExpr::Field { field: name, .. } => name.clone(),
        DartExpr::NullCheck(inner, _)
        | DartExpr::Index { target: inner, .. }
        | DartExpr::Cast { expr: inner, .. }
        | DartExpr::Assign { target: inner, .. }
        | DartExpr::Cascade { target: inner, .. } => spelled(inner),
        DartExpr::Call { callee, .. } => match callee.as_ref() {
            DartExpr::Field { target, field }
                if is_mutator(field) || ITEM_OF.contains(&field.as_str()) =>
            {
                spelled(target)
            }
            callee => spelled(callee),
        },
        _ => "this".to_owned(),
    }
}
