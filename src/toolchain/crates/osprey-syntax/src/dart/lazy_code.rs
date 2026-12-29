//! [FLAVOR-DART-LAZY-CODE] Where running a lazy iterable at once would show
//! (#963). Dart runs the function of a `map` or `where`, and the body of a
//! `sync*`, item by item as something asks for one. Osprey builds a list where
//! the call stands. Both give the same when the function only computes and what
//! it reads stays the same ([FLAVOR-DART-LAZY-READS], in `alias_lazy_reads.rs`),
//! or when the call that asks for every item follows at once, as in
//! `xs.map(f).toList()`. Any other call is refused by name.
mod drained;

use super::alias_fields::functions_kept;
use super::ast::{
    DartArg, DartClass, DartDecl, DartExpr, DartFile, DartFn, DartFnBody, DartStmt, DartType,
};
use super::branch_effects::{own_values, Effects};
use super::hierarchy::ProjectIndex;
use super::implied_calls::{dart_name, TEXT};
use super::local_slots::direct_children;
use super::lower::Lowerer;
use super::operator_calls::OperatorCalls;
use super::parser::YIELD_ACC;
use super::stdlib_methods::list_element_of;
use osprey_ast::{Expr, Position};
use std::collections::BTreeSet;

/// The members that hand each item to a function when one asks for it.
pub(super) const LAZY: [&str; 5] = ["map", "where", "expand", "takeWhile", "skipWhile"];
/// The members that change a collection in place, or write a text out.
const WRITES: [&str; 20] = [
    "add",
    "addAll",
    "addEntries",
    "clear",
    "fillRange",
    "insert",
    "insertAll",
    "putIfAbsent",
    "remove",
    "removeAll",
    "removeAt",
    "removeLast",
    "removeWhere",
    "retainWhere",
    "shuffle",
    "sort",
    "update",
    "updateAll",
    "write",
    "writeln",
];

/// Where a call stands: the start of its text, and how many calls and members
/// it is made of, as `xs.map(f)` and `xs.map(f).toList()` start together.
pub(super) type Site = (u32, u32, usize);

/// What the names of the project stand for, as far as this file cares.
#[derive(Debug, Default)]
pub(super) struct Shows {
    /// Functions, methods and classes whose call shows.
    calls: BTreeSet<String>,
    /// Getters whose read does.
    reads: BTreeSet<String>,
    /// `sync*` functions whose body shows, or never ends.
    generators: BTreeSet<String>,
    classes: BTreeSet<String>,
    /// The operators and texts that run code of the project.
    pub(super) operators: OperatorCalls,
}

impl Shows {
    /// Goes over `files` until a round adds no name.
    pub(super) fn of(files: &[&DartFile], index: &ProjectIndex) -> Shows {
        let decls: Vec<&DartDecl> = files.iter().flat_map(|file| &file.decls).collect();
        let classes = decls.iter().filter_map(|decl| match decl {
            DartDecl::Class(class) => Some(class.name.clone()),
            _ => None,
        });
        let mut shows = Shows {
            classes: classes.collect(),
            operators: OperatorCalls::of(files, index),
            ..Shows::default()
        };
        shows.settle(&decls);
        shows.operators.texts_act = shows.answers(TEXT) || !functions_kept(files, index).is_empty();
        shows
    }

    fn settle(&mut self, decls: &[&DartDecl]) {
        let mut before = None;
        while before != Some(self.size()) {
            before = Some(self.size());
            for decl in decls {
                self.add(decl);
            }
        }
    }

    fn size(&self) -> usize {
        [&self.calls, &self.reads, &self.generators]
            .iter()
            .map(|names| names.len())
            .sum()
    }

    fn add(&mut self, decl: &DartDecl) {
        let functions: &[DartFn] = match decl {
            DartDecl::Class(class) => {
                if self.making(class) {
                    let _new = self.calls.insert(class.name.clone());
                }
                &class.methods
            }
            DartDecl::Enum { methods, .. } => methods,
            DartDecl::Function(function) => std::slice::from_ref(function),
            _ => &[],
        };
        for function in functions {
            self.add_function(function);
        }
    }

    fn add_function(&mut self, function: &DartFn) {
        let Some(body) = &function.body else {
            return;
        };
        let params = function.params.iter().map(|param| param.name.clone());
        let shows = self.body(body, params.collect());
        let names = match (generates(function, body), function.is_getter) {
            (true, _) => &mut self.generators,
            (false, true) => &mut self.reads,
            (false, false) => &mut self.calls,
        };
        if shows || (generates(function, body) && never_ends(body)) {
            let _new = names.insert(dart_name(&function.name).to_owned());
        }
    }

    /// Whether making a `class` does.
    fn making(&self, class: &DartClass) -> bool {
        let above = matches!(&class.superclass, Some(DartType::Named { name, .. }) if self.calls.contains(name));
        let fields = class.fields.iter().filter(|field| !field.is_static);
        let mut set = fields.filter_map(|field| field.init.as_ref());
        above
            || set.any(|init| self.expr(init, &BTreeSet::new()))
            || class.constructors.iter().any(|ctor| {
                let params = ctor.params.iter().map(|param| param.name.clone());
                let own: BTreeSet<_> = params.collect();
                let body = ctor.body.as_ref();
                // A field a constructor sets is the new object's own.
                let fields = class.fields.iter().map(|field| field.name.clone());
                let inside = own.iter().cloned().chain(fields).collect();
                body.is_some_and(|body| self.body(body, inside))
                    || ctor
                        .initializers
                        .iter()
                        .any(|init| self.initializer(init, &own))
            })
    }

    /// `field = value` in an initializer list, or a call of `super`.
    fn initializer(&self, init: &DartExpr, own: &BTreeSet<String>) -> bool {
        match super::lower_init::field_initializer(init) {
            Some((_, value)) => self.expr(value, own),
            None => direct_children(init)
                .into_iter()
                .any(|child| self.expr(child, own)),
        }
    }

    /// Whether running `body`, whose own names are `own`, does.
    fn body(&self, body: &DartFnBody, mut own: BTreeSet<String>) -> bool {
        match body {
            DartFnBody::Expr(value) => self.expr(value, &own),
            DartFnBody::Block(stmts, _) => {
                declared(stmts.iter(), &mut own);
                stmts.iter().any(|stmt| self.stmt(stmt, &own))
            }
        }
    }

    fn stmt(&self, stmt: &DartStmt, own: &BTreeSet<String>) -> bool {
        let itself = match stmt {
            DartStmt::Rethrow(_) => true,
            DartStmt::Assign { name, .. } => !own.contains(name),
            DartStmt::MemberAssign { target, .. } => !is_own(target, own),
            DartStmt::Loop(lp) => {
                let run = lp.condition.iter().chain(&lp.updates);
                run.into_iter().any(|value| self.expr(value, own))
            }
            _ => false,
        };
        let (values, inner) = (own_values(stmt), stmt.nested_statements());
        itself
            || self.implies(&self.operators.in_stmt(stmt))
            || values.into_iter().any(|value| self.expr(value, own))
            || inner.into_iter().any(|inner| self.stmt(inner, own))
    }

    fn expr(&self, expr: &DartExpr, own: &BTreeSet<String>) -> bool {
        let itself = match expr {
            DartExpr::Throw(_) => true,
            DartExpr::Assign { target, .. } => !is_own(target, own),
            DartExpr::Field { field, .. } => self.reads.contains(field),
            DartExpr::Ident(name) => self.reads.contains(name) && !own.contains(name),
            DartExpr::Call { callee, args, .. } => self.call(callee, args, own),
            _ => false,
        };
        itself
            || self.implies(&self.operators.in_expr(expr))
            || direct_children(expr)
                .into_iter()
                .any(|child| self.expr(child, own))
    }

    /// Whether one of the `methods` that operators and texts call does.
    pub(super) fn implies(&self, methods: &[String]) -> bool {
        let mut methods = methods.iter();
        methods.any(|method| self.answers(method) || self.reads.contains(method))
    }

    fn call(&self, callee: &DartExpr, args: &[DartArg], own: &BTreeSet<String>) -> bool {
        let (itself, makes) = match callee {
            DartExpr::Ident(name) => (
                !own.contains(name) && (name == "print" || self.answers(name)),
                self.classes.contains(name),
            ),
            DartExpr::Field { target, field } => {
                let class = |target: &DartExpr| matches!(target, DartExpr::Ident(name) if self.classes.contains(name));
                let writes = WRITES.contains(&field.as_str()) && !is_own(target, own);
                (writes || self.answers(field), class(target))
            }
            _ => (false, false),
        };
        // A function handed to another may run there; an object only keeps it.
        itself || (!makes && args.iter().any(|arg| self.function(&arg.value, own)))
    }

    fn answers(&self, name: &str) -> bool {
        self.calls.contains(name) || self.generators.contains(name)
    }

    /// Whether calling the function `value` does.
    fn function(&self, value: &DartExpr, own: &BTreeSet<String>) -> bool {
        match value {
            DartExpr::Lambda { params, body, .. } => {
                let params = params.iter().map(|param| param.name.clone());
                self.body(body, own.iter().cloned().chain(params).collect())
            }
            DartExpr::Ident(name) => !own.contains(name) && (name == "print" || self.answers(name)),
            DartExpr::Field { field, .. } => self.answers(field),
            _ => false,
        }
    }

    /// Whether a function `value` that starts where nothing is its own does.
    fn runs(&self, value: &DartExpr) -> bool {
        self.function(value, &BTreeSet::new())
    }
}

/// Whether what `target` is a part of belongs to the names in `own`: writing
/// into a list a function made for itself shows nowhere else.
fn is_own(target: &DartExpr, own: &BTreeSet<String>) -> bool {
    match target {
        DartExpr::Ident(name) => own.contains(name),
        DartExpr::Index { target, .. } => is_own(target, own),
        _ => false,
    }
}

/// Every name `stmts` declare, nested ones included.
pub(super) fn declared<'s>(stmts: impl Iterator<Item = &'s DartStmt>, own: &mut BTreeSet<String>) {
    for stmt in stmts {
        match stmt {
            DartStmt::Vars(vars) => own.extend(vars.iter().map(|var| var.name.clone())),
            DartStmt::ForIn(each) => {
                let bound = std::iter::once(&each.variable).chain(each.index.as_deref());
                own.extend(bound.map(|param| param.name.clone()));
            }
            _ => {}
        }
        declared(stmt.nested_statements().into_iter(), own);
    }
}

/// Whether `function` is a `sync*`: its body collects what it yields, and it
/// answers an `Iterable` and no `Stream`.
fn generates(function: &DartFn, body: &DartFnBody) -> bool {
    let answers = |name: &str| name == "Iterable" || name == "Iterator";
    let lazy = match &function.return_type {
        Some(DartType::Named { name, .. }) => answers(name),
        ty => ty.is_none(),
    };
    lazy && matches!(body, DartFnBody::Block(stmts, _) if is_generator(stmts))
}

/// Whether `stmts` are the body of a `sync*` or an `async*`, which starts with
/// the list of what it yields.
pub(super) fn is_generator(stmts: &[DartStmt]) -> bool {
    matches!(stmts.first(), Some(DartStmt::Vars(vars)) if vars.iter().any(|var| var.name == YIELD_ACC))
}

/// Whether `body` holds a loop with no end of its own.
fn never_ends(body: &DartFnBody) -> bool {
    fn endless(stmt: &DartStmt) -> bool {
        let itself = matches!(stmt, DartStmt::Loop(lp)
            if matches!(lp.condition, None | Some(DartExpr::Bool(true))) && !leaves(&lp.body));
        itself || stmt.nested_statements().into_iter().any(endless)
    }
    matches!(body, DartFnBody::Block(stmts, _) if stmts.iter().any(endless))
}

fn leaves(body: &[DartStmt]) -> bool {
    let effects = Effects::of(&[body]);
    effects.ret || effects.jump
}

fn site(call: &DartExpr) -> Option<Site> {
    let DartExpr::Call { pos, .. } = call else {
        return None;
    };
    Some((pos.line, pos.column, depth(call)))
}

fn depth(expr: &DartExpr) -> usize {
    match expr {
        DartExpr::Call { callee: inner, .. } | DartExpr::Field { target: inner, .. } => {
            depth(inner).saturating_add(1)
        }
        _ => 0,
    }
}

impl Shows {
    /// What a call of `callee` runs late in Dart, when running it shows: the
    /// function given to a lazy member, or the body of a `sync*`.
    fn lazy_function(&self, callee: &DartExpr, args: &[DartArg]) -> Option<String> {
        let name = match callee {
            DartExpr::Ident(own) => own,
            DartExpr::Field { target, field } => {
                let makes = field == "generate"
                    && matches!(target.as_ref(), DartExpr::Ident(name) if name == "Iterable");
                if makes || LAZY.contains(&field.as_str()) {
                    let given = &args.last()?.value;
                    return self.runs(given).then(|| given_name(given, field));
                }
                field
            }
            _ => return None,
        };
        let shows = self.generators.contains(name);
        shows.then(|| format!("the body of `{name}`"))
    }
}

/// What a message calls the function `given` to the member `lazy`.
fn given_name(given: &DartExpr, lazy: &str) -> String {
    match given {
        DartExpr::Ident(name) | DartExpr::Field { field: name, .. } => format!("`{name}`"),
        _ => format!("the function given to `{lazy}`"),
    }
}

impl Lowerer<'_> {
    /// Refuses a call that runs code early in a way that shows.
    pub(super) fn refuse_early_code(
        &mut self,
        callee: &DartExpr,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let late = self.project?.shows.lazy_function(callee, args)?;
        let calls = depth(callee).saturating_add(1);
        // What the lowering writes itself stands nowhere in the file.
        if pos.line == 0 {
            return None;
        }
        if self.drained.contains(&(pos.line, pos.column, calls)) || !self.is_lazy_call(callee) {
            return None;
        }
        let problem = format!(
            "{late} would run for every item at once. Dart runs it when an item is asked for, and it prints, changes something, throws or never ends, so that shows. Put `.toList()` right behind the call to run it for every item, or write a loop"
        );
        Some(self.refuse(&problem, pos))
    }

    /// Whether `callee` is what its name says: a member of a collection and not
    /// one of a map or a class of the project, or a function no local hides.
    fn is_lazy_call(&self, callee: &DartExpr) -> bool {
        match callee {
            DartExpr::Ident(name) => !self.is_local(name),
            DartExpr::Field { target, field } if LAZY.contains(&field.as_str()) => self
                .expression_type_hint(target)
                .is_none_or(|ty| list_element_of(ty.non_nullable()).is_some()),
            _ => true,
        }
    }
}
