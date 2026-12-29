//! The order the operands of an expression run in ([FLAVOR-DART-IMPERATIVE]).
//! An assignment to a plain local runs ahead of its statement (`pending`), so
//! what stands to its left and could tell the difference runs ahead too, in the
//! order it is written: `p('a') + (n = p('b'))`. Anything else that has to run
//! first runs in a block that is the expression, so that a branch not taken
//! runs none of it and a loop runs all of it each time.
use super::ast::{DartArg, DartExpr, DartInterpPart, DartStmt, DartType};
use super::collection_lists::is_control;
use super::collection_ops::Kind;
use super::collection_writes::{named, written_by, written_inside, written_places};
use super::local_slots::direct_children;
use super::lower::Lowerer;
use super::lower_expr::finish_block;
use osprey_ast::{Expr, Position, Stmt};
use std::collections::BTreeSet;

impl Lowerer<'_> {
    /// `expr` with what must run first bound to names of its own, or `None`
    /// when Osprey already evaluates it in Dart's order.
    pub(super) fn lower_in_dart_order(&mut self, expr: &DartExpr) -> Option<Expr> {
        // A write of a collection in place holds its own operands.
        if self.writes_collection(expr) || self.as_write(expr).is_some() {
            return None;
        }
        let mut ran = Vec::new();
        let ordered = self
            .reads_first(expr, &mut ran)
            .or_else(|| self.names_last(expr, &mut ran))
            .or_else(|| self.operands_first(expr, &mut ran))
            .or_else(|| self.shown_last(expr, &mut ran))
            .or_else(|| self.arguments_in_turn(expr, &mut ran))?;
        if self.assigns_one_of([expr]) {
            for stmt in ran {
                self.run_first(stmt);
            }
            return Some(self.lower_expr(&ordered));
        }
        let value = self.lower_expr(&ordered);
        Some(finish_block(ran, Some(value), position_of(expr)))
    }

    /// `target op= value` as `target = target op value`, and `target ??= value`
    /// as `target ?? (target = value)`.
    fn reads_first(&mut self, expr: &DartExpr, ran: &mut Vec<Stmt>) -> Option<DartExpr> {
        let DartExpr::Assign {
            target,
            op: Some(op),
            value,
            postfix,
            pos,
        } = expr
        else {
            return None;
        };
        let assign = |target: DartExpr, value: Box<DartExpr>| DartExpr::Assign {
            target: Box::new(target),
            op: None,
            value,
            postfix: *postfix,
            pos: *pos,
        };
        if op == "??" {
            let target = self.read_ahead(target, value, ran)?;
            return Some(DartExpr::Binary {
                op: op.clone(),
                left: Box::new(target.clone()),
                right: Box::new(assign(target, value.clone())),
                pos: *pos,
            });
        }
        let write = (Some(op.as_str()), value.as_ref());
        let (target, value) = self.old_value_first(target, write, (*pos, ran))?;
        Some(assign(target, Box::new(value)))
    }

    /// `expr` over what its operands ahead of an assignment answered. `None`
    /// when none of them could tell that the assignment runs ahead.
    fn operands_first(&mut self, expr: &DartExpr, ran: &mut Vec<Stmt>) -> Option<DartExpr> {
        if !self.assigns_somewhere() {
            return None;
        }
        let mut ordered = expr.clone();
        let mut operands = operands_mut(&mut ordered);
        let mut assigned = BTreeSet::new();
        let (mut changes, mut reads) = (false, false);
        let mut last = None;
        for (at, operand) in operands.iter().enumerate().rev() {
            let (changing, reading) = (self.changes_shared(operand), self.reads_shared(operand));
            if last.is_none()
                && ((changing && (changes || reads))
                    || (reading && changes)
                    || (!matches!(&**operand, DartExpr::Ident(_)) && names_one(operand, &assigned)))
            {
                last = Some(at);
            }
            let own = self.assigned_in([&**operand]);
            let own: Vec<_> = own
                .into_iter()
                .filter(|name| self.assigns_here(name))
                .collect();
            if !own.is_empty() {
                changes |= changing;
                reads |= reading;
                assigned.extend(own);
            }
        }
        for operand in operands.iter_mut().take(last? + 1) {
            if self.tells(operand, &assigned) {
                **operand = self.kept_in_turn(operand, None, ran);
            }
        }
        Some(ordered)
    }

    /// The plain locals `expr` assigns.
    pub(super) fn assigned_locals(&self, expr: &DartExpr) -> BTreeSet<String> {
        let names = self.assigned_in([expr]).into_iter();
        names.filter(|name| self.assigns_here(name)).collect()
    }

    /// Whether `operand` could tell what runs before it from what runs after:
    /// it calls code, reads what code can change, or names one of `assigned`.
    pub(super) fn tells(&self, operand: &DartExpr, assigned: &BTreeSet<String>) -> bool {
        self.changes_shared(operand) || self.reads_shared(operand) || names_one(operand, assigned)
    }

    /// `operand` bound to a name of its own. An assignment in it runs ahead of
    /// the statement, so what ran before it has to be there by then.
    pub(super) fn kept_in_turn(
        &mut self,
        operand: &DartExpr,
        ty: Option<DartType>,
        ran: &mut Vec<Stmt>,
    ) -> DartExpr {
        if self.assigns_one_of([operand]) {
            for stmt in ran.drain(..) {
                self.run_first(stmt);
            }
        }
        self.kept(operand, ty, position_of(operand), ran)
    }

    /// A text with its values bound ahead of it, when one of them is an object
    /// that a later one may change: Dart works out every value before it asks
    /// any of them for its text.
    fn shown_last(&mut self, expr: &DartExpr, ran: &mut Vec<Stmt>) -> Option<DartExpr> {
        let DartExpr::Interpolated(_) = expr else {
            return None;
        };
        let assigned = self.assigned_locals(expr);
        let mut ordered = expr.clone();
        let mut shown = operands_mut(&mut ordered);
        let acts = self.implies_acts(expr);
        let last = self.last_ahead(&shown, acts)?;
        let mut keeps = false;
        for value in shown.iter_mut().take(last + 1) {
            // A collection is one object, whose text shows what is in it by then.
            let is_live = acts && self.names_collection(value);
            if !is_live && self.tells(value, &assigned) {
                **value = self.kept_in_turn(value, None, ran);
                keeps = true;
            }
        }
        keeps.then_some(ordered)
    }

    /// The last value of a text that has to be there before the first is `shown`:
    /// it may change one ahead of it, or, when the text of one `acts`, read what
    /// that changes.
    fn last_ahead(&self, shown: &[&mut DartExpr], acts: bool) -> Option<usize> {
        let changing = shown.iter().rposition(|value| self.changes_shared(value));
        let reading = shown.iter().rposition(|value| self.reads_shared(value));
        let last = changing.max(reading.filter(|_| acts))?;
        let mut earlier = shown.iter().take(last);
        earlier.any(|value| self.shows_state(value)).then_some(last)
    }

    /// Whether the text of `expr` may change while the value stays the same: it
    /// is an object, or a collection of objects.
    fn shows_state(&self, expr: &DartExpr) -> bool {
        let ty = self.expression_type_hint(expr);
        ty.is_some_and(|ty| self.holds_state(&ty))
    }

    fn holds_state(&self, ty: &DartType) -> bool {
        let DartType::Named { name, args, .. } = ty.non_nullable() else {
            return false;
        };
        let is_object = |project: &super::hierarchy::ProjectIndex| {
            project.classes.contains_key(name) && !project.enum_members.contains_key(name)
        };
        self.project.is_some_and(is_object) || args.iter().any(|arg| self.holds_state(arg))
    }

    /// Whether `expr` calls code, throws, or assigns anything but a plain local.
    pub(super) fn changes_shared(&self, expr: &DartExpr) -> bool {
        let own = match expr {
            DartExpr::Throw(_) => true,
            DartExpr::Assign { target, .. } => {
                !matches!(target.as_ref(), DartExpr::Ident(name) if self.assigns_here(name))
            }
            _ => false,
        };
        let children = direct_children(expr);
        own || self.calls(expr) || children.into_iter().any(|child| self.changes_shared(child))
    }

    /// Whether `expr` reads what a call can change: anything but a plain local.
    pub(super) fn reads_shared(&self, expr: &DartExpr) -> bool {
        match expr {
            DartExpr::Ident(name) => {
                name != "super"
                    && !self.bindings.contains_key(name)
                    && (self.is_local(name) || self.expression_type_hint(expr).is_some())
            }
            DartExpr::Field { .. } | DartExpr::Index { .. } => true,
            _ => direct_children(expr)
                .into_iter()
                .any(|child| self.reads_shared(child)),
        }
    }
}

impl Lowerer<'_> {
    /// `expr` with what changes a collection it names bound ahead of it.
    /// A collection is one object wherever it is named, so
    /// `'$xs ${xs.removeLast()}'` shows what the removal leaves
    /// ([FLAVOR-DART-COLLECTION-WRITES]). `None` when nothing in `expr` does.
    fn names_last(&mut self, expr: &DartExpr, ran: &mut Vec<Stmt>) -> Option<DartExpr> {
        let children = direct_children(expr);
        let mut named = children.iter().map(|child| match child {
            DartExpr::Field { target, .. } if !self.names_collection(child) => target.as_ref(),
            _ => child,
        });
        let both = named.any(|child| self.names_collection(child))
            && children.iter().any(|child| self.may_change(child));
        both.then_some(())?;
        let copied = spreads(expr);
        let mut ordered = expr.clone();
        let mut operands = operands_mut(&mut ordered);
        let changed = |at: usize| {
            if copied.contains(&at) {
                return None;
            }
            let (before, later) = operands.split_at(at + 1);
            let name = before.last()?;
            later
                .iter()
                .rposition(|later| self.changes(later, name))
                .map(|after| at + 1 + after)
        };
        let changed: Vec<_> = (0..operands.len()).map(changed).collect();
        let last = changed.iter().flatten().max()?;
        for (operand, changed) in operands.iter_mut().zip(&changed).take(last + 1) {
            let value = matches!(operand, DartExpr::Int(_) | DartExpr::Str(_));
            if value || changed.is_some() {
                continue;
            }
            **operand = self.kept_in_turn(operand, None, ran);
        }
        Some(ordered)
    }

    /// Whether `expr` only names a collection.
    fn names_collection(&self, expr: &DartExpr) -> bool {
        let ty = names_of(expr).and_then(|_| self.expression_type_hint(expr));
        ty.is_some_and(|ty| Kind::of(ty.non_nullable()).is_some())
    }

    /// Whether running `later` changes the collection `name` names.
    fn changes(&self, later: &DartExpr, name: &DartExpr) -> bool {
        self.names_collection(name)
            && (writes_in_place(later, name) || (self.is_shared(name) && self.may_change(later)))
    }

    /// Whether code elsewhere can change what `name` names, and never give the
    /// name another collection: a local a closure writes, a top-level variable
    /// or a field.
    fn is_shared(&self, name: &DartExpr) -> bool {
        let aliases = self.project.map(|project| &project.aliases);
        let rebinds = |name: &str| aliases.is_none_or(|aliases| aliases.rebinds(name));
        let names = names_of(name).unwrap_or_default();
        if names.iter().any(|name| rebinds(name)) {
            return false;
        }
        if let DartExpr::Field { field, .. } = name {
            return aliases.is_some_and(|aliases| aliases.grows(field));
        }
        let Some(name) = named(name) else {
            return false;
        };
        if self.is_local(name) {
            return self.local_cell(name).is_some();
        }
        let field = self
            .class_scope
            .is_some_and(|class| class.fields.iter().any(|field| field.name == name));
        field
            || self.project.is_some_and(|project| {
                project.top_var_types.contains_key(name)
                    && !project.top_fn_returns.contains_key(name)
            })
    }

    /// Whether running `expr` may change a collection: it writes one, or runs
    /// code of the program.
    fn may_change(&self, expr: &DartExpr) -> bool {
        let children = direct_children(expr);
        let inside = || children.iter().any(|child| self.may_change(child));
        match expr {
            DartExpr::Assign { .. } => true,
            DartExpr::Call { callee, args, .. } => {
                let core = match callee.as_ref() {
                    DartExpr::Field { target, .. } => self
                        .expression_type_hint(target)
                        .is_some_and(|ty| is_core_value(ty.non_nullable())),
                    _ => false,
                };
                let given_code = |arg: &DartArg| matches!(arg.value, DartExpr::Lambda { .. });
                let own = !core && self.calls(expr) || self.implies_acts(expr);
                own || written_by(expr).is_some() || args.iter().any(given_code) || inside()
            }
            _ => written_by(expr).is_some() || self.implies_acts(expr) || inside(),
        }
    }
}

/// Whether `expr` names one of `names`.
fn names_one(expr: &DartExpr, names: &BTreeSet<String>) -> bool {
    let stmt = [DartStmt::Expr(expr.clone(), Position::default())];
    let mut names = names.iter();
    names.any(|name| super::static_cells::mentions(&stmt, name))
}

/// Whether `ty` is one of Dart's own value types, whose methods run no code of
/// the program but what they are given.
pub(super) fn is_core_value(ty: &DartType) -> bool {
    let named = |name: &str| matches!(name, "String" | "int" | "double" | "num" | "bool");
    Kind::of(ty).is_some() || matches!(ty, DartType::Named { name, .. } if named(name))
}

/// The names in `expr`, when all it does is name a variable, or a field of
/// one, that this file's rules read last.
pub(super) fn names_of(expr: &DartExpr) -> Option<Vec<&str>> {
    match expr {
        DartExpr::Ident(name) => (!name.starts_with("__dart#")).then(|| vec![name.as_str()]),
        DartExpr::Field { target, field } => named(target).map(|of| vec![of, field.as_str()]),
        _ => None,
    }
}

/// Whether two names of a variable or a field are the same one.
fn same_place(one: &DartExpr, other: &DartExpr) -> bool {
    match (one, other) {
        (DartExpr::Ident(one), DartExpr::Ident(other)) => one == other,
        (
            DartExpr::Field { target, field },
            DartExpr::Field {
                target: owner,
                field: name,
            },
        ) => field == name && same_place(target, owner),
        _ => false,
    }
}

/// Whether `expr` changes the collection `place` in place.
pub(super) fn writes_in_place(expr: &DartExpr, place: &DartExpr) -> bool {
    let assigned = match expr {
        DartExpr::Assign { target, .. } => written_inside(target),
        _ => written_by(expr),
    };
    let children = direct_children(expr);
    let mut written = assigned.into_iter().flat_map(written_places);
    written.any(|written| same_place(written, place))
        || children
            .into_iter()
            .any(|child| writes_in_place(child, place))
}

/// The operands of `expr` that always run, in the order they do.
pub(super) fn operands_mut(expr: &mut DartExpr) -> Vec<&mut DartExpr> {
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
        DartExpr::Map(entries, ..) => entries
            .iter_mut()
            .flat_map(|(key, value)| [key, value])
            .collect(),
        DartExpr::Interpolated(parts) => parts.iter_mut().filter_map(shown_mut).collect(),
        _ => Vec::new(),
    }
}

/// Which of the operands of `expr` are copied into it: `...xs` reads `xs` when
/// the list gets to it, and never again.
fn spreads(expr: &DartExpr) -> Vec<usize> {
    let DartExpr::List(items, ..) = expr else {
        return Vec::new();
    };
    let spread = |item: &DartExpr| matches!(item, DartExpr::Spread { .. });
    let there = items
        .iter()
        .filter(|item| spread(item) || !is_control(item));
    let there = there.enumerate().filter(|(_, item)| spread(item));
    there.map(|(at, _)| at).collect()
}

/// The value of a list item that is always there.
fn element_mut(item: &mut DartExpr) -> Option<&mut DartExpr> {
    match item {
        DartExpr::Spread { value, .. } => Some(value),
        item if is_control(item) => None,
        item => Some(item),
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
        | DartExpr::Lambda { pos, .. }
        | DartExpr::SwitchExpr { pos, .. } => *pos,
        DartExpr::List(_, at, _) => at.pos,
        _ => direct_children(expr)
            .into_iter()
            .map(position_of)
            .find(|pos| *pos != Position::default())
            .unwrap_or_default(),
    }
}
