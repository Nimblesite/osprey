//! [FLAVOR-DART-LAZY-CODE] The lazy calls that something asks for every item
//! of at once, as `toList` does right behind a `map`.
use super::super::ast::{DartDecl, DartExpr, DartFile, DartFn, DartFnBody, DartStmt};
use super::super::branch_effects::own_values;
use super::super::local_slots::direct_children;
use super::{leaves, site, Shows, Site, LAZY};
use std::collections::BTreeSet;

/// The members that pass items on, or only some of them.
const PASSES: [&str; 3] = ["whereType", "followedBy", "cast"];
const PARTLY: [&str; 3] = ["take", "takeWhile", "skip"];
/// The members that ask for every item, in order and once.
const ASKS_ALL: [&str; 6] = ["toList", "toSet", "join", "forEach", "fold", "reduce"];
/// The functions that do so with their argument.
const COPIES: [&str; 7] = [
    "of",
    "from",
    "unmodifiable",
    "fromEntries",
    "fromIterable",
    "addAll",
    "insertAll",
];
/// Finds the lazy calls that something asks for every item of at once.
struct Drained<'s> {
    shows: &'s Shows,
    sites: BTreeSet<Site>,
}

impl Drained<'_> {
    fn decl(&mut self, decl: &DartDecl) {
        match decl {
            DartDecl::Function(function) => self.function(function),
            DartDecl::Enum { methods, .. } => methods.iter().for_each(|one| self.function(one)),
            DartDecl::Var(var) => var.init.iter().for_each(|init| self.expr(init)),
            DartDecl::Class(class) => {
                class.methods.iter().for_each(|one| self.function(one));
                let fields = class.fields.iter().filter_map(|field| field.init.as_ref());
                let ctors = class.constructors.iter();
                let set = ctors.clone().flat_map(|ctor| &ctor.initializers);
                fields.chain(set).for_each(|value| self.expr(value));
                ctors
                    .filter_map(|ctor| ctor.body.as_ref())
                    .for_each(|body| self.body(body));
            }
            _ => {}
        }
    }

    fn function(&mut self, function: &DartFn) {
        if let Some(body) = &function.body {
            self.body(body);
        }
    }

    fn body(&mut self, body: &DartFnBody) {
        match body {
            DartFnBody::Expr(value) => self.expr(value),
            DartFnBody::Block(stmts, _) => stmts.iter().for_each(|stmt| self.stmt(stmt)),
        }
    }

    fn stmt(&mut self, stmt: &DartStmt) {
        if let DartStmt::ForIn(each) = stmt {
            let own = BTreeSet::new();
            let shows = each.body.iter().any(|stmt| self.shows.stmt(stmt, &own));
            self.drain(&each.iterable, usize::from(shows || leaves(&each.body)));
        }
        if let DartStmt::Loop(lp) = stmt {
            lp.condition
                .iter()
                .chain(&lp.updates)
                .for_each(|value| self.expr(value));
        }
        for value in own_values(stmt) {
            self.expr(value);
        }
        for inner in stmt.nested_statements() {
            self.stmt(inner);
        }
    }

    fn expr(&mut self, expr: &DartExpr) {
        match expr {
            DartExpr::Spread { value, .. } => self.drain(value, 0),
            DartExpr::Lambda { body, .. } => self.body(body),
            DartExpr::Call { callee, args, .. } => {
                if let DartExpr::Field { target, field } = callee.as_ref() {
                    let given = args.iter().filter(|arg| self.shows.runs(&arg.value));
                    if ASKS_ALL.contains(&field.as_str()) {
                        self.drain(target, given.count());
                    } else if COPIES.contains(&field.as_str()) {
                        for arg in args {
                            self.drain(&arg.value, 0);
                        }
                    }
                }
            }
            _ => {}
        }
        for child in direct_children(expr) {
            self.expr(child);
        }
    }

    /// Something asks for every item of `chain` in turn, and `beside` functions
    /// that show run between two items. More than one of those would take turns
    /// in Dart, and one behind which items are left out would run less often.
    fn drain(&mut self, chain: &DartExpr, beside: usize) {
        let links: Vec<&DartExpr> =
            std::iter::successors(Some(chain), |at| passed_on(at)).collect();
        let late = |at: &&&DartExpr| {
            matches!(at, DartExpr::Call { callee, args, .. }
                if self.shows.lazy_function(callee, args).is_some())
        };
        let mut behind = links.iter().skip_while(|at| !leaves_out(at)).skip(1);
        let shown = links.iter().filter(late).count().saturating_add(beside);
        if shown <= 1 && !behind.any(|at| late(&at)) {
            self.sites.extend(links.into_iter().filter_map(site));
        }
    }
}

/// The target and the name of the member that `at` calls.
fn member_called(at: &DartExpr) -> Option<(&DartExpr, &str)> {
    match at {
        DartExpr::Call { callee, .. } => match callee.as_ref() {
            DartExpr::Field { target, field } => Some((target, field)),
            _ => None,
        },
        _ => None,
    }
}

/// What the call `at` passes the items of on, one at a time.
fn passed_on(at: &DartExpr) -> Option<&DartExpr> {
    let (target, field) = member_called(at)?;
    let passes = [&LAZY[..], &PASSES, &PARTLY];
    let on = passes.iter().any(|names| names.contains(&field));
    on.then_some(target)
}

/// Whether the call `at` may leave items out.
fn leaves_out(at: &DartExpr) -> bool {
    member_called(at).is_some_and(|(_, field)| PARTLY.contains(&field))
}

impl Shows {
    /// The calls of `file` that something asks for every item of at once.
    pub(in super::super) fn drained(&self, file: &DartFile) -> BTreeSet<Site> {
        let mut found = Drained {
            shows: self,
            sites: BTreeSet::new(),
        };
        for decl in &file.decls {
            found.decl(decl);
        }
        found.sites
    }
}
