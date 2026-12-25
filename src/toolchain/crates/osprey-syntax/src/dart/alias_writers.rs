//! Which functions change a collection they are given, and which calls would
//! have to see that ([FLAVOR-DART-COLLECTION-ALIASES]). `void fill(List<int> xs)
//! { xs.add(1); }` is fine to call with a new list, and with a variable nothing
//! reads again. A constructor counts too, when it stores a parameter in a field
//! the program changes in place. Functions are told apart by name alone, so a
//! call through an interface finds each of its implementations.
use super::alias_frames::{Declared, Frame};
use super::alias_scan::Scan;
use super::ast::{
    DartArg, DartClass, DartCtor, DartDecl, DartExpr, DartField, DartFile, DartFn, DartParam,
    DartType, ParamFormal,
};
use super::collection_aliases::{answers, note, shares, Point, Refused, Shared};
use super::collection_ops::Kind;
use super::collection_writes::named;
use super::hierarchy::ProjectIndex;
use osprey_ast::Position;
use std::collections::{BTreeMap, BTreeSet};

/// The parameter that holds what an extension's method is called on.
const RECEIVER: &str = "this";

/// A parameter, as a call gives it its argument.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Slot {
    /// What an extension's method is called on.
    Receiver,
    At(usize),
    Named(String),
}

impl Slot {
    fn of(params: &[DartParam], index: usize) -> Option<Self> {
        let param = params.get(index)?;
        let positional = |param: &&DartParam| !param.is_named && param.name != RECEIVER;
        Some(match param {
            _ if param.name == RECEIVER => Self::Receiver,
            _ if param.is_named => Self::Named(param.argument_label().to_owned()),
            _ => Self::At(params.iter().take(index).filter(positional).count()),
        })
    }

    fn argument<'e>(&self, callee: &'e DartExpr, args: &'e [DartArg]) -> Option<&'e DartExpr> {
        let found = match self {
            Self::Receiver => match callee {
                DartExpr::Field { target, .. } => return Some(target),
                _ => None,
            },
            Self::At(index) => args.iter().filter(|arg| arg.name.is_none()).nth(*index),
            Self::Named(label) => args.iter().find(|arg| arg.name.as_ref() == Some(label)),
        };
        found.map(|arg| &arg.value)
    }
}

/// What a project changes in place: parameters by the name of their function
/// (`Box.` and `Box.of` for constructors), and fields by class, or by an empty
/// one for `box.items.add(1)`, whose class the scan does not know. Also the
/// names it gives another value after their first.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Writers {
    params: BTreeMap<String, BTreeSet<Slot>>,
    fields: BTreeSet<(String, String)>,
    rebound: BTreeSet<String>,
}

impl Writers {
    /// The writers of a whole project. A function that hands its parameter on
    /// to a writer is one too, so the scan runs until it finds no more.
    pub(super) fn of(files: &[&DartFile], project: &ProjectIndex) -> Self {
        let mut known = Self::default();
        loop {
            let mut scan = Scan::new(project, known.clone());
            for file in files {
                scan.file(file);
            }
            if scan.writers == known {
                return known;
            }
            known = scan.writers;
        }
    }

    fn add(&mut self, function: &str, slot: Slot) {
        let slots = self.params.entry(function.to_owned()).or_default();
        let _new = slots.insert(slot);
    }

    pub(super) fn rebind(&mut self, name: &str) {
        let _new = self.rebound.insert(name.to_owned());
    }

    /// Whether `name` may come to hold another collection than its first.
    pub(super) fn rebinds(&self, name: &str) -> bool {
        self.rebound.contains(name)
    }

    pub(super) fn add_field(&mut self, class: &str, field: &str) {
        let _new = self.fields.insert((class.to_owned(), field.to_owned()));
    }
}

/// What `file` does that another name for the same collection would miss.
pub(super) fn refused(file: &DartFile, project: &ProjectIndex) -> Refused {
    let mut scan = Scan::new(project, project.writers.clone());
    scan.file(file);
    scan.refused
}

/// A function with a name, and which of its parameters are collections.
pub(super) struct Owner<'p> {
    name: String,
    params: &'p [DartParam],
    collections: Vec<bool>,
}

impl<'p> Scan<'p> {
    pub(super) fn file(&mut self, file: &'p DartFile) {
        for decl in &file.decls {
            match decl {
                DartDecl::Class(class) => self.class(class),
                DartDecl::Enum { methods, .. } => {
                    for method in methods {
                        self.function(method);
                    }
                }
                DartDecl::Function(function) => self.function(function),
                DartDecl::Var(var) => self.apart(var.init.iter()),
                _ => {}
            }
        }
    }

    /// Values computed outside any function.
    fn apart(&mut self, values: impl Iterator<Item = &'p DartExpr>) {
        values.for_each(|value| self.expr(value, &mut Point::start()));
    }

    fn class(&mut self, class: &'p DartClass) {
        self.class = Some(class);
        for ctor in &class.constructors {
            self.constructor(class, ctor);
        }
        class
            .methods
            .iter()
            .for_each(|method| self.function(method));
        self.apart(class.fields.iter().filter_map(|field| field.init.as_ref()));
        self.class = None;
    }

    fn function(&mut self, function: &'p DartFn) {
        let Some(body) = &function.body else {
            return;
        };
        let mut at = Point::start();
        // An assignment or an operator gives its argument without a call.
        let called = !function.is_setter
            && function
                .name
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '$');
        if !called {
            return self.body(&function.params, &[], body, &mut at);
        }
        self.owned(&function.name, &function.params, |this| {
            this.body(&function.params, &[], body, &mut at);
        });
    }

    /// `run` inside the function `name`.
    pub(super) fn owned(
        &mut self,
        name: &str,
        params: &'p [DartParam],
        run: impl FnOnce(&mut Self),
    ) {
        let collections = params.iter().map(|param| self.is_collection(param));
        let owner = Owner {
            name: name.to_owned(),
            params,
            collections: collections.collect(),
        };
        self.owners.push(owner);
        run(self);
        drop(self.owners.pop());
    }

    fn constructor(&mut self, class: &'p DartClass, ctor: &'p DartCtor) {
        let name = format!("{}.{}", class.name, ctor.named.as_deref().unwrap_or(""));
        self.owned(&name, &ctor.params, |this| {
            for param in &ctor.params {
                let stores = param.formal != ParamFormal::Plain;
                if stores && this.changes_field(class, &param.name) {
                    let _known = this.changes_param(&ctor.params, &param.name);
                }
            }
            for init in &ctor.initializers {
                if let DartExpr::Assign { target, value, .. } = init
                    && let Some(given) = named(value)
                    && field_name(target).is_some_and(|field| this.changes_field(class, field))
                {
                    let _known = this.changes_param(&ctor.params, given);
                }
            }
            this.apart(ctor.initializers.iter());
            if let Some(body) = &ctor.body {
                this.body(&ctor.params, &[], body, &mut Point::start());
            }
        });
    }

    /// Whether `param` holds a collection, by its own type or its field's.
    fn is_collection(&self, param: &DartParam) -> bool {
        let field = || {
            let class = self.class.filter(|_| param.formal != ParamFormal::Plain)?;
            self.field(class, &param.name)?.ty.as_ref()
        };
        holds_collection(param.ty.as_ref().or_else(field))
    }

    /// The field `name` of `class`, its own or inherited.
    fn field<'c>(&'c self, class: &'c DartClass, name: &str) -> Option<&'c DartField> {
        let own = class.fields.iter().find(|field| field.name == name);
        own.or_else(|| self.field(self.superclass(class)?, name))
    }

    fn superclass(&self, class: &DartClass) -> Option<&DartClass> {
        let Some(DartType::Named { name, .. }) = &class.superclass else {
            return None;
        };
        let (_, parent) = self.project.classes.get(name)?;
        (parent.name != class.name).then_some(parent)
    }

    /// Whether the program changes the collection in a `field` of `class`.
    fn changes_field(&self, class: &DartClass, field: &str) -> bool {
        let known = |class: &str| {
            let key = (class.to_owned(), field.to_owned());
            self.writers.fields.contains(&key)
        };
        known("")
            || known(&class.name)
            || self
                .superclass(class)
                .is_some_and(|parent| self.changes_field(parent, field))
    }

    /// Notes that a function changes its parameter `name`; `false` when that is
    /// not one of a function that is called by name.
    fn changes_param(&mut self, params: &'p [DartParam], name: &str) -> bool {
        let Some(index) = params.iter().position(|param| param.name == name) else {
            return false;
        };
        let mut owners = self.owners.iter().rev();
        let Some(owner) = owners.find(|owner| std::ptr::eq(owner.params, params)) else {
            return false;
        };
        let known = owner.collections.get(index).copied().unwrap_or(false);
        let slot = Slot::of(params, index).filter(|_| known);
        let Some(slot) = slot else {
            return false;
        };
        self.writers.add(&owner.name, slot);
        true
    }

    /// Notes that the parameter `name` is changed where the scan is.
    pub(super) fn changes_own(&mut self, name: &str) -> bool {
        let mut frames = self.frames.iter().rev();
        let params = frames.find_map(|frame| match frame {
            Frame::Function(params) if frame.declares(name).is_some() => Some(*params),
            _ => None,
        });
        params.is_some_and(|params| self.changes_param(params, name))
    }

    /// What declares `name` in the functions around here.
    pub(super) fn declaration(&self, name: &str) -> Option<Declared> {
        let mut frames = self.frames.iter().rev();
        frames.find_map(|frame| frame.declares(name))
    }

    /// Whether anything that may still run uses the variable `name`.
    pub(super) fn used_later(&self, name: &str) -> bool {
        for frame in self.frames.iter().rev() {
            if frame.uses(name) {
                return true;
            }
            if frame.declares(name).is_some() {
                return false;
            }
        }
        true
    }

    /// Refuses a call that gives a writer a collection something else reads.
    pub(super) fn given_to_writer(
        &mut self,
        callee: &DartExpr,
        args: &[DartArg],
        pos: Position,
        at: &Point,
    ) {
        let (names, function) = self.called(callee);
        let slots = names
            .iter()
            .filter_map(|name| self.writers.params.get(name));
        let slots: BTreeSet<Slot> = slots.flatten().cloned().collect();
        for slot in slots {
            let given = slot.argument(callee, args).map_or_else(Vec::new, answers);
            for part in given {
                if shares(part) == Some(Shared::Name) && self.seen_after(part, at) {
                    let message = given_refusal(&function, part);
                    note(&mut self.refused.calls, message, pos);
                }
            }
        }
    }

    /// Refuses `field = value` when the program changes what the field holds and
    /// something else still reads `value`.
    pub(super) fn stored_in(&mut self, field: &str, value: &DartExpr, at: &Point) {
        let mut classes = self.project.classes.values().map(|(_, class)| class);
        let changed = classes.any(|class| {
            let own = class.fields.iter().find(|own| own.name == field);
            own.is_some_and(|own| holds_collection(own.ty.as_ref()))
                && self.changes_field(class, field)
        });
        for part in answers(value).into_iter().filter(|_| changed) {
            if shares(part) == Some(Shared::Name) && self.seen_after(part, at) {
                let message = format!(
                    "`{field}` is changed in place, and {} would not see that, as it does in \
                     Dart. Store a copy in `{field}`",
                    spelled(part)
                );
                note(&mut self.refused.always, message, self.near);
            }
        }
    }

    /// Whether a change to what `given` holds has to be seen through it.
    fn seen_after(&mut self, given: &DartExpr, at: &Point) -> bool {
        let Some(name) = named(given) else {
            return true;
        };
        if self.used_later(name) {
            return true;
        }
        match at.names.get(name) {
            None => false,
            Some(Shared::Caller) => !self.changes_own(name),
            Some(Shared::Name | Shared::Items) => true,
        }
    }

    /// The names the writers know what `callee` calls by, and how it is spelled.
    fn called(&self, callee: &DartExpr) -> (Vec<String>, String) {
        let made = match callee {
            DartExpr::Ident(class) => self.constructor_of(class, None),
            DartExpr::Field { target, field } => {
                named(target).and_then(|class| self.constructor_of(class, Some(field)))
            }
            _ => None,
        };
        if let Some(made) = made {
            let spelled = made.strip_suffix('.').unwrap_or(&made).to_owned();
            return (vec![made], spelled);
        }
        match callee {
            DartExpr::Ident(name) => (vec![name.clone()], name.clone()),
            DartExpr::Field { field, .. } => {
                let extensions = self.project.extensions.iter();
                let members = extensions.filter(|extension| extension.member == *field);
                let mut names: Vec<_> = members.map(|member| member.function.clone()).collect();
                names.push(field.clone());
                (names, field.clone())
            }
            _ => (Vec::new(), String::new()),
        }
    }

    fn constructor_of(&self, class: &str, name: Option<&String>) -> Option<String> {
        let (_, class) = self.project.classes.get(class)?;
        let mut constructors = class.constructors.iter();
        let found = constructors.any(|ctor| ctor.named.as_ref() == name);
        found.then(|| format!("{}.{}", class.name, name.map_or("", String::as_str)))
    }

    /// Refuses a writer used as a value: what calls it cannot be told.
    pub(super) fn used_as_value(&mut self, value: &DartExpr) {
        let (name, function) = match value {
            DartExpr::Ident(name) => {
                let local = self.declaration(name);
                (name, local != Some(Declared::Variable))
            }
            DartExpr::Field { field, .. } => (field, self.is_only_a_method(field)),
            _ => return,
        };
        if function && self.writers.params.contains_key(name) {
            let message = format!(
                "`{name}` changes a collection it is given, which a call through a variable \
                 would lose. Call `{name}` directly"
            );
            note(&mut self.refused.always, message, self.near);
        }
    }

    fn is_only_a_method(&self, name: &str) -> bool {
        let mut classes = self.project.classes.values().map(|(_, class)| class);
        let field = classes.clone().any(|class| {
            let getter = |method: &DartFn| method.is_getter && method.name == name;
            class.fields.iter().any(|field| field.name == name) || class.methods.iter().any(getter)
        });
        !field && classes.any(|class| class.methods.iter().any(|method| method.name == name))
    }

    /// The arguments a constructor call stores in fields as they are.
    pub(super) fn fields_given<'e>(
        &self,
        callee: &'e DartExpr,
        args: &'e [DartArg],
    ) -> Vec<&'e DartExpr> {
        let (class, constructor) = match callee {
            DartExpr::Ident(class) => (Some(class.as_str()), None),
            DartExpr::Field { target, field } => (named(target), Some(field)),
            _ => (None, None),
        };
        let class = class.and_then(|class| self.project.classes.get(class));
        let mut constructors = class.iter().flat_map(|(_, class)| &class.constructors);
        let made = constructors.find(|ctor| ctor.named.as_ref() == constructor);
        let params = made.map_or(&[][..], |ctor| &ctor.params);
        let stored = params.iter().enumerate();
        let stored = stored.filter(|(_, param)| param.formal != ParamFormal::Plain);
        let slots = stored.filter_map(|(index, _)| Slot::of(params, index));
        slots
            .filter_map(|slot| slot.argument(callee, args))
            .collect()
    }
}

fn holds_collection(ty: Option<&DartType>) -> bool {
    ty.and_then(Kind::of).is_some()
}

/// The field `items` or `this.items` names.
fn field_name(target: &DartExpr) -> Option<&str> {
    match target {
        DartExpr::Field { target, field } if named(target) == Some("this") => Some(field),
        _ => named(target),
    }
}

fn given_refusal(function: &str, given: &DartExpr) -> String {
    let given = spelled(given);
    format!(
        "`{function}` changes a collection it is given, and {given} would not see that, as it \
         does in Dart. Give `{function}` a copy, or let it return the new collection"
    )
}

fn spelled(value: &DartExpr) -> String {
    match value {
        DartExpr::Ident(name) | DartExpr::Field { field: name, .. } => format!("`{name}`"),
        _ => "the collection it comes from".to_owned(),
    }
}
