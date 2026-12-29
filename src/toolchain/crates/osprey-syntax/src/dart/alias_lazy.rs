//! What the lazy code of a project reads by name
//! ([FLAVOR-DART-LAZY-READS]): the function given to a `map` or a `where`, and
//! the body of a `sync*`, with all that they call. Dart runs them when an item
//! is asked for, so a variable or field they read must not change before that.
use super::alias_project::{Code, Function};
use super::ast::{
    DartArg, DartClass, DartCtor, DartDecl, DartExpr, DartFile, DartFnBody, DartParam, DartStmt,
    DartType,
};
use super::branch_effects::own_values;
use super::collection_ops::{is_mutator, Kind};
use super::hierarchy::ProjectIndex;
use super::lazy_code::{declared, is_generator, LAZY};
use super::local_slots::direct_children;
use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeSet<String>;

/// What code uses that calls a function which can't be followed from there, such
/// as an item of a list. That may be any function used as a value.
pub(super) const UNKNOWN: &str = "?";

/// The member `field` of an object that can't be told.
fn far(field: &str) -> String {
    format!("{UNKNOWN}.{field}")
}

/// What code spells.
#[derive(Default)]
pub(super) struct Spelled {
    /// The names it uses and does not declare.
    pub(super) used: Names,
    /// The members it reads or calls, operators included.
    pub(super) members: Names,
    /// The names that it gives another value, or that lead to what it changes.
    changed: Names,
    /// What the lazy code in it uses, its own names included.
    lazy: Names,
    /// The members it uses of each name but `this`.
    of_names: BTreeSet<(String, String)>,
    /// The names it calls and does not declare.
    pub(super) called: Names,
    /// What the function literals in it use.
    literals: Names,
    /// What it names without a call, which may be a function.
    values: Names,
}

impl Spelled {
    pub(super) fn of(params: &[DartParam], body: &DartFnBody) -> Self {
        let mut found = match body {
            DartFnBody::Expr(value) => Self::in_code(&[], &[value]),
            DartFnBody::Block(stmts, _) => Self::in_code(stmts, &[]),
        };
        found.declares(&names_of(params));
        found
    }

    pub(super) fn in_code(stmts: &[DartStmt], values: &[&DartExpr]) -> Self {
        let mut found = Self::default();
        for stmt in stmts {
            found.stmt(stmt);
        }
        for value in values {
            found.expr(value);
        }
        if is_generator(stmts) {
            let all: Names = found.all().collect();
            found.lazy.extend(all);
        }
        let mut own = Names::new();
        declared(stmts.iter(), &mut own);
        found.declares(&own);
        found
    }

    /// The names that are its `own`. What such a one holds can't be told from
    /// outside, unless it is a function literal.
    fn declares(&mut self, own: &Names) {
        if !self.called.is_disjoint(own) {
            self.members.extend([UNKNOWN.to_owned()]);
        }
        let far: Vec<_> = self.far_from(|name| !own.contains(name)).collect();
        self.members.extend(far);
        self.of_names.retain(|(name, _)| !own.contains(name));
        self.used.retain(|name| !own.contains(name));
        self.called.retain(|name| !own.contains(name));
    }

    /// A constructor without a body calls that of the parent.
    fn of_parent(class: &DartClass) -> Self {
        Self {
            used: class.superclass.iter().filter_map(name_of).collect(),
            ..Self::default()
        }
    }

    fn of_constructor(class: &DartClass, ctor: &DartCtor) -> Self {
        let mut found = Self::of_parent(class);
        if let Some(body) = &ctor.body {
            found.take(Self::of(&ctor.params, body));
        }
        let set: Vec<_> = ctor.initializers.iter().collect();
        let mut set = Self::in_code(&[], &set);
        set.declares(&names_of(&ctor.params));
        found.take(set);
        found
    }

    /// Every name in it.
    fn all(&self) -> impl Iterator<Item = String> + '_ {
        let far = self.far_from(|_| false);
        self.used.iter().chain(&self.members).cloned().chain(far)
    }

    /// The members it uses of names that are not `known`.
    pub(super) fn far_from<'s>(
        &'s self,
        known: impl Fn(&str) -> bool + 's,
    ) -> impl Iterator<Item = String> + 's {
        let unknown = self.of_names.iter().filter(move |(name, _)| !known(name));
        unknown.map(|(_, field)| far(field))
    }

    fn stmt(&mut self, stmt: &DartStmt) {
        match stmt {
            DartStmt::Assign { name, .. } => self.changed.extend([name.clone()]),
            DartStmt::MemberAssign { target, .. } => self.changes(target),
            DartStmt::Loop(lp) => {
                let run = lp.condition.iter().chain(&lp.updates);
                run.for_each(|value| self.expr(value));
            }
            _ => {}
        }
        for value in own_values(stmt) {
            self.expr(value);
        }
        for inner in stmt.nested_statements() {
            self.stmt(inner);
        }
    }

    fn expr(&mut self, expr: &DartExpr) {
        if let DartExpr::Ident(name) | DartExpr::Field { field: name, .. } = expr {
            self.values.extend([name.clone()]);
        }
        match expr {
            DartExpr::Ident(name) => self.used.extend([name.clone()]),
            DartExpr::Field { target, field } => self.member(target, field),
            DartExpr::Binary { op, .. } => self.members.extend([op.clone()]),
            DartExpr::Index { .. } => self.members.extend(["[]".to_owned()]),
            DartExpr::Interpolated(_) => self.members.extend(["toString".to_owned()]),
            DartExpr::Lambda { params, body, .. } => return self.literal(params, body),
            DartExpr::Assign { target, .. } => self.changes(target),
            DartExpr::Call { callee, args, .. } => return self.call(callee, args),
            _ => {}
        }
        for child in direct_children(expr) {
            self.expr(child);
        }
    }

    fn literal(&mut self, params: &[DartParam], body: &DartFnBody) {
        let inner = Self::of(params, body);
        self.literals.extend(inner.all());
        self.take(inner);
    }

    fn member(&mut self, target: &DartExpr, field: &str) {
        self.members.extend([field.to_owned()]);
        match target {
            DartExpr::Ident(name) if name == "this" || name == "super" => {}
            DartExpr::Ident(name) => self.of_names.extend([(name.clone(), field.to_owned())]),
            _ => self.members.extend([far(field)]),
        }
    }

    fn call(&mut self, callee: &DartExpr, args: &[DartArg]) {
        self.calls(callee);
        let given: Vec<_> = args.iter().map(|arg| &arg.value).collect();
        if let DartExpr::Field { target, field } = callee {
            if is_mutator(field) {
                self.changes(target);
            }
            if is_lazy(field) {
                self.lazy.extend(Self::in_lazy(args).all());
            }
        }
        for value in given {
            self.expr(value);
        }
    }

    /// The lazy code that is given as `args`: the function comes last.
    pub(super) fn in_lazy(args: &[DartArg]) -> Self {
        let given: Vec<_> = args.iter().map(|arg| &arg.value).collect();
        let mut found = Self::in_code(&[], &given);
        let function = args.iter().rfind(|arg| arg.name.is_none());
        if let Some(function) = function {
            found.calls(&function.value);
        }
        found
    }

    /// Notes that it calls `function`.
    fn calls(&mut self, function: &DartExpr) {
        match function {
            DartExpr::Ident(name) => {
                self.used.extend([name.clone()]);
                self.called.extend([name.clone()]);
            }
            DartExpr::Field { target, field } if field == "call" => self.calls(target),
            DartExpr::Field { target, field } => {
                self.member(target, field);
                self.expr(target);
            }
            DartExpr::Lambda { .. } => self.expr(function),
            _ => {
                self.members.extend([UNKNOWN.to_owned()]);
                self.expr(function);
            }
        }
    }

    fn take(&mut self, inner: Self) {
        self.used.extend(inner.used);
        self.members.extend(inner.members);
        self.changed.extend(inner.changed);
        self.lazy.extend(inner.lazy);
        self.called.extend(inner.called);
        self.of_names.extend(inner.of_names);
        self.literals.extend(inner.literals);
        self.values.extend(inner.values);
    }

    /// Notes every name on the way to the `place` that a write is to.
    fn changes(&mut self, place: &DartExpr) {
        if let DartExpr::Ident(name) | DartExpr::Field { field: name, .. } = place {
            let _new = self.changed.insert(name.clone());
        }
        let ways = direct_children(place);
        ways.iter().take(1).for_each(|place| self.changes(place));
    }
}

fn names_of(params: &[DartParam]) -> Names {
    params.iter().map(|param| param.name.clone()).collect()
}

/// Whether the member `name` runs the function it is given item by item.
pub(super) fn is_lazy(name: &str) -> bool {
    LAZY.contains(&name) || name == "generate"
}

/// What the lazy code of a project may read.
#[derive(Default)]
pub(super) struct Lazy {
    /// What the code of each name uses.
    code: BTreeMap<String, Names>,
    /// The variables and fields that may change.
    changing: Names,
    /// Those of them that some lazy code reads.
    read: Names,
    /// The fields that hold a function.
    functions: Names,
    /// What a function reads that can't be followed.
    unknown: Names,
}

impl Lazy {
    pub(super) fn of(
        files: &[&DartFile],
        functions: &[Function<'_>],
        index: &ProjectIndex,
    ) -> Self {
        let mut found = Self::default();
        let mut all = Spelled::default();
        for function in functions {
            all.take(found.function(function));
        }
        found.names_extensions(index);
        found.functions = functions_kept(files, index);
        found.follows_no_far_function();
        found.changing = &collections(files) | &all.changed;
        found.unknown = found.read_by_any(functions, &all);
        found.read = &found.read_by(all.lazy) | &found.unknown;
        found
    }

    /// What the functions read that are used as values in `all`.
    fn read_by_any(&self, functions: &[Function<'_>], all: &Spelled) -> Names {
        let names = functions.iter().map(|function| function.name.clone());
        let values = &names.collect() & &all.values;
        reached(&self.code, &values | &all.literals)
    }

    /// What calls a function that a field of its object holds can't be followed
    /// where that object can't be told.
    fn follows_no_far_function(&mut self) {
        let mut calls = self.functions.clone();
        loop {
            let code = self.code.iter();
            let more =
                code.filter(|(name, used)| !calls.contains(*name) && !used.is_disjoint(&calls));
            let more: Vec<_> = more.map(|(name, _)| name.clone()).collect();
            if more.is_empty() {
                break;
            }
            calls.extend(more);
        }
        for name in calls {
            let _new = self
                .code
                .insert(far(&name), Names::from([UNKNOWN.to_owned()]));
        }
    }

    /// An extension's method is called by its own name.
    fn names_extensions(&mut self, index: &ProjectIndex) {
        for extension in &index.extensions {
            let used = self.code.get(&extension.function).cloned();
            self.uses(&extension.member, used.unwrap_or_default());
        }
    }

    /// What a function reads that can't be followed.
    pub(super) const fn unknown(&self) -> &Names {
        &self.unknown
    }

    /// Whether code that uses `names` calls a function that can't be followed.
    pub(super) fn is_unknown(&self, names: &Names) -> bool {
        reached(&self.code, names.clone()).contains(UNKNOWN)
    }

    /// The fields among `names`, or that what they call reads, that hold a function.
    pub(super) fn functions_in(&self, names: &Names) -> Names {
        if self.functions.is_empty() {
            return Names::new();
        }
        let mut found = reached(&self.code, names.clone());
        found.retain(|name| self.functions.contains(name));
        found
    }

    /// Notes what `function` uses, for whoever calls it.
    fn function(&mut self, function: &Function<'_>) -> Spelled {
        let spelled = match &function.code {
            Code::Function(own) => own.body.as_ref().map(|body| Spelled::of(&own.params, body)),
            Code::Constructor(class, ctor) => Some(Spelled::of_constructor(class, ctor)),
            Code::Implicit(class) => Some(Spelled::of_parent(class)),
            Code::TopLevel(file) => return self.values(file),
        };
        let spelled = spelled.unwrap_or_default();
        let class = function
            .class
            .filter(|_| !matches!(function.code, Code::Function(_)));
        let name = class.map_or(&function.name, |class| &class.name);
        self.uses(name, spelled.all());
        spelled
    }

    /// Notes what the variables and fields of `file` start as. One that is
    /// `late`, static or outside a class does when it is first read.
    fn values(&mut self, file: &DartFile) -> Spelled {
        let mut all = Spelled::default();
        for (name, _, init) in file.decls.iter().flat_map(variables) {
            let init: Vec<_> = init.iter().collect();
            let spelled = Spelled::in_code(&[], &init);
            self.uses(name, spelled.all());
            all.take(spelled);
        }
        all
    }

    fn uses(&mut self, name: &str, used: impl IntoIterator<Item = String>) {
        self.code.entry(name.to_owned()).or_default().extend(used);
    }

    /// The variables and fields that code which uses `names` reads, or what it
    /// calls, as far as they may change.
    pub(super) fn read_by(&self, names: Names) -> Names {
        let mut read = reached(&self.code, names);
        read.retain(|name| self.changing.contains(name));
        read
    }

    /// Whether some lazy code may read the variable or field `name`.
    pub(super) fn is_read(&self, name: &str) -> bool {
        self.read.contains(name)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.read.is_empty()
    }
}

/// `names`, and all that the `code` of each uses.
fn reached(code: &BTreeMap<String, Names>, names: Names) -> Names {
    let mut left: Vec<String> = names.iter().cloned().collect();
    let mut found = names;
    while let Some(name) = left.pop() {
        for used in code.get(&name).into_iter().flatten() {
            if found.insert(used.clone()) {
                left.push(used.clone());
            }
        }
    }
    found
}

/// The variables and fields that may hold a collection, which changes in place.
fn collections(files: &[&DartFile]) -> Names {
    let may_hold = |ty: Option<&DartType>| {
        let name = ty.and_then(name_of);
        let any = ["dynamic", "Object", "Iterable"];
        name.is_none_or(|name| any.contains(&name.as_str())) || ty.and_then(Kind::of).is_some()
    };
    let decls = files.iter().flat_map(|file| &file.decls);
    let held = decls
        .flat_map(variables)
        .filter(|(_, ty, _)| may_hold(ty.as_ref()));
    held.map(|(name, ..)| name.clone()).collect()
}

fn functions_kept(files: &[&DartFile], index: &ProjectIndex) -> Names {
    let decls = files.iter().flat_map(|file| &file.decls);
    let is_function = |ty: &Option<DartType>| match ty.as_ref().map(DartType::non_nullable) {
        Some(DartType::Function { .. }) => true,
        Some(DartType::Named { name, .. }) => index.typedefs.contains_key(name),
        _ => false,
    };
    let held = decls.flat_map(variables);
    let held = held.filter(|(_, ty, _)| is_function(ty));
    held.map(|(name, ..)| name.clone()).collect()
}

/// A variable or field: its name, its type and what it starts as.
type Variable<'f> = (&'f String, &'f Option<DartType>, &'f Option<DartExpr>);

fn variables(decl: &DartDecl) -> Vec<Variable<'_>> {
    match decl {
        DartDecl::Var(var) => vec![(&var.name, &var.ty, &var.init)],
        DartDecl::Class(class) => {
            let fields = class.fields.iter();
            fields
                .map(|field| (&field.name, &field.ty, &field.init))
                .collect()
        }
        _ => Vec::new(),
    }
}

fn name_of(ty: &DartType) -> Option<String> {
    match ty.non_nullable() {
        DartType::Named { name, .. } => Some(name.clone()),
        _ => None,
    }
}
