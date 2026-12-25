//! The order the operands of an expression run in ([FLAVOR-DART-IMPERATIVE]).
//! An assignment to a plain local runs ahead of its statement (`pending`), so
//! what stands to its left and calls code, or reads what code can change, runs
//! ahead too, in the order it is written: `p('a') + (n = p('b'))`.
use super::ast::{DartExpr, DartInterpPart};
use super::local_slots::direct_children;
use super::lower::Lowerer;
use osprey_ast::Position;

impl Lowerer<'_> {
    /// `expr` over what its operands ahead of an assignment answered, bound
    /// ahead of the statement. `None` when none has to be.
    pub(super) fn operands_first(&mut self, expr: &DartExpr) -> Option<DartExpr> {
        if !self.assigns_somewhere() {
            return None;
        }
        let mut ordered = expr.clone();
        let mut operands = operands_mut(&mut ordered);
        let last = operands.iter().rposition(|operand| {
            self.assigns_one_of([&**operand]) && self.changes_shared(operand)
        })?;
        let mut moved = false;
        for operand in operands.iter_mut().take(last) {
            if !self.changes_shared(operand) && !self.reads_shared(operand) {
                continue;
            }
            let mut ran = Vec::new();
            **operand = self.kept(operand, None, position_of(operand), &mut ran);
            for stmt in ran {
                self.run_first(stmt);
            }
            moved = true;
        }
        moved.then_some(ordered)
    }

    /// Whether `expr` calls code, or assigns anything but a plain local.
    fn changes_shared(&self, expr: &DartExpr) -> bool {
        let own = match expr {
            DartExpr::Assign { target, .. } => {
                !matches!(target.as_ref(), DartExpr::Ident(name) if self.assigns_here(name))
            }
            _ => false,
        };
        let children = direct_children(expr);
        own || self.calls(expr) || children.into_iter().any(|child| self.changes_shared(child))
    }

    /// Whether `expr` reads what a call can change: anything but a plain local.
    fn reads_shared(&self, expr: &DartExpr) -> bool {
        match expr {
            DartExpr::Ident(name) => {
                !self.bindings.contains_key(name)
                    && (self.is_local(name) || self.expression_type_hint(expr).is_some())
            }
            DartExpr::Field { .. } | DartExpr::Index { .. } => true,
            _ => direct_children(expr)
                .into_iter()
                .any(|child| self.reads_shared(child)),
        }
    }
}

/// The operands of `expr` that always run, in the order they do.
fn operands_mut(expr: &mut DartExpr) -> Vec<&mut DartExpr> {
    match expr {
        DartExpr::Binary {
            op, left, right, ..
        } if !matches!(op.as_str(), "&&" | "||" | "??") => vec![left, right],
        DartExpr::Index { target, index, .. } => vec![target, index],
        DartExpr::Cascade {
            target, section, ..
        } => vec![target, section],
        DartExpr::Call { callee, args, .. } => {
            let receiver = match callee.as_mut() {
                DartExpr::Field { target, .. } => Some(target.as_mut()),
                _ => None,
            };
            let args = args.iter_mut().map(|arg| &mut arg.value);
            receiver.into_iter().chain(args).collect()
        }
        DartExpr::Assign { target, value, .. } => match target.as_mut() {
            DartExpr::Field { target, .. } => vec![target, value],
            DartExpr::Index { target, index, .. } => vec![target, index, value],
            _ => Vec::new(),
        },
        DartExpr::List(items, ..) | DartExpr::Record(items) => {
            items.iter_mut().filter_map(element_mut).collect()
        }
        DartExpr::NamedRecord(fields) => fields.iter_mut().map(|(_, value)| value).collect(),
        DartExpr::Map(entries, _) => entries
            .iter_mut()
            .flat_map(|(key, value)| [key, value])
            .collect(),
        DartExpr::Interpolated(parts) => parts.iter_mut().filter_map(shown_mut).collect(),
        _ => Vec::new(),
    }
}

/// The value of a list item that is always there.
fn element_mut(item: &mut DartExpr) -> Option<&mut DartExpr> {
    match item {
        DartExpr::Spread { value, .. } => Some(value),
        DartExpr::CollectionIf { .. }
        | DartExpr::CollectionFor { .. }
        | DartExpr::CollectionForLoop { .. } => None,
        _ => Some(item),
    }
}

fn shown_mut(part: &mut DartInterpPart) -> Option<&mut DartExpr> {
    match part {
        DartInterpPart::Expr(shown) => Some(shown),
        DartInterpPart::Text(_) => None,
    }
}

/// Where `expr` stands in the source, as near as it says.
pub(super) fn position_of(expr: &DartExpr) -> Position {
    match expr {
        DartExpr::Call { pos, .. }
        | DartExpr::Binary { pos, .. }
        | DartExpr::Index { pos, .. }
        | DartExpr::Assign { pos, .. }
        | DartExpr::Cascade { pos, .. }
        | DartExpr::Cast { pos, .. }
        | DartExpr::NullCheck(_, pos)
        | DartExpr::List(_, pos, _)
        | DartExpr::Lambda { pos, .. }
        | DartExpr::SwitchExpr { pos, .. } => *pos,
        _ => direct_children(expr)
            .into_iter()
            .map(position_of)
            .find(|pos| *pos != Position::default())
            .unwrap_or_default(),
    }
}
