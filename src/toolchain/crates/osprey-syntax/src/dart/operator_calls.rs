//! Which operators and texts of a Dart project run its own code
//! ([FLAVOR-DART-OPERATOR-CALLS]), by what the types say: `a + b` calls nothing
//! for two numbers, and may call any `operator +` when what `a` is can't be told.
use super::alias_frames::Frame;
use super::alias_project::{top_level_variables, Code, Function, Project};
use super::alias_scan::Scan;
use super::alias_things::Objs;
use super::alias_told::Stands;
use super::alias_types::{item_type, STEPS};
use super::alias_values::nowhere;
use super::ast::{
    DartArg, DartClass, DartCtor, DartDecl, DartExpr, DartFile, DartFnBody, DartForParts, DartLoop,
    DartParam, DartPattern, DartStmt, DartSwitchArm, DartTry, DartType,
};
use super::branch_effects::own_values;
use super::hierarchy::ProjectIndex;
use super::implied_calls::{implied, implied_by, is_written_out, Implied};
use super::local_slots::direct_children;
use super::lower_forms::cascade_steps;
use super::static_cells::collect_pattern_names;
use osprey_ast::{fast_hash::FastMap, Position};
use std::collections::BTreeSet;

/// The methods that each expression and statement of a project calls without
/// saying so, by where it stands in memory. The index that holds this is built
/// anew when a file changes.
#[derive(Debug, Default)]
pub(super) struct OperatorCalls {
    exprs: FastMap<usize, Vec<String>>,
    stmts: FastMap<usize, Vec<String>>,
    /// Whether some `toString` of the project may write, print or throw, itself or
    /// by a function that a field holds.
    pub(super) texts_act: bool,
}

fn place_of<T>(node: &T) -> usize {
    std::ptr::from_ref(node).addr()
}

/// What `calls` may run when nothing is known of the types.
fn by_name(calls: Vec<Implied<'_>>) -> Vec<String> {
    let calls = calls.into_iter();
    let calls = calls.filter(|call| !call.on.is_some_and(is_written_out));
    calls.map(|call| call.method).collect()
}

impl OperatorCalls {
    pub(super) fn of(files: &[&DartFile], index: &ProjectIndex) -> Self {
        let project = Project::without_lazy(files, index);
        let mut walk = Walk {
            scan: Scan::new(&project),
            found: Self::default(),
        };
        for function in &project.functions {
            walk.function(function);
        }
        walk.found
    }

    /// The methods that `expr` calls itself, without what is in it.
    pub(super) fn in_expr(&self, expr: &DartExpr) -> Vec<String> {
        let known = self.exprs.get(&place_of(expr)).cloned();
        known.unwrap_or_else(|| by_name(implied(expr)))
    }

    /// The same for a statement, without its expressions.
    pub(super) fn in_stmt(&self, stmt: &DartStmt) -> Vec<String> {
        let known = self.stmts.get(&place_of(stmt)).cloned();
        known.unwrap_or_else(|| by_name(implied_by(stmt)))
    }
}

/// Goes over the code of a project with what is declared around each place.
struct Walk<'p> {
    scan: Scan<'p>,
    found: OperatorCalls,
}

impl<'p> Walk<'p> {
    fn function(&mut self, function: &Function<'p>) {
        self.scan.class = function.class;
        match &function.code {
            Code::Function(own) => {
                if let Some(body) = &own.body {
                    self.body(&own.params, body);
                }
            }
            Code::Constructor(_, ctor) => self.constructor(ctor),
            Code::Implicit(_) => {}
            Code::TopLevel(file) => self.starts(file),
        }
    }

    fn constructor(&mut self, ctor: &'p DartCtor) {
        self.within(Frame::Function(&ctor.params), |this| {
            ctor.initializers.iter().for_each(|init| this.expr(init));
        });
        if let Some(body) = &ctor.body {
            self.body(&ctor.params, body);
        }
    }

    /// What the variables and fields of `file` start as.
    fn starts(&mut self, file: &'p DartFile) {
        for init in top_level_variables(file).filter_map(|var| var.init.as_ref()) {
            self.expr(init);
        }
        for decl in &file.decls {
            if let DartDecl::Class(class) = decl {
                self.fields(class);
            }
        }
        self.scan.class = None;
    }

    fn fields(&mut self, class: &'p DartClass) {
        self.scan.class = Some(class);
        let fields = class.fields.iter();
        for init in fields.filter_map(|field| field.init.as_ref()) {
            self.expr(init);
        }
    }

    fn within(&mut self, frame: Frame<'p>, run: impl FnOnce(&mut Self)) {
        self.scan.frames.push(frame);
        run(self);
        let _done = self.scan.frames.pop();
    }

    fn body(&mut self, params: &'p [DartParam], body: &'p DartFnBody) {
        self.within(Frame::Function(params), |this| match body {
            DartFnBody::Expr(value) => this.expr(value),
            DartFnBody::Block(stmts, _) => this.block(stmts),
        });
    }

    fn block(&mut self, stmts: &'p [DartStmt]) {
        for (started, stmt) in (1..).zip(stmts) {
            self.within(Frame::Block(stmts, started), |this| this.stmt(stmt));
        }
    }

    fn stmt(&mut self, stmt: &'p DartStmt) {
        if let DartStmt::MemberAssign { target, .. } = stmt {
            self.written(target);
        }
        for value in own_values(stmt) {
            self.expr(value);
        }
        let calls = match stmt {
            DartStmt::Assign { name, .. } => {
                let ty = self.scan.name_type(name, STEPS);
                self.scan.own_among(implied_by(stmt), ty.as_ref())
            }
            _ => self.scan.own_among(implied_by(stmt), None),
        };
        let _before = self.found.stmts.insert(place_of(stmt), calls);
        self.nested(stmt);
    }

    /// The statements in `stmt`, each with the names it has around it.
    fn nested(&mut self, stmt: &'p DartStmt) {
        match stmt {
            DartStmt::Block(inner, _) => self.block(inner),
            DartStmt::ForIn(each) => {
                self.within(Frame::Each(each), |this| this.block(&each.body));
            }
            DartStmt::Loop(lp) => self.looped(lp),
            DartStmt::Switch { cases, .. } => {
                for case in cases {
                    self.bound(&case.pattern, |this| this.block(&case.body));
                }
            }
            DartStmt::Try(t) => self.tried(t),
            _ => self.branches(stmt),
        }
    }

    fn branches(&mut self, stmt: &'p DartStmt) {
        if let DartStmt::If {
            then_branch,
            else_branch,
            ..
        } = stmt
        {
            self.block(then_branch);
            self.block(else_branch.as_deref().unwrap_or(&[]));
        }
    }

    fn looped(&mut self, lp: &'p DartLoop) {
        self.block(&lp.init);
        self.within(Frame::Loop(lp), |this| {
            let run = lp.condition.iter().chain(&lp.updates);
            run.for_each(|value| this.expr(value));
            this.block(&lp.body);
        });
    }

    fn tried(&mut self, t: &'p DartTry) {
        self.block(&t.body);
        for clause in &t.catches {
            let names = clause.exception.iter().chain(&clause.stack).cloned();
            self.untyped(names.collect(), |this| this.block(&clause.body));
        }
        self.block(t.finally.as_deref().unwrap_or(&[]));
    }

    /// `run`, where `pattern` binds names of types that are not known.
    fn bound(&mut self, pattern: &DartPattern, run: impl FnOnce(&mut Self)) {
        let mut names = BTreeSet::new();
        collect_pattern_names(pattern, &mut names);
        self.untyped(names, run);
    }

    fn untyped(&mut self, names: BTreeSet<String>, run: impl FnOnce(&mut Self)) {
        let names = names.into_iter().map(|name| (name, None));
        self.typed(names.collect(), run);
    }

    /// `run`, where each of `names` has the type beside it.
    fn typed(&mut self, names: Vec<(String, Option<DartType>)>, run: impl FnOnce(&mut Self)) {
        let before = self.scan.stands_for.clone();
        for (name, ty) in names {
            let stands = Stands {
                place: nowhere(Objs::new()),
                spelled: name.clone(),
                ty,
            };
            let _before = self.scan.stands_for.insert(name, stands);
        }
        run(self);
        self.scan.stands_for = before;
    }

    /// The parts of the place `target` that an assignment is to, which is not read.
    fn written(&mut self, target: &'p DartExpr) {
        let _before = self.found.exprs.insert(place_of(target), Vec::new());
        self.children(target);
    }

    fn children(&mut self, expr: &'p DartExpr) {
        for child in direct_children(expr) {
            self.expr(child);
        }
    }

    fn expr(&mut self, expr: &'p DartExpr) {
        // The place that a statement assigns to is there already.
        if self.found.exprs.contains_key(&place_of(expr)) {
            return;
        }
        let calls = self.scan.own_calls(expr);
        let _before = self.found.exprs.insert(place_of(expr), calls);
        match expr {
            DartExpr::Lambda { params, body, .. } => self.body(params, body),
            DartExpr::Assign { target, value, .. } => {
                self.written(target);
                self.expr(value);
            }
            DartExpr::Call { callee, args, .. } => self.call(expr, callee, args),
            _ => self.with_names(expr),
        }
    }

    fn call(&mut self, expr: &'p DartExpr, callee: &'p DartExpr, args: &'p [DartArg]) {
        if let DartExpr::Field { target, field } = callee {
            self.scan.type_callbacks(target, field, args);
        }
        self.children(expr);
    }

    /// The parts of an expression that names something for the rest of it.
    fn with_names(&mut self, expr: &'p DartExpr) {
        match expr {
            DartExpr::Cascade { pos, .. } => self.cascaded(expr, *pos),
            DartExpr::NullAware { .. } => self.null_aware(expr),
            DartExpr::SwitchExpr {
                scrutinee, arms, ..
            } => {
                self.expr(scrutinee);
                for arm in arms {
                    self.arm(arm);
                }
            }
            DartExpr::CollectionFor { .. } => self.collected_each(expr),
            DartExpr::CollectionForLoop { parts, item, .. } => self.collected_loop(parts, item),
            _ => self.children(expr),
        }
    }

    fn cascaded(&mut self, expr: &'p DartExpr, pos: Position) {
        let (receiver, sections) = cascade_steps(expr);
        self.expr(receiver);
        let place = nowhere(Objs::new());
        self.scan.receivers.push((place, pos, receiver));
        for (section, _) in &sections {
            self.expr(section);
        }
        let _done = self.scan.receivers.pop();
    }

    fn null_aware(&mut self, expr: &'p DartExpr) {
        if let DartExpr::NullAware {
            target,
            binder,
            rest,
        } = expr
        {
            self.expr(target);
            let ty = self.scan.type_of(target, STEPS);
            self.typed(vec![(binder.clone(), ty)], |this| this.expr(rest));
        }
    }

    fn arm(&mut self, arm: &'p DartSwitchArm) {
        self.bound(&arm.pattern, |this| {
            arm.guard.iter().for_each(|guard| this.expr(guard));
            this.expr(&arm.body);
        });
    }

    fn collected_each(&mut self, expr: &'p DartExpr) {
        let DartExpr::CollectionFor {
            variable,
            iterable,
            item,
            ..
        } = expr
        else {
            return;
        };
        self.expr(iterable);
        let items = || item_type(&self.scan.type_of(iterable, STEPS)?);
        let ty = variable.ty.clone().or_else(items);
        self.typed(vec![(variable.name.clone(), ty)], |this| this.expr(item));
    }

    fn collected_loop(&mut self, parts: &'p DartForParts, item: &'p DartExpr) {
        let init = parts.init.as_deref().map_or(&[][..], std::slice::from_ref);
        self.block(init);
        self.within(Frame::Block(init, init.len()), |this| {
            let run = parts.condition.as_deref().into_iter().chain(&parts.updates);
            run.chain([item]).for_each(|value| this.expr(value));
        });
    }
}
