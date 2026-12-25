//! Assignments in code an expression only sometimes runs
//! ([FLAVOR-DART-IMPERATIVE]). A plain local is bound anew ahead of the
//! statement (`pending`), so the right side of `&&`, `||` or `??` that assigns
//! one, either side of `?:` or an arm of a `switch` expression becomes a
//! statement there: `var chosen = false; if (left) { chosen = right; }`. Any
//! other place an assignment only sometimes runs is refused.
use super::ast::{DartExpr, DartStmt, DartSwitchArm, DartSwitchCase, DartType, DartVar};
use super::branch_effects::assigned_in;
use super::lower::Lowerer;
use super::lower_context::named_dart_type;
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
            _ => ((self.expression_type_hint(left)?, Some(left.clone())), None),
        };
        let chosen = self.chosen(start, pos, |name, pos| DartStmt::If {
            cond: open.unwrap_or_else(|| is_null(name, pos)),
            then_branch: vec![assign(name, right, pos)],
            else_branch: None,
            pos,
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
        let start = (self.common_type([then, otherwise])?, None);
        let chosen = self.chosen(start, Position::default(), |name, pos| DartStmt::If {
            cond: cond.clone(),
            then_branch: vec![assign(name, then, pos)],
            else_branch: Some(vec![assign(name, otherwise, pos)]),
            pos,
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
        let start = (self.common_type(arms.iter().map(|arm| &arm.body))?, None);
        let chosen = self.chosen(start, pos, |name, pos| {
            let case = |arm: &DartSwitchArm| DartSwitchCase {
                pattern: arm.pattern.clone(),
                body: vec![assign(name, &arm.body, pos)],
            };
            DartStmt::Switch {
                scrutinee: scrutinee.clone(),
                cases: arms.iter().map(case).collect(),
                pos,
            }
        });
        Some(self.lower_expr(&chosen))
    }

    /// Refuses an assignment in the rest of `target?.rest` or in an element
    /// of a literal under an `if` or a `for`.
    pub(super) fn refuse_sometimes_assigned(&mut self, expr: &DartExpr) -> Option<Expr> {
        let (construct, inner) = match expr {
            DartExpr::NullAware { rest, .. } => ("an assignment after `?.`", vec![rest.as_ref()]),
            DartExpr::List(items, ..) | DartExpr::MapElements(items, _) => (
                "an assignment under a collection `if` or `for`",
                items.iter().flat_map(sometimes_added).collect(),
            ),
            _ => return None,
        };
        let pos = inner.iter().find_map(|expr| self.assigning_site(expr))?;
        Some(self.unlowered(construct, pos))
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

    fn assigns_one_of<'e>(&self, sides: impl IntoIterator<Item = &'e DartExpr>) -> bool {
        assigned_in(sides)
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

    /// `T name = init;` and the statement `choose` makes for `name`, run ahead
    /// of the statement around it; then `name`.
    fn chosen(
        &mut self,
        (ty, init): Chosen,
        pos: Position,
        choose: impl FnOnce(&str, Position) -> DartStmt,
    ) -> DartExpr {
        // Sites of their own: the local may change type between the two.
        let [first, then] = [pos, pos].map(|pos| self.next_synth_pos(pos));
        let name = format!("__dart#chosen_{}", self.synth_seq);
        let declared = DartStmt::Vars(vec![DartVar {
            name: name.clone(),
            ty: Some(ty),
            init,
            pos: first,
            start: 0,
        }]);
        let mut ran = Vec::new();
        for stmt in [declared, choose(&name, then)] {
            self.lower_header_stmt(&stmt, (ENDS, pos), &mut ran);
        }
        for stmt in ran {
            self.run_first(stmt);
        }
        DartExpr::Ident(name)
    }
}

/// The parts of a literal's element that are only sometimes added, or often.
fn sometimes_added(item: &DartExpr) -> Vec<&DartExpr> {
    match item {
        DartExpr::CollectionIf {
            then_item,
            else_item,
            ..
        } => std::iter::once(then_item.as_ref())
            .chain(else_item.as_deref())
            .collect(),
        DartExpr::CollectionFor { item, .. } | DartExpr::CollectionForLoop { item, .. } => {
            vec![item]
        }
        _ => Vec::new(),
    }
}

fn assign(name: &str, value: &DartExpr, pos: Position) -> DartStmt {
    DartStmt::Assign {
        name: name.to_owned(),
        op: None,
        value: value.clone(),
        pos,
    }
}

fn negated(expr: &DartExpr) -> DartExpr {
    DartExpr::Unary {
        op: "!".to_owned(),
        operand: Box::new(expr.clone()),
    }
}

fn is_null(name: &str, pos: Position) -> DartExpr {
    DartExpr::Binary {
        op: "==".to_owned(),
        left: Box::new(DartExpr::Ident(name.to_owned())),
        right: Box::new(DartExpr::Null),
        pos,
    }
}
