//! Assignments in code an expression only sometimes runs
//! ([FLAVOR-DART-IMPERATIVE]). A plain local is bound anew ahead of the
//! statement (`pending`), so the right side of `&&`, `||` or `??` that assigns
//! one, either side of `?:` or an arm of a `switch` expression becomes a
//! statement there: `var chosen = false; if (left) { chosen = right; }`. So
//! does a literal with an `if` or a `for`: `[if (c) i++]` is a new list and
//! `if (c) list.add(i++);`. Any other place an assignment only sometimes runs
//! is refused.
use super::ast::{
    DartArg, DartExpr, DartForIn, DartLoop, DartStmt, DartSwitchArm, DartSwitchCase, DartType,
    DartVar,
};
use super::built::list_of;
use super::collection_lists::is_control;
use super::collection_sets::set_of;
use super::lower::Lowerer;
use super::lower_context::named_dart_type;
use super::operand_order::position_of;
use osprey_ast::{Expr, Position};

/// Why a statement made here cannot end the block around it.
const ENDS: &str = "a condition that ends its block";

/// The local that takes the value, as its type and what it starts as.
type Chosen = (DartType, Option<DartExpr>);

impl Lowerer<'_> {
    /// `left op right` for an `op` that may skip `right`, which assigns.
    pub(super) fn assigning_right_side(
        &mut self,
        op: &str,
        (left, right): (&DartExpr, &DartExpr),
        pos: Position,
    ) -> Option<Expr> {
        if !matches!(op, "&&" | "||" | "??") || !self.assigns_one_of([right]) {
            return None;
        }
        let as_bool = named_dart_type("bool", pos);
        let (start, open) = match op {
            "&&" => ((as_bool, Some(DartExpr::Bool(false))), Some(left.clone())),
            "||" => ((as_bool, Some(DartExpr::Bool(true))), Some(negated(left))),
            _ => match self.expression_type_hint(left) {
                Some(ty) => ((ty, Some(left.clone())), None),
                None => return Some(self.untold("an assignment to the right of `??`", pos)),
            },
        };
        let chosen = self.chosen(start, pos, |_, name, pos| {
            let open = open.unwrap_or_else(|| is_null(DartExpr::Ident(name.to_owned()), pos));
            vec![only_if(open, vec![assign(name, right, pos)], pos)]
        });
        Some(self.lower_expr(&chosen))
    }

    /// `cond ? then : otherwise` where either side assigns.
    pub(super) fn assigning_choice(
        &mut self,
        cond: &DartExpr,
        (then, otherwise): (&DartExpr, &DartExpr),
    ) -> Option<Expr> {
        if !self.assigns_one_of([then, otherwise]) {
            return None;
        }
        let Some(ty) = self.common_type([then, otherwise]) else {
            let pos = [then, otherwise].map(|side| self.assigning_site(side));
            let pos = pos.into_iter().flatten().next().unwrap_or_default();
            return Some(self.untold("an assignment in a `?:`", pos));
        };
        let start = (ty, None);
        let chosen = self.chosen(start, Position::default(), |_, name, pos| {
            vec![DartStmt::If {
                cond: cond.clone(),
                then_branch: vec![assign(name, then, pos)],
                else_branch: Some(vec![assign(name, otherwise, pos)]),
                pos,
            }]
        });
        Some(self.lower_expr(&chosen))
    }

    /// `switch (scrutinee) { … }` as a value where an arm assigns.
    pub(super) fn assigning_switch(
        &mut self,
        scrutinee: &DartExpr,
        arms: &[DartSwitchArm],
        pos: Position,
    ) -> Option<Expr> {
        if !self.assigns_one_of(arms.iter().map(|arm| &arm.body)) {
            return None;
        }
        if arms.iter().any(|arm| arm.guard.is_some()) {
            return Some(self.unlowered("an assignment in a `switch` with a guard", pos));
        }
        let Some(ty) = self.common_type(arms.iter().map(|arm| &arm.body)) else {
            return Some(self.untold("an assignment in a `switch` expression", pos));
        };
        let start = (ty, None);
        let chosen = self.chosen(start, pos, |_, name, pos| {
            let case = |arm: &DartSwitchArm| DartSwitchCase {
                pattern: arm.pattern.clone(),
                body: vec![assign(name, &arm.body, pos)],
            };
            vec![DartStmt::Switch {
                scrutinee: scrutinee.clone(),
                cases: arms.iter().map(case).collect(),
                pos,
            }]
        });
        Some(self.lower_expr(&chosen))
    }

    /// `construct`, refused as nothing says the type of the value it answers.
    fn untold(&mut self, construct: &str, pos: Position) -> Expr {
        let construct = format!("{construct} whose type the program does not say");
        self.unlowered(&construct, pos)
    }

    /// What `expr` is when the rest of `target?.rest`, or an element under an
    /// `if` or a `for`, runs beside an assignment.
    pub(super) fn sometimes_assigned(&mut self, expr: &DartExpr) -> Option<Expr> {
        match expr {
            DartExpr::NullAware {
                target,
                binder,
                rest,
            } if self.assigns_one_of([rest.as_ref()]) => self.assigning_rest(target, binder, rest),
            DartExpr::List(items, at, ty) => self.assigning_elements(items, ty.as_ref(), at.pos),
            _ => None,
        }
    }

    /// `target?.rest` where `rest` assigns: `T? chosen;` and
    /// `if (target != null) { chosen = target.rest; }`.
    fn assigning_rest(&mut self, target: &DartExpr, binder: &str, rest: &DartExpr) -> Option<Expr> {
        let pos = self.assigning_site(rest);
        let refused =
            |this: &mut Self| pos.map(|pos| this.unlowered("an assignment after `?.`", pos));
        let held = self.expression_type_hint(target);
        let Some(held) = held.map(|ty| ty.non_nullable().clone()) else {
            return refused(self);
        };
        let outer = self.bindings.insert(binder.to_owned(), Some(held.clone()));
        let answer = self.expression_type_hint(rest);
        let _outer = match outer {
            Some(outer) => self.bindings.insert(binder.to_owned(), outer),
            None => self.bindings.remove(binder),
        };
        let Some(answer) = answer else {
            return refused(self);
        };
        let nullable = |ty: &DartType| DartType::Nullable(Box::new(ty.non_nullable().clone()));
        let start = (nullable(&answer), Some(DartExpr::Null));
        let there = format!("{binder}#there");
        let chosen = self.chosen(start, position_of(rest), |_, name, pos| {
            let local = |name: &str, ty: DartType, init: DartExpr| {
                DartStmt::Vars(vec![DartVar {
                    name: name.to_owned(),
                    ty: Some(ty),
                    init: Some(init),
                    late: false,
                    pos,
                    start: 0,
                }])
            };
            let present = binary("!=", DartExpr::Ident(there.clone()), DartExpr::Null, pos);
            let value = DartExpr::NullCheck(Box::new(DartExpr::Ident(there.clone())), pos);
            let run = vec![local(binder, held.clone(), value), assign(name, rest, pos)];
            vec![
                local(&there, nullable(&held), target.clone()),
                only_if(present, run, pos),
            ]
        });
        Some(self.lower_expr(&chosen))
    }

    /// `[…, if (c) …, for (…) …]` where an element assigns a local: a new list,
    /// and a statement for each element that adds to it.
    pub(super) fn assigning_elements(
        &mut self,
        items: &[DartExpr],
        ty: Option<&DartType>,
        pos: Position,
    ) -> Option<Expr> {
        if !items.iter().any(is_control) || !self.assigns_one_of(items) {
            return None;
        }
        let element = || self.literal_element(items);
        let list = match ty {
            Some(DartType::Named { name, args, .. }) if name == "Set" && args.is_empty() => {
                element().map(|element| set_of(Some(element), pos))
            }
            Some(ty) => Some(ty.clone()),
            None => element().map(list_of),
        };
        let Some(list) = list else {
            return Some(self.unlowered("an assignment under a collection `if` or `for`", pos));
        };
        let start = (
            list.clone(),
            Some(DartExpr::List(Vec::new(), pos.into(), Some(list))),
        );
        let made = self.chosen(start, pos, |this, name, pos| {
            let added = items.iter().map(|item| this.added(name, item, pos));
            added.collect()
        });
        Some(self.lower_expr(&made))
    }

    /// The statement that adds the element `item` of a literal to `list`.
    fn added(&mut self, list: &str, item: &DartExpr, pos: Position) -> DartStmt {
        let pos = self.next_synth_pos(pos);
        match item {
            DartExpr::CollectionIf {
                condition,
                then_item,
                else_item,
                ..
            } => DartStmt::If {
                cond: condition.as_ref().clone(),
                then_branch: vec![self.added(list, then_item, pos)],
                else_branch: else_item
                    .as_deref()
                    .map(|item| vec![self.added(list, item, pos)]),
                pos,
            },
            DartExpr::CollectionFor {
                variable,
                iterable,
                item,
                ..
            } => DartStmt::ForIn(DartForIn {
                variable: variable.as_ref().clone(),
                iterable: iterable.as_ref().clone(),
                index: None,
                body: vec![self.added(list, item, pos)],
                pos,
            }),
            DartExpr::CollectionForLoop { parts, item, .. } => DartStmt::Loop(DartLoop {
                init: parts.init.as_deref().cloned().into_iter().collect(),
                condition: parts.condition.as_deref().cloned(),
                updates: parts.updates.clone(),
                body: vec![self.added(list, item, pos)],
                test_after: false,
                pos,
            }),
            DartExpr::Spread {
                value, null_aware, ..
            } => {
                let value = value.as_ref().clone();
                let there = if *null_aware {
                    let none = DartExpr::List(Vec::new(), pos.into(), None);
                    binary("??", value, none, pos)
                } else {
                    value
                };
                adds(list, "addAll", there, pos)
            }
            _ => adds(list, "add", item.clone(), pos),
        }
    }

    /// Where `expr` assigns a plain local.
    fn assigning_site(&self, expr: &DartExpr) -> Option<Position> {
        let own = match expr {
            DartExpr::Assign { target, pos, .. } => match target.as_ref() {
                DartExpr::Ident(name) if self.assigns_here(name) => Some(*pos),
                _ => None,
            },
            _ => None,
        };
        let mut children = super::local_slots::direct_children(expr).into_iter();
        own.or_else(|| children.find_map(|child| self.assigning_site(child)))
    }

    pub(super) fn assigns_one_of<'e>(&self, sides: impl IntoIterator<Item = &'e DartExpr>) -> bool {
        self.assigned_in(sides)
            .iter()
            .any(|name| self.assigns_here(name))
    }

    /// The one type of `sides`, nullable when any is; `None` when unknown.
    fn common_type<'e>(&self, sides: impl IntoIterator<Item = &'e DartExpr>) -> Option<DartType> {
        let sides: Vec<_> = sides.into_iter().collect();
        let nullable = |ty: &DartType| matches!(ty, DartType::Nullable(_));
        let mut known = Vec::new();
        for side in &sides {
            match self.assigned_value(side) {
                DartExpr::Null => {}
                value => known.push(self.expression_type_hint(value)?),
            }
        }
        let holds_null = known.len() < sides.len() || known.iter().any(nullable);
        let ty = known.first()?.non_nullable().clone();
        Some(if holds_null {
            DartType::Nullable(Box::new(ty))
        } else {
            ty
        })
    }

    /// `value` for `name = value`, whose type that is, else `side` itself.
    fn assigned_value<'e>(&self, side: &'e DartExpr) -> &'e DartExpr {
        match side {
            DartExpr::Assign {
                target,
                op: None,
                value,
                ..
            } if matches!(target.as_ref(), DartExpr::Ident(name) if self.assigns_here(name)) => {
                value
            }
            _ => side,
        }
    }

    /// `T name = init;` and the statements `choose` makes for `name`, run ahead
    /// of the statement around it; then `name`.
    fn chosen(
        &mut self,
        (ty, init): Chosen,
        pos: Position,
        choose: impl FnOnce(&mut Self, &str, Position) -> Vec<DartStmt>,
    ) -> DartExpr {
        // Sites of their own: the local may change type between the two.
        let [first, then] = [pos, pos].map(|pos| self.next_synth_pos(pos));
        let name = format!("__dart#chosen_{}", self.synth_seq);
        let declared = DartStmt::Vars(vec![DartVar {
            name: name.clone(),
            ty: Some(ty),
            init,
            late: false,
            pos: first,
            start: 0,
        }]);
        let mut ran = Vec::new();
        let made = choose(self, &name, then);
        for stmt in std::iter::once(&declared).chain(&made) {
            self.lower_header_stmt(stmt, (ENDS, pos), &mut ran);
        }
        for stmt in ran {
            self.run_first(stmt);
        }
        DartExpr::Ident(name)
    }
}

/// `list.method(value);`.
fn adds(list: &str, method: &str, value: DartExpr, pos: Position) -> DartStmt {
    let call = DartExpr::Call {
        callee: Box::new(DartExpr::Field {
            target: Box::new(DartExpr::Ident(list.to_owned())),
            field: method.to_owned(),
        }),
        type_args: Vec::new(),
        args: vec![DartArg { name: None, value }],
        pos,
    };
    DartStmt::Expr(call, pos)
}

fn assign(name: &str, value: &DartExpr, pos: Position) -> DartStmt {
    DartStmt::Assign {
        name: name.to_owned(),
        op: None,
        value: value.clone(),
        pos,
    }
}

/// `target = value;` for a variable, a field or an index.
pub(super) fn written(target: DartExpr, value: &DartExpr, pos: Position) -> DartStmt {
    let value = value.clone();
    match target {
        DartExpr::Ident(name) => assign(&name, &value, pos),
        target => DartStmt::MemberAssign {
            target,
            op: None,
            value,
            pos,
        },
    }
}

/// `if (open) { run }`.
pub(super) fn only_if(open: DartExpr, run: Vec<DartStmt>, pos: Position) -> DartStmt {
    DartStmt::If {
        cond: open,
        then_branch: run,
        else_branch: None,
        pos,
    }
}

fn negated(expr: &DartExpr) -> DartExpr {
    DartExpr::Unary {
        op: "!".to_owned(),
        operand: Box::new(expr.clone()),
    }
}

pub(super) fn is_null(value: DartExpr, pos: Position) -> DartExpr {
    binary("==", value, DartExpr::Null, pos)
}

fn binary(op: &str, left: DartExpr, right: DartExpr, pos: Position) -> DartExpr {
    DartExpr::Binary {
        op: op.to_owned(),
        left: Box::new(left),
        right: Box::new(right),
        pos,
    }
}
