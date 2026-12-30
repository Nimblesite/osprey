//! What a Dart expression may answer, and what evaluating it changes
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_flow::{restore, ways_of};
use super::alias_frames::Frame;
use super::alias_members::spelled;
use super::alias_scan::{Point, Scan};
use super::alias_things::{Kind, Made, Obj, Objs, Part, Thing};
use super::alias_told::{Cell, Place, Stands};
use super::alias_types::{Value, STEPS};
use super::ast::{DartExpr, DartParam, DartSwitchArm};
use super::collection_writes::named;
use super::constants::kind_of;
use super::local_slots::direct_children;
use super::lower_forms::cascade_steps;
use osprey_ast::Position;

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
            kind: Kind::Other,
        }))
    }

    /// The site of `node`, which is about to run once more.
    pub(super) fn runs(&mut self, node: &DartExpr, at: &mut Point) -> usize {
        let site = self.things.site(node);
        if !self.since.ran.insert(site) {
            at.heap.age(&mut self.things, site);
        }
        site
    }

    /// The same, for a call that tells what it makes from what it made before
    /// by itself.
    pub(super) fn ran_at(&mut self, node: &DartExpr) -> usize {
        let site = self.things.site(node);
        let _new = self.since.ran.insert(site);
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
            DartExpr::NullCheck(inner, _) | DartExpr::Cast { expr: inner, .. } => {
                self.value(inner, at)
            }
            DartExpr::Unary { op, operand } => self.negated(expr, op, operand, at),
            DartExpr::Interpolated(parts) => self.interpolated(parts, at),
            DartExpr::Lambda { .. } => self.literal(expr, None, false, at),
            DartExpr::List(..)
            | DartExpr::Map(..)
            | DartExpr::MapElements(..)
            | DartExpr::Record(_)
            | DartExpr::NamedRecord(_) => self.collection_made(expr, at),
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
            DartExpr::Cascade { pos, .. } => self.cascaded(expr, *pos, at),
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
                let _unused = self.operands(&direct_children(expr), at);
                Objs::new()
            }
        }
    }

    fn cascaded(&mut self, expr: &'p DartExpr, pos: Position, at: &mut Point) -> Objs {
        let (receiver, sections) = cascade_steps(expr);
        let rest: Vec<_> = sections.iter().map(|(section, _)| *section).collect();
        let place = self.before(rest.clone(), |this| this.place(receiver, at));
        self.receivers.push((place.clone(), pos, receiver));
        for (next, section) in (1..).zip(&rest) {
            let later = rest.get(next..).unwrap_or(&[]);
            let _unused = self.before(later.to_vec(), |this| this.value(section, at));
        }
        let _done = self.receivers.pop();
        place.objs
    }

    /// The value of a `switch` over `scrutinee`: that of any of its `arms`.
    fn switched(
        &mut self,
        scrutinee: &'p DartExpr,
        arms: &'p [DartSwitchArm],
        at: &mut Point,
    ) -> Objs {
        let guards = arms.iter().filter_map(|arm| arm.guard.as_ref());
        let next = guards.chain(arms.iter().map(|arm| &arm.body)).collect();
        let held = self.before(next, |this| this.value(scrutinee, at));
        let before = at.clone();
        let mut objs = Objs::new();
        let mut ways = vec![before.clone()];
        for arm in arms {
            let mut inside = before.clone();
            let bound = self.bound_by(&arm.pattern, &held, scrutinee, &mut inside);
            objs.extend(self.scoped(&bound, &mut inside, |this, at| {
                if let Some(guard) = &arm.guard {
                    let _test = this.before(vec![&arm.body], |this| this.value(guard, at));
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
        if matches!(op, "??" | "&&" | "||") {
            return self.either_value(op, (left, right), at);
        }
        let both = self.operands(&[left, right], at);
        if let Some(objs) = self.operator_called(node, op, (left, right), &both, at) {
            return objs;
        }
        match self.value_of(left) {
            Value::Object(_) => Objs::from([self.site_open(node, at)]),
            Value::Unknown | Value::Collection if op == "+" => self.combined(node, &both, at),
            _ => Objs::new(),
        }
    }

    /// `left op right`, which may leave `right` out.
    fn either_value(
        &mut self,
        op: &str,
        (left, right): (&'p DartExpr, &'p DartExpr),
        at: &mut Point,
    ) -> Objs {
        let mut objs = self.before(vec![right], |this| this.value(left, at));
        let mut otherwise = at.clone();
        let other = self.either_rhs(op, left, right, &mut otherwise);
        self.join(at, otherwise);
        if op == "??" {
            objs.extend(other);
            return objs;
        }
        Objs::new()
    }

    fn either_rhs(
        &mut self,
        op: &str,
        left: &'p DartExpr,
        right: &'p DartExpr,
        at: &mut Point,
    ) -> Objs {
        if op == "&&" {
            self.with_narrowed(left, false, |this| this.value(right, at))
        } else {
            self.value(right, at)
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
    pub(super) fn collected(&mut self, node: &'p DartExpr, at: &mut Point) -> Objs {
        let site = self.runs(node, at);
        let made = self.collection(site, kind_of(node));
        match node {
            DartExpr::List(items, ..) | DartExpr::MapElements(items, ..) => {
                let items: Vec<_> = items.iter().collect();
                self.elements(made, &items, at);
            }
            DartExpr::Map(entries, ..) => {
                let entries = entries.iter().flat_map(|(key, value)| [key, value]);
                let _keys = self.in_turn(&entries.collect::<Vec<_>>(), at, |this, it, ran, at| {
                    if ran.len() % 2 == 0 {
                        this.operand(it, at)
                    } else {
                        this.element(made, it, at)
                    }
                });
            }
            DartExpr::Record(values) => {
                let answers = self.operands(&values.iter().collect::<Vec<_>>(), at);
                let names = (1..).map(|index: usize| format!("${index}"));
                self.fields_of_record(made, names.zip(answers), at);
            }
            DartExpr::NamedRecord(values) => {
                let (names, values): (Vec<_>, Vec<_>) = values
                    .iter()
                    .map(|(name, value)| (name.clone(), value))
                    .unzip();
                let answers = self.operands(&values, at);
                self.fields_of_record(made, names.into_iter().zip(answers), at);
            }
            _ => {}
        }
        Objs::from([made])
    }

    fn fields_of_record(
        &mut self,
        made: Obj,
        fields: impl Iterator<Item = (String, Objs)>,
        at: &mut Point,
    ) {
        for (name, objs) in fields {
            let field = Part::field(&name);
            at.heap.put(&mut self.things, made, field, &objs, true);
            at.heap
                .put(&mut self.things, made, Part::Item, &objs, false);
        }
    }

    /// Puts what each of `items` of a literal stands for in `made`.
    fn elements(&mut self, made: Obj, items: &[&'p DartExpr], at: &mut Point) {
        let _items = self.in_turn(items, at, |this, item, _, at| this.element(made, item, at));
    }

    /// Puts what the element `item` of a literal stands for in `made`, and
    /// answers it.
    fn element(&mut self, made: Obj, item: &'p DartExpr, at: &mut Point) -> Place {
        match item {
            DartExpr::Spread { value, .. } => {
                let held = self.value(value, at);
                let items = self.items(&held, at);
                self.element_put(made, nowhere(items), at)
            }
            DartExpr::CollectionIf {
                condition,
                then_item,
                else_item,
                ..
            } => {
                let mut items: Vec<&'p DartExpr> = vec![then_item];
                items.extend(else_item.as_deref());
                let _test = self.before(items, |this| this.value(condition, at));
                let mut otherwise = at.clone();
                let mut objs = self.element(made, then_item, at).objs;
                if let Some(item) = else_item {
                    objs.extend(self.element(made, item, &mut otherwise).objs);
                }
                self.join(at, otherwise);
                nowhere(objs)
            }
            DartExpr::CollectionFor {
                variable,
                iterable,
                item,
                ..
            } => {
                self.collected_each(made, (variable, iterable), item, at);
                nowhere(self.items(&Objs::from([made]), at))
            }
            DartExpr::CollectionForLoop { parts, item, .. } => {
                let init = parts.init.as_deref().map(std::slice::from_ref);
                self.collected_loop(made, init.unwrap_or(&[]), parts, item, at);
                nowhere(self.items(&Objs::from([made]), at))
            }
            DartExpr::MapEntry { key, value } => {
                let key = self.before(vec![value], |this| this.value(key, at));
                let place = self.after((item, &nowhere(key)), &[value], at, |this, at| {
                    this.element(made, value, at)
                });
                nowhere(place.objs)
            }
            _ => {
                let place = self.operand(item, at);
                self.element_put(made, place, at)
            }
        }
    }

    fn element_put(&mut self, made: Obj, place: Place, at: &mut Point) -> Place {
        at.heap
            .put(&mut self.things, made, Part::Item, &place.objs, false);
        place
    }

    /// `for (variable in iterable) item`, in the literal that `made` stands for.
    fn collected_each(
        &mut self,
        made: Obj,
        (variable, iterable): (&'p DartParam, &'p DartExpr),
        item: &'p DartExpr,
        at: &mut Point,
    ) {
        let held = self.before(vec![item], |this| this.value(iterable, at));
        self.walks_part((variable, iterable), &held, at);
        let outer = self.frames.len();
        let own = Frame::Function(std::slice::from_ref(variable));
        self.frames.extend([Frame::Rest(vec![item]), own]);
        let ways = self.around(vec![at.clone()], |this, at| {
            this.collected_turn(made, (variable, &held), item, at)
        });
        self.go_on(item, ways, at);
        self.frames.truncate(outer);
        let _done = self.loops.walks.pop();
    }

    /// One turn of that, over what `held` stands for.
    fn collected_turn(
        &mut self,
        made: Obj,
        (variable, held): (&DartParam, &Objs),
        item: &'p DartExpr,
        mut at: Point,
    ) -> Vec<Point> {
        let items = self.items(held, &at);
        let bound = [(variable.name.clone(), items.clone())];
        let _item = self.scoped(&bound, &mut at, |this, at| {
            this.after_turns(made, &items, at, |this, at| this.element(made, item, at))
        });
        self.turn_ends(&mut at);
        vec![at]
    }

    fn collected_loop(
        &mut self,
        made: Obj,
        init: &'p [super::ast::DartStmt],
        parts: &'p super::ast::DartForParts,
        item: &'p DartExpr,
        at: &mut Point,
    ) {
        self.frames.push(Frame::Rest(vec![item]));
        let hidden = self.starts(init, at);
        let _first = self.frames.pop();
        let again = parts.updates.iter().chain(parts.condition.as_deref());
        let again = again.chain([item]).collect();
        self.frames.push(Frame::Rest(again));
        let ways = self.around(vec![at.clone()], |this, mut at| {
            if let Some(test) = &parts.condition {
                let _test = this.value(test, &mut at);
            }
            let _item = this.after_turns(made, &Objs::new(), &mut at, |this, at| {
                this.element(made, item, at)
            });
            for update in &parts.updates {
                let _unused = this.value(update, &mut at);
            }
            vec![at]
        });
        let _done = self.frames.pop();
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
            DartExpr::Index { target, index, .. } => self.item_place(expr, target, index, at),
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
