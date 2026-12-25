//! What a Dart expression may answer, and what evaluating it changes
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_flow::{restore, ways_of};
use super::alias_frames::Frame;
use super::alias_members::spelled;
use super::alias_scan::{Point, Scan};
use super::alias_things::{Made, Obj, Objs, Part, Thing};
use super::alias_told::{Cell, Place, Stands};
use super::alias_types::{Value, STEPS};
use super::ast::{DartExpr, DartSwitchArm};
use super::collection_writes::named;
use super::local_slots::direct_children;
use super::lower_forms::cascade_steps;

impl<'p> Scan<'p> {
    pub(super) fn items(&mut self, of: &Objs, at: &Point) -> Objs {
        at.heap.read(&mut self.things, of, &Part::Item)
    }

    /// What the node `site` makes: the `nth` new thing, `open` when it may hold
    /// things the scan does not see it given.
    pub(super) fn make(&mut self, site: usize, nth: usize, open: bool) -> Obj {
        self.things.id(Thing::Made(Made {
            site,
            nth,
            older: false,
            open,
            function: false,
        }))
    }

    /// The site of `node`, which is about to run once more.
    pub(super) fn runs(&mut self, node: &DartExpr, at: &mut Point) -> usize {
        let site = self.things.site(node);
        if !self.ran.insert(site) {
            at.heap.age(&mut self.things, site);
        }
        site
    }

    /// The same, for a call that tells what it makes from what it made before
    /// by itself.
    pub(super) fn ran_at(&mut self, node: &DartExpr) -> usize {
        let site = self.things.site(node);
        let _new = self.ran.insert(site);
        site
    }

    /// `run`, before the expressions `rest` are evaluated.
    pub(super) fn before<T>(
        &mut self,
        rest: Vec<&'p DartExpr>,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.frames.push(Frame::Rest(rest));
        let answer = run(self);
        let _done = self.frames.pop();
        answer
    }

    /// What `expr` may answer. A number or a text holds nothing.
    pub(super) fn value(&mut self, expr: &'p DartExpr, at: &mut Point) -> Objs {
        let objs = self.answer(expr, at);
        if objs.is_empty() || self.value_of(expr) != Value::Plain {
            objs
        } else {
            Objs::new()
        }
    }

    fn answer(&mut self, expr: &'p DartExpr, at: &mut Point) -> Objs {
        match expr {
            DartExpr::Ident(_)
            | DartExpr::Field { .. }
            | DartExpr::Index { .. }
            | DartExpr::CascadeReceiver(_) => self.place(expr, at).objs,
            DartExpr::NullCheck(inner, _)
            | DartExpr::Cast { expr: inner, .. }
            | DartExpr::Unary { operand: inner, .. } => self.value(inner, at),
            DartExpr::Lambda { .. } => self.literal(expr, None, false, at),
            DartExpr::List(..)
            | DartExpr::Map(..)
            | DartExpr::MapElements(..)
            | DartExpr::Record(_)
            | DartExpr::NamedRecord(_) => self.collected(expr, at),
            DartExpr::Ternary {
                cond,
                then_expr,
                else_expr,
            } => {
                let _test = self.before(vec![then_expr, else_expr], |this| this.value(cond, at));
                let mut otherwise = at.clone();
                let mut objs = self.value(then_expr, at);
                objs.extend(self.value(else_expr, &mut otherwise));
                self.join(at, otherwise);
                objs
            }
            DartExpr::Binary {
                op, left, right, ..
            } => self.binary(expr, op, (left, right), at),
            DartExpr::SwitchExpr {
                scrutinee, arms, ..
            } => self.switched(scrutinee, arms, at),
            DartExpr::Assign {
                target,
                op,
                value,
                pos,
                ..
            } => match named(target) {
                Some(name) => self.assigned(name, op.as_deref(), value, at),
                None => self.member_given(target, op.as_deref(), value, *pos, at),
            },
            DartExpr::Cascade { pos, .. } => {
                let (receiver, sections) = cascade_steps(expr);
                let rest: Vec<_> = sections.iter().map(|(section, _)| *section).collect();
                let place = self.before(rest.clone(), |this| this.place(receiver, at));
                self.receivers.push((place.clone(), *pos, receiver));
                for index in 0..rest.len() {
                    let later = rest.get(index.saturating_add(1)..).unwrap_or(&[]);
                    if let Some(section) = rest.get(index) {
                        let _unused = self.before(later.to_vec(), |this| this.value(section, at));
                    }
                }
                let _done = self.receivers.pop();
                place.objs
            }
            DartExpr::NullAware {
                target,
                binder,
                rest,
            } => {
                let place = self.before(vec![rest], |this| this.place(target, at));
                let otherwise = at.clone();
                let bound = [(binder.clone(), place.objs.clone())];
                let stands = Stands {
                    place,
                    spelled: spelled(target),
                    ty: self.type_of(target, STEPS),
                };
                let _known = self.stands_for.insert(binder.clone(), stands);
                let objs = self.scoped(&bound, at, |this, at| this.value(rest, at));
                self.join(at, otherwise);
                objs
            }
            DartExpr::Call {
                callee, args, pos, ..
            } => self.call(expr, callee, args, *pos, at),
            _ => {
                for child in direct_children(expr) {
                    let _unused = self.value(child, at);
                }
                Objs::new()
            }
        }
    }

    /// The value of a `switch` over `scrutinee`: that of any of its `arms`.
    fn switched(
        &mut self,
        scrutinee: &'p DartExpr,
        arms: &'p [DartSwitchArm],
        at: &mut Point,
    ) -> Objs {
        let held = self.value(scrutinee, at);
        let before = at.clone();
        let mut objs = Objs::new();
        let mut ways = vec![before.clone()];
        for arm in arms {
            let mut inside = before.clone();
            let bound = self.bound_by(&arm.pattern, &held, scrutinee, &mut inside);
            objs.extend(self.scoped(&bound, &mut inside, |this, at| {
                if let Some(guard) = &arm.guard {
                    let _test = this.value(guard, at);
                }
                this.value(&arm.body, at)
            }));
            ways.push(inside);
        }
        ways.retain(|way| way.reached);
        if let Some(joined) = ways_of(ways, &mut self.things) {
            *at = joined;
        }
        objs
    }

    fn binary(
        &mut self,
        node: &'p DartExpr,
        op: &str,
        (left, right): (&'p DartExpr, &'p DartExpr),
        at: &mut Point,
    ) -> Objs {
        let mut objs = self.before(vec![right], |this| this.value(left, at));
        if matches!(op, "??" | "&&" | "||") {
            let mut otherwise = at.clone();
            let other = self.value(right, &mut otherwise);
            self.join(at, otherwise);
            if op != "??" {
                return Objs::new();
            }
            objs.extend(other);
            return objs;
        }
        let other = self.value(right, at);
        match self.value_of(left) {
            Value::Object(_) => Objs::from([self.site_open(node, at)]),
            Value::Plain => Objs::new(),
            _ if op == "+" => self.combined(node, &[objs, other], at),
            _ => Objs::new(),
        }
    }

    /// A thing nothing is known of, made at `node`.
    pub(super) fn site_open(&mut self, node: &DartExpr, at: &mut Point) -> Obj {
        let site = self.runs(node, at);
        self.make(site, 0, true)
    }

    /// A new collection at `node` with the items of each of `parts`, when one
    /// of them is a collection.
    pub(super) fn combined(&mut self, node: &DartExpr, parts: &[Objs], at: &mut Point) -> Objs {
        if parts.iter().all(Objs::is_empty) {
            return Objs::new();
        }
        let items: Vec<_> = parts.iter().map(|part| self.items(part, at)).collect();
        let site = self.runs(node, at);
        let made = self.make(site, 0, false);
        for items in items {
            at.heap
                .put(&mut self.things, made, Part::Item, &items, false);
        }
        Objs::from([made])
    }

    /// A list, set, map or record literal.
    fn collected(&mut self, node: &'p DartExpr, at: &mut Point) -> Objs {
        let site = self.runs(node, at);
        let made = self.make(site, 0, false);
        match node {
            DartExpr::List(items, ..) | DartExpr::MapElements(items, _) => {
                for item in items {
                    self.element(made, item, at);
                }
            }
            DartExpr::Map(entries, _) => {
                for (key, value) in entries {
                    let _key = self.value(key, at);
                    self.element(made, value, at);
                }
            }
            DartExpr::Record(values) => {
                for (index, value) in (1..).zip(values) {
                    self.record_value(made, &format!("${index}"), value, at);
                }
            }
            DartExpr::NamedRecord(values) => {
                for (name, value) in values {
                    self.record_value(made, name, value, at);
                }
            }
            _ => {}
        }
        Objs::from([made])
    }

    fn record_value(&mut self, made: Obj, name: &str, value: &'p DartExpr, at: &mut Point) {
        let objs = self.value(value, at);
        let field = Part::field(name);
        at.heap.put(&mut self.things, made, field, &objs, true);
        at.heap
            .put(&mut self.things, made, Part::Item, &objs, false);
    }

    /// Puts what the element `item` of a literal stands for in `made`.
    fn element(&mut self, made: Obj, item: &'p DartExpr, at: &mut Point) {
        match item {
            DartExpr::Spread { value, .. } => {
                let held = self.value(value, at);
                let items = self.items(&held, at);
                at.heap
                    .put(&mut self.things, made, Part::Item, &items, false);
            }
            DartExpr::CollectionIf {
                condition,
                then_item,
                else_item,
                ..
            } => {
                let _test = self.value(condition, at);
                let mut otherwise = at.clone();
                self.element(made, then_item, at);
                if let Some(item) = else_item {
                    self.element(made, item, &mut otherwise);
                }
                self.join(at, otherwise);
            }
            DartExpr::CollectionFor {
                variable,
                iterable,
                item,
                ..
            } => {
                let held = self.value(iterable, at);
                self.frames
                    .push(Frame::Function(std::slice::from_ref(variable)));
                let ways = self.around(vec![at.clone()], |this, mut at| {
                    let bound = [(variable.name.clone(), this.items(&held, &at))];
                    this.scoped(&bound, &mut at, |this, at| this.element(made, item, at));
                    vec![at]
                });
                self.go_on(item, ways, at);
                let _done = self.frames.pop();
            }
            DartExpr::CollectionForLoop { parts, item, .. } => {
                let init = parts.init.as_deref().map(std::slice::from_ref);
                self.collected_loop(made, init.unwrap_or(&[]), parts, item, at);
            }
            DartExpr::MapEntry { key, value } => {
                let _key = self.value(key, at);
                self.element(made, value, at);
            }
            _ => {
                let objs = self.value(item, at);
                at.heap
                    .put(&mut self.things, made, Part::Item, &objs, false);
            }
        }
    }

    fn collected_loop(
        &mut self,
        made: Obj,
        init: &'p [super::ast::DartStmt],
        parts: &'p super::ast::DartForParts,
        item: &'p DartExpr,
        at: &mut Point,
    ) {
        let hidden = self.starts(init, at);
        let ways = self.around(vec![at.clone()], |this, mut at| {
            if let Some(test) = &parts.condition {
                let _test = this.value(test, &mut at);
            }
            this.element(made, item, &mut at);
            for update in &parts.updates {
                let _unused = this.value(update, &mut at);
            }
            vec![at]
        });
        self.go_on(item, ways, at);
        restore(&hidden, at);
    }

    /// What `expr` answers, and where a change to it is written.
    pub(super) fn place(&mut self, expr: &'p DartExpr, at: &mut Point) -> Place {
        match expr {
            DartExpr::NullCheck(inner, _) => self.place(inner, at),
            DartExpr::CascadeReceiver(_) => match self.receivers.last() {
                Some((place, ..)) => place.clone(),
                None => nowhere(Objs::new()),
            },
            DartExpr::Ident(name) => self.name_place(expr, name, at),
            DartExpr::Field { target, field } => self.member_place(expr, target, field, at),
            DartExpr::Index { target, index, .. } => {
                let kind = self.value_of(target);
                let place = self.before(vec![index], |this| this.place(target, at));
                let key = self.value(index, at);
                if let Value::Object(class) = &kind {
                    let run = self.project.members(Some(class), "[]");
                    let given = super::alias_summaries::Given::to(place.objs, vec![key]);
                    return nowhere(self.run_any(&run, &given, expr, true, at));
                }
                Place {
                    objs: self.items(&place.objs, at),
                    inside: true,
                    ..place
                }
            }
            // `(m[k] ??= []).add(v)` and `m.putIfAbsent(k, () => []).add(v)`.
            DartExpr::Assign { target, .. } if !matches!(target.as_ref(), DartExpr::Ident(_)) => {
                let objs = self.value(expr, at);
                let place = self.place(target, at);
                Place { objs, ..place }
            }
            DartExpr::Assign { target, .. } => {
                let _given = self.value(expr, at);
                self.place(target, at)
            }
            DartExpr::Call { callee, .. } => match callee.as_ref() {
                DartExpr::Field { target, field } if field == "putIfAbsent" => {
                    let objs = self.value(expr, at);
                    let place = self.place(target, at);
                    Place {
                        objs,
                        inside: true,
                        ..place
                    }
                }
                _ => nowhere(self.value(expr, at)),
            },
            _ => nowhere(self.value(expr, at)),
        }
    }
}

pub(super) fn nowhere(objs: Objs) -> Place {
    Place {
        objs,
        cell: Cell::Nowhere,
        inside: false,
    }
}
