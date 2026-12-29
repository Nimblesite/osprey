//! What the lazy code of a project reads by name
//! ([FLAVOR-DART-LAZY-READS]): the function given to a `map` or a `where`, and
//! the body of a `sync*`, with all that they call. Dart runs them when an item
//! is asked for, so a variable or field they read must not change before that.
use super::alias_project::{Code, Function};
use super::ast::{
    DartArg, DartClass, DartCtor, DartDecl, DartExpr, DartFile, DartFnBody, DartParam, DartStmt,
    DartType, DartVar,
};
use super::branch_effects::own_values;
use super::collection_ops::{is_mutator, Kind};
use super::hierarchy::ProjectIndex;
use super::lazy_code::{declared, is_generator, LAZY};
use super::local_slots::direct_children;
use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeSet<String>;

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
    /// What each local function in it uses.
    local: Vec<(String, Names)>,
    /// What the arguments of each call of a name use.
    given: Vec<(String, Names)>,
}

impl Spelled {
    pub(super) fn of(params: &[DartParam], body: &DartFnBody) -> Self {
        match body {
            DartFnBody::Expr(value) => Self::in_code(params, &[], &[value]),
            DartFnBody::Block(stmts, _) => Self::in_code(params, stmts, &[]),
        }
    }

    pub(super) fn in_code(params: &[DartParam], stmts: &[DartStmt], values: &[&DartExpr]) -> Self {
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
        let mut own: Names = params.iter().map(|param| param.name.clone()).collect();
        declared(stmts.iter(), &mut own);
        found.used.retain(|name| !own.contains(name));
        found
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
        found.take(Self::in_code(&ctor.params, &[], &set));
        found
    }

    /// Every name in it.
    fn all(&self) -> impl Iterator<Item = String> + '_ {
        self.used.iter().chain(&self.members).cloned()
    }

    fn stmt(&mut self, stmt: &DartStmt) {
        match stmt {
            DartStmt::Vars(vars) => vars.iter().for_each(|var| self.var(var)),
            DartStmt::Assign { name, .. } => self.changed.extend([name.clone()]),
            DartStmt::MemberAssign { target, value, .. } => self.sets(target, value),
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

    /// What a local function uses counts where lazy code calls it.
    fn var(&mut self, var: &DartVar) {
        if let Some(DartExpr::Lambda { params, body, .. }) = &var.init {
            let used = Self::of(params, body).all().collect();
            self.local.push((var.name.clone(), used));
        }
    }

    fn expr(&mut self, expr: &DartExpr) {
        match expr {
            DartExpr::Ident(name) => self.used.extend([name.clone()]),
            DartExpr::Field { field: name, .. } | DartExpr::Binary { op: name, .. } => {
                self.members.extend([name.clone()]);
            }
            DartExpr::Index { .. } => self.members.extend(["[]".to_owned()]),
            DartExpr::Interpolated(_) => self.members.extend(["toString".to_owned()]),
            DartExpr::Lambda { params, body, .. } => self.take(Self::of(params, body)),
            DartExpr::Assign { target, value, .. } => self.sets(target, value),
            DartExpr::Call { callee, args, .. } => self.call(callee, args),
            _ => {}
        }
        for child in direct_children(expr) {
            self.expr(child);
        }
    }

    fn sets(&mut self, place: &DartExpr, value: &DartExpr) {
        self.changes(place);
        let used = Self::in_code(&[], &[], &[value]).used;
        self.given.push((String::new(), used));
    }

    fn call(&mut self, callee: &DartExpr, args: &[DartArg]) {
        let (DartExpr::Ident(name) | DartExpr::Field { field: name, .. }) = callee else {
            return;
        };
        let given: Vec<_> = args.iter().map(|arg| &arg.value).collect();
        let given = Self::in_code(&[], &[], &given);
        if let DartExpr::Field { target, .. } = callee {
            if is_mutator(name) {
                self.changes(target);
            }
            if is_lazy(name) {
                self.lazy.extend(given.all());
            }
        }
        self.given.push((name.clone(), given.used));
    }

    fn take(&mut self, inner: Self) {
        self.used.extend(inner.used);
        self.members.extend(inner.members);
        self.changed.extend(inner.changed);
        self.lazy.extend(inner.lazy);
        self.local.extend(inner.local);
        self.given.extend(inner.given);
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
}

impl Lazy {
    pub(super) fn of(
        files: &[&DartFile],
        functions: &[Function<'_>],
        index: &ProjectIndex,
    ) -> Self {
        let mut found = Self::default();
        let mut all = Spelled::default();
        let mut lend = Vec::new();
        for function in functions {
            let spelled = found.function(function);
            lend.push(Lends::of(function, &spelled));
            all.take(spelled);
        }
        found.names_extensions(index);
        found.functions = functions_kept(files, index);
        found.changing = &collections(files) | &all.changed;
        found.read = found.read_with(all, &lend);
        found
    }

    /// An extension's method is called by its own name.
    fn names_extensions(&mut self, index: &ProjectIndex) {
        for extension in &index.extensions {
            let used = self.code.get(&extension.function).cloned();
            self.uses(&extension.member, used.unwrap_or_default());
        }
    }

    /// What the lazy code among `all` reads that may change.
    fn read_with(&self, mut all: Spelled, lend: &[Lends]) -> Names {
        all.lazy.extend(lent(lend, &all.given));
        let mut code = self.code.clone();
        for (name, used) in all.local {
            code.entry(name).or_default().extend(used);
        }
        let mut read = reached(&code, all.lazy);
        if !read.is_disjoint(&self.functions) {
            let given = all.given.into_iter().flat_map(|(_, used)| used);
            read = reached(&code, given.chain(read).collect());
        }
        read.retain(|name| self.changing.contains(name));
        read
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
            let spelled = Spelled::in_code(&[], &[], &init);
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

/// A function whose parameters may reach lazy code.
struct Lends {
    name: String,
    params: Names,
    /// What its own lazy code uses.
    lazy: Names,
    given: Vec<(String, Names)>,
}

impl Lends {
    fn of(function: &Function<'_>, spelled: &Spelled) -> Self {
        let params = match &function.code {
            Code::Function(own) => own.params.as_slice(),
            Code::Constructor(_, ctor) => ctor.params.as_slice(),
            _ => &[],
        };
        Self {
            name: function.name.clone(),
            params: params.iter().map(|param| param.name.clone()).collect(),
            lazy: spelled.lazy.clone(),
            given: spelled.given.clone(),
        }
    }

    /// Whether lazy code may call a parameter, its own or that of one of `others`.
    fn is_lent(&self, others: &Names) -> bool {
        let given = self.given.iter().filter(|(to, _)| others.contains(to));
        let mut used = given.map(|(_, used)| used).chain([&self.lazy]);
        used.any(|used| !used.is_disjoint(&self.params))
    }
}

/// What the arguments among `given` use that a function of `all` hands to lazy code.
fn lent(all: &[Lends], given: &[(String, Names)]) -> Names {
    let mut found = Names::new();
    loop {
        let lent = all.iter().filter(|own| own.is_lent(&found));
        let next: Names = lent.map(|own| own.name.clone()).collect();
        if next.len() == found.len() {
            break;
        }
        found = next;
    }
    let given = given.iter().filter(|(to, _)| found.contains(to));
    given.flat_map(|(_, used)| used.iter().cloned()).collect()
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
