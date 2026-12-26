//! [FLAVOR-DART-COLLECTION-WRITES] A `List`, `Set` or `Map` is a value in
//! Osprey, so an in-place Dart write puts a new collection where the old one
//! was: `xs.add(e)` is `xs = [...xs, e]`, and `grid[0].sort()` writes `grid`
//! too. The place written can be a local, a top-level variable, a field, or an
//! element of a collection in one. A method that answers (`xs.removeLast()`)
//! answers from the collection before the write. A write no variable would show
//! is refused, never dropped.
use super::ast::{DartArg, DartExpr, DartStmt, DartType};
use super::collection_ops::{is_mutator, Held, Kind};
use super::lower::Lowerer;
use osprey_ast::{Expr, Position, Stmt};

/// The assignments to a list's own members, as the methods they are.
pub(super) const MEMBERS: [(&str, &str); 3] = [
    ("length", "length="),
    ("first", "first="),
    ("last", "last="),
];

/// A call of an in-place method, or an assignment inside a collection.
pub(super) struct Write<'e> {
    pub(super) place: &'e DartExpr,
    pub(super) method: &'e str,
    pub(super) args: &'e [DartArg],
    pub(super) ty: DartType,
    pub(super) kind: Kind,
    pub(super) pos: Position,
}

/// The variable a write inside `place` changes, as it is read there: `xs` for
/// `xs[0]`, `this.xs` for `this.xs[0]![k]`.
pub(super) fn written_base(place: &DartExpr) -> &DartExpr {
    match place {
        DartExpr::Index { target, .. }
        | DartExpr::NullCheck(target, _)
        | DartExpr::Assign { target, .. } => written_base(target),
        DartExpr::Call { callee, .. } => match callee.as_ref() {
            DartExpr::Field { target, field } if field == "putIfAbsent" => written_base(target),
            _ => place,
        },
        _ => place,
    }
}

/// Every place a write inside `place` may change: [`written_base`], and past
/// `rows.last` or `rows.first` the list it is read from. Where `rows` is no
/// collection, those are fields of its own and only the first place counts.
pub(super) fn written_places(place: &DartExpr) -> impl Iterator<Item = &DartExpr> {
    std::iter::successors(Some(written_base(place)), |place| match place {
        DartExpr::Field { target, field } if matches!(field.as_str(), "first" | "last") => {
            Some(written_base(target))
        }
        _ => None,
    })
}

/// What `expr` itself writes in place, by calling a method, in a cascade or
/// after `?.`.
pub(super) fn written_by(expr: &DartExpr) -> Option<&DartExpr> {
    match expr {
        DartExpr::Call { callee, .. } => match callee.as_ref() {
            DartExpr::Field { target, field } if is_mutator(field) => Some(written_base(target)),
            _ => None,
        },
        DartExpr::Cascade {
            target, section, ..
        } => {
            let mut receiver = target.as_ref();
            while let DartExpr::Cascade { target, .. } = receiver {
                receiver = target;
            }
            writes_receiver(section).then(|| written_base(receiver))
        }
        DartExpr::NullAware {
            target,
            binder,
            rest,
        } => {
            let mut places = written_places(written_by(rest)?).filter_map(named);
            places
                .any(|name| name == binder)
                .then(|| written_base(target))
        }
        _ => None,
    }
}

/// Whether the cascade `section` writes the receiver itself in place.
pub(super) fn writes_receiver(section: &DartExpr) -> bool {
    let own = match section {
        DartExpr::Assign { target, .. } => written_inside(target),
        section => written_by(section),
    };
    matches!(own, Some(DartExpr::CascadeReceiver(_)))
}

/// What the assignment `target = value` writes in place.
pub(super) fn written_inside(target: &DartExpr) -> Option<&DartExpr> {
    match target {
        DartExpr::Index { target, .. } => Some(written_base(target)),
        DartExpr::Field { target, field } if MEMBERS.iter().any(|(name, _)| name == field) => {
            Some(written_base(target))
        }
        _ => None,
    }
}

/// Where the call that ends the chain `rest` is.
fn last_call(rest: &DartExpr) -> Option<Position> {
    match rest {
        DartExpr::NullAware { rest, .. } => last_call(rest),
        DartExpr::Call { pos, .. } => Some(*pos),
        _ => None,
    }
}

/// What `xs?.add(v)` does where `target` is its `xs` and is there.
fn written_there(expr: &DartExpr, target: DartExpr) -> Option<(DartExpr, Position)> {
    let DartExpr::NullAware { binder, rest, .. } = expr else {
        return None;
    };
    let pos = last_call(rest)?;
    let there = DartExpr::NullCheck(Box::new(target), pos);
    Some((received(rest.as_ref().clone(), binder, there)?, pos))
}

/// `chain` with `receiver` where it starts from `binder`.
fn received(mut chain: DartExpr, binder: &str, receiver: DartExpr) -> Option<DartExpr> {
    let mut start = &mut chain;
    while let DartExpr::Field { target, .. }
    | DartExpr::Index { target, .. }
    | DartExpr::NullAware { target, .. }
    | DartExpr::NullCheck(target, _)
    | DartExpr::Call { callee: target, .. } = start
    {
        start = target;
    }
    let own = matches!(start, DartExpr::Ident(name) if name == binder);
    own.then(|| *start = receiver)?;
    Some(chain)
}

/// The name of the variable `place` is.
pub(super) fn named(place: &DartExpr) -> Option<&str> {
    match place {
        DartExpr::Ident(name) => Some(name),
        _ => None,
    }
}

impl Lowerer<'_> {
    /// `expr` as an in-place write of a collection, when it is one.
    pub(super) fn as_write<'e>(&self, expr: &'e DartExpr) -> Option<Write<'e>> {
        let DartExpr::Call {
            callee, args, pos, ..
        } = expr
        else {
            return None;
        };
        let DartExpr::Field { target, field } = callee.as_ref() else {
            return None;
        };
        let ty = self.expression_type_hint(target)?;
        let kind = Kind::of(&ty).filter(|kind| kind.has(field))?;
        Some(Write {
            place: target,
            method: field,
            args,
            ty: ty.non_nullable().clone(),
            kind,
            pos: *pos,
        })
    }

    /// `expr` as a statement, when it writes a collection in place.
    pub(super) fn collection_write_stmt(
        &mut self,
        expr: &DartExpr,
        pos: Position,
        out: &mut Vec<Stmt>,
    ) -> bool {
        if let Some((present, write)) = self.guarded_write(expr, out) {
            let guarded = DartStmt::If {
                cond: present,
                then_branch: vec![DartStmt::Expr(write, pos)],
                else_branch: None,
                pos,
            };
            self.lower_into(&guarded, out);
            return true;
        }
        let Some(mut write) = self.as_write(expr) else {
            return false;
        };
        if self.refuse_unseen(write.pos).is_some() {
            return true;
        }
        // A mistake in an argument is one in the statement.
        write.pos = pos;
        self.in_order(out, |this, out| {
            if !this.put_if_absent(&write, out) {
                let _answer = this.write_in_place(&write, false, out);
            }
        });
        true
    }

    /// Refuses `target.method(…)` when the method writes a collection in place
    /// and nothing says what `target` is.
    pub(super) fn refuse_unknown_write(
        &mut self,
        target: &DartExpr,
        method: &str,
        pos: Position,
    ) -> Option<Expr> {
        is_mutator(method).then_some(())?;
        let subject = named(target).map_or_else(String::new, |name| format!("`{name}`, "));
        let construct = format!("`{method}` on {subject}a value whose type is not written");
        Some(self.unlowered(&construct, pos))
    }

    /// `xs?.add(v)` as whether `xs` is there and `xs!.add(v)`, also for a write
    /// further along: `rows?.last.add(v)`, `box?.xs?.add(v)`. What `xs` runs,
    /// as in `m[i++]?.add(v)`, goes in `out`.
    fn guarded_write(
        &mut self,
        expr: &DartExpr,
        out: &mut Vec<Stmt>,
    ) -> Option<(DartExpr, DartExpr)> {
        let (target, _, pos) = self.write_if_there(expr)?;
        let target = if self.runs(target) {
            self.in_order(out, |this, out| this.steady(target, &[expr], pos, out))
        } else {
            target.clone()
        };
        let present = DartExpr::Binary {
            op: "!=".to_owned(),
            left: Box::new(target.clone()),
            right: Box::new(DartExpr::Null),
            pos,
        };
        Some((present, written_there(expr, target)?.0))
    }

    /// The `xs` of `xs?.add(v)`, and the write once it is there.
    fn write_if_there<'e>(&self, expr: &'e DartExpr) -> Option<(&'e DartExpr, DartExpr, Position)> {
        let DartExpr::NullAware { target, .. } = expr else {
            return None;
        };
        let (write, pos) = written_there(expr, target.as_ref().clone())?;
        let writes = self.as_write(&write).is_some() || self.write_if_there(&write).is_some();
        writes.then_some((target, write, pos))
    }

    /// `xs?.removeLast()` as `xs != null ? xs!.removeLast() : null`.
    pub(super) fn guarded_write_value(&mut self, expr: &DartExpr) -> Option<Expr> {
        let mut ran = Vec::new();
        let (present, write) = self.guarded_write(expr, &mut ran)?;
        let answer = DartExpr::Ternary {
            cond: Box::new(present),
            then_expr: Box::new(write),
            else_expr: Box::new(DartExpr::Null),
        };
        let (_, _, pos) = self.write_if_there(expr)?;
        if self.assigns_one_of([expr]) {
            ran.drain(..).for_each(|stmt| self.run_first(stmt));
        }
        let answer = self.lower_expr(&answer);
        Some(super::lower_expr::finish_block(ran, Some(answer), pos))
    }

    /// `target.method(args)` as a value, when it writes a collection in place.
    /// A plain local is written ahead of the statement around it.
    pub(super) fn collection_write_value(&mut self, expr: &DartExpr) -> Option<Expr> {
        let write = self.as_write(expr)?;
        let mut ran = Vec::new();
        let answer = self.in_order(&mut ran, |this, out| this.write_in_place(&write, true, out));
        Some(self.after_statements(expr, ran, answer, write.pos))
    }

    /// `answer` once `ran` has made the writes of `expr`: ahead of the
    /// statement when one of them binds a local anew.
    pub(super) fn after_statements(
        &mut self,
        expr: &DartExpr,
        ran: Vec<Stmt>,
        answer: Expr,
        pos: Position,
    ) -> Expr {
        if self.assigns_one_of([expr]) {
            for stmt in ran {
                self.run_first(stmt);
            }
            return answer;
        }
        Expr::Block {
            statements: ran,
            value: Some(Box::new(answer)),
            position: Some(pos),
        }
    }

    /// `target = value` inside a collection no plainer lowering writes: an
    /// element of a nested one, or the `length`, `first` or `last` of a list.
    pub(super) fn collection_assign_stmt(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        pos: Position,
        out: &mut Vec<Stmt>,
    ) -> bool {
        let (place, method, index) = match target {
            DartExpr::Index { target, index, .. } => (target, "[]=", Some(index)),
            DartExpr::Field { target, field } => {
                let Some((_, method)) = MEMBERS.iter().find(|(name, _)| name == field) else {
                    return false;
                };
                (target, *method, None)
            }
            _ => return false,
        };
        let Some(ty) = self.expression_type_hint(place) else {
            return false;
        };
        let ty = ty.non_nullable().clone();
        let Some(kind) = Kind::of(&ty).filter(|kind| kind.has(method)) else {
            return false;
        };
        let later: Vec<_> = index.into_iter().map(Box::as_ref).chain([value]).collect();
        let fixed = self.in_order(out, |this, out| this.steady(place, &later, pos, out));
        let index = index.map(|index| self.settled(index, [value], None, (pos, &mut *out)));
        let slot = match &index {
            Some(index) => DartExpr::Index {
                target: Box::new(fixed.clone()),
                index: Box::new(index.clone()),
                pos,
            },
            None => target.clone(),
        };
        if op == Some("??") {
            self.assign_absent(slot, value, pos, out);
            return true;
        }
        let value = match op {
            Some(op) => DartExpr::Binary {
                op: op.to_owned(),
                left: Box::new(DartExpr::NullCheck(Box::new(slot), pos)),
                right: Box::new(value.clone()),
                pos,
            },
            None => value.clone(),
        };
        let args: Vec<DartArg> = index
            .into_iter()
            .chain([value])
            .map(|value| DartArg { name: None, value })
            .collect();
        let write = Write {
            place: &fixed,
            method,
            args: &args,
            ty,
            kind,
            pos,
        };
        let _answer = self.in_order(out, |this, out| this.write_in_place(&write, false, out));
        true
    }

    /// `slot ??= value` as `if (slot == null) slot = value`.
    fn assign_absent(
        &mut self,
        slot: DartExpr,
        value: &DartExpr,
        pos: Position,
        out: &mut Vec<Stmt>,
    ) {
        let absent = DartStmt::If {
            cond: DartExpr::Binary {
                op: "==".to_owned(),
                left: Box::new(slot.clone()),
                right: Box::new(DartExpr::Null),
                pos,
            },
            then_branch: vec![DartStmt::MemberAssign {
                target: slot,
                op: None,
                value: value.clone(),
                pos,
            }],
            else_branch: None,
            pos,
        };
        self.lower_into(&absent, out);
    }

    /// `run` in `out`, whose reads and writes of a plain local happen in the
    /// order it makes them, whatever the statement around it assigns.
    pub(super) fn in_order<T>(
        &mut self,
        out: &mut Vec<Stmt>,
        run: impl FnOnce(&mut Self, &mut Vec<Stmt>) -> T,
    ) -> T {
        let outer = self.open_header([]);
        let done = run(self, out);
        out.extend(self.close_pending(outer));
        done
    }

    /// Runs `write` in `out` and answers what the call does: the place's parts
    /// first, then the arguments, then the collection as it is by then.
    pub(super) fn write_in_place(
        &mut self,
        write: &Write<'_>,
        wanted: bool,
        out: &mut Vec<Stmt>,
    ) -> Expr {
        if let Some(refused) = self.refuse_unseen(write.pos) {
            return refused;
        }
        let clean = self.errors.len();
        let later: Vec<_> = write.args.iter().map(|arg| &arg.value).collect();
        let place = self.steady(write.place, &later, write.pos, out);
        let args = self.steady_arguments(write, out);
        let (method, args, made) = self.made_first(write, &place, args, out);
        let name = self.bound(&place, &write.ty, write.pos, out);
        let held = Held {
            kind: write.kind,
            name: &name,
            ty: &write.ty,
            pos: self.next_synth_pos(write.pos),
        };
        let Some(after) = self.after_write(&held, method, &args) else {
            self.errors.truncate(clean);
            let construct = format!("`{}` on this `{}`", write.method, write.kind.name());
            return self.unlowered(&construct, write.pos);
        };
        let after = self.bind(after, &write.ty, write.pos, out);
        self.store(&place, &after, write.pos, out);
        let answer = match made {
            None if wanted => self.answer_of_write(&held, method, &args),
            made => made,
        };
        answer.map_or_else(super::lower_expr::unit_expr, |answer| {
            self.lower_expr(&answer)
        })
    }

    /// Finds what `file` does that another name for a collection would miss.
    pub(super) fn find_unseen(&mut self, file: &super::ast::DartFile) {
        let Some(project) = self.project else {
            return;
        };
        self.unseen = project.aliases.refused(file);
        for ((line, column), message) in std::mem::take(&mut self.unseen.always) {
            drop(self.refuse(&message, Position { line, column }));
        }
    }

    /// Refuses the write at `pos` when another name for the collection would
    /// miss it ([FLAVOR-DART-COLLECTION-ALIASES]).
    pub(super) fn refuse_unseen(&mut self, pos: Position) -> Option<Expr> {
        let message = self.unseen.changes.get(&(pos.line, pos.column))?.clone();
        Some(self.refuse(&message, pos))
    }

    /// Refuses the call at `pos` when it gives a collection to a function that
    /// changes it, and `callee` is not a method of a collection.
    pub(super) fn refuse_unseen_call(&mut self, callee: &DartExpr, pos: Position) -> Option<Expr> {
        let message = self.unseen.calls.get(&(pos.line, pos.column))?.clone();
        if let DartExpr::Field { target, field } = callee
            && let Some(ty) = self.expression_type_hint(target)
            && Kind::of(&ty).is_some_and(|kind| kind.has(field))
        {
            return None;
        }
        Some(self.refuse(&message, pos))
    }
}

/// The function literal `value` with the types its collection gives the
/// parameters it leaves untyped.
pub(super) fn with_parameter_types(value: &DartExpr, given: &[DartType]) -> DartExpr {
    let mut typed = value.clone();
    if let DartExpr::Lambda { params, .. } = &mut typed {
        for (param, ty) in params.iter_mut().zip(given) {
            let _ty = param.ty.get_or_insert_with(|| ty.clone());
        }
    }
    typed
}
