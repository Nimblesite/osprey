//! [FLAVOR-DART-COLLECTION-WRITES] A `List`, `Set` or `Map` is a value in
//! Osprey, so an in-place Dart write puts a new collection where the old one
//! was: `xs.add(e)` is `xs = [...xs, e]`, and `grid[0].sort()` writes `grid`
//! too. The place written can be a local, a top-level variable, a field, or an
//! element of a collection in one. A method that answers (`xs.removeLast()`)
//! answers from the collection before the write. A write no variable would show
//! is refused, never dropped.
use super::ast::{DartArg, DartExpr, DartFnBody, DartStmt, DartType};
use super::built::{call, method_call};
use super::collection_ops::{element_of, is_mutator, Held, Kind};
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

/// What `expr` itself writes in place, by calling a method or in a cascade.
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

/// The name of the variable `place` is.
pub(super) fn named(place: &DartExpr) -> Option<&str> {
    match place {
        DartExpr::Ident(name) => Some(name),
        _ => None,
    }
}

impl Lowerer<'_> {
    /// `expr` as an in-place write of a collection, when it is one.
    fn as_write<'e>(&self, expr: &'e DartExpr) -> Option<Write<'e>> {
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
        if let Some(guarded) = self.guarded_write(expr, pos) {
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
        let _answer = self.in_order(|this| this.write_in_place(&write, false, out));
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

    /// `xs?.add(v)` as `if (xs != null) xs!.add(v)`.
    fn guarded_write(&self, expr: &DartExpr, pos: Position) -> Option<DartStmt> {
        let DartExpr::NullAware {
            target,
            binder,
            rest,
        } = expr
        else {
            return None;
        };
        let base = written_by(rest).and_then(named)?;
        let DartExpr::Call {
            callee,
            type_args,
            args,
            pos: at,
        } = rest.as_ref()
        else {
            return None;
        };
        let DartExpr::Field { field, .. } = callee.as_ref() else {
            return None;
        };
        let ty = self.expression_type_hint(target)?;
        (base == binder && Kind::of(&ty)?.has(field)).then_some(())?;
        let present = DartExpr::Field {
            target: Box::new(DartExpr::NullCheck(target.clone(), pos)),
            field: field.clone(),
        };
        let write = DartExpr::Call {
            callee: Box::new(present),
            type_args: type_args.clone(),
            args: args.clone(),
            pos: *at,
        };
        Some(DartStmt::If {
            cond: DartExpr::Binary {
                op: "!=".to_owned(),
                left: target.clone(),
                right: Box::new(DartExpr::Null),
                pos,
            },
            then_branch: vec![DartStmt::Expr(write, pos)],
            else_branch: None,
            pos,
        })
    }

    /// `target.method(args)` as a value, when it writes a collection in place.
    /// A plain local is written ahead of the statement around it.
    pub(super) fn collection_write_value(&mut self, expr: &DartExpr) -> Option<Expr> {
        let write = self.as_write(expr)?;
        let mut ran = Vec::new();
        let answer = self.in_order(|this| this.write_in_place(&write, true, &mut ran));
        Some(self.after_statements(write.place, ran, answer, write.pos))
    }

    /// `answer` once `ran` has written `place`.
    pub(super) fn after_statements(
        &mut self,
        place: &DartExpr,
        ran: Vec<Stmt>,
        answer: Expr,
        pos: Position,
    ) -> Expr {
        if named(written_base(place)).is_some_and(|name| self.assigns_here(name)) {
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
        let fixed = self.in_order(|this| this.steady(place, pos, out));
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
        let _answer = self.in_order(|this| this.write_in_place(&write, false, out));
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

    /// `run`, whose reads and writes of a plain local happen in the order it
    /// makes them, whatever the statement around it assigns.
    pub(super) fn in_order<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.open_header([]);
        let done = run(self);
        self.pending = outer;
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
        let place = self.steady(write.place, write.pos, out);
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
        self.unseen = super::alias_writers::refused(file, project);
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

    /// The arguments of `write`, each one a name or a literal that reads the
    /// same after the ones behind it ran.
    fn steady_arguments(&mut self, write: &Write<'_>, out: &mut Vec<Stmt>) -> Vec<DartExpr> {
        let mut steady = Vec::with_capacity(write.args.len());
        for (i, DartArg { value, .. }) in write.args.iter().enumerate() {
            let later = write.args.iter().skip(i + 1).map(|arg| &arg.value);
            let ty = write.kind.argument_type(write.method, i, &write.ty);
            let given = write.kind.callback_types(write.method, i, &write.ty);
            let value = with_parameter_types(value, &given);
            steady.push(self.settled(&value, later, ty, (write.pos, &mut *out)));
        }
        steady
    }

    /// `m.putIfAbsent(k, make)` and `m.update(k, f)` as `m[k] = value`, with
    /// that value, which the call answers. `make` may read or write `m`, so it
    /// runs before `m` is read to be written.
    fn made_first<'w>(
        &mut self,
        write: &Write<'w>,
        place: &DartExpr,
        args: Vec<DartExpr>,
        out: &mut Vec<Stmt>,
    ) -> (&'w str, Vec<DartExpr>, Option<DartExpr>) {
        let (key, there, absent) = match (write.kind, write.method, args.as_slice()) {
            (Kind::Map, "putIfAbsent", [key, make]) => (key, None, Some(make)),
            (Kind::Map, "update", [key, change, absent @ ..]) => {
                (key, Some(change), absent.first())
            }
            _ => return (write.method, args, None),
        };
        let old = element_at(place, key, &write.ty, write.pos);
        let made = DartExpr::Ternary {
            cond: Box::new(method_call(place.clone(), "containsKey", vec![key.clone()])),
            then_expr: Box::new(match there {
                Some(change) => called(change, vec![old]),
                None => old,
            }),
            else_expr: Box::new(absent.map_or_else(no_such_key, |make| called(make, Vec::new()))),
        };
        let element = element_of(&write.ty).cloned();
        let made = self.kept(&made, element, write.pos, out);
        ("[]=", vec![key.clone(), made.clone()], Some(made))
    }
}

/// `m[key]` for a key `m`, of type `ty`, has.
pub(super) fn element_at(map: &DartExpr, key: &DartExpr, ty: &DartType, pos: Position) -> DartExpr {
    let read = DartExpr::Index {
        target: Box::new(map.clone()),
        index: Box::new(key.clone()),
        pos,
    };
    match element_of(ty) {
        Some(DartType::Nullable(_)) => read,
        _ => DartExpr::NullCheck(Box::new(read), pos),
    }
}

/// `make(args)`; the body itself of a literal that takes nothing.
fn called(make: &DartExpr, args: Vec<DartExpr>) -> DartExpr {
    match make {
        DartExpr::Lambda { params, body, .. } if params.is_empty() => match body.as_ref() {
            DartFnBody::Expr(value) => value.clone(),
            DartFnBody::Block(..) => call(make.clone(), args),
        },
        _ => call(make.clone(), args),
    }
}

/// What `m.update(k, f)` throws for a key `m` lacks.
fn no_such_key() -> DartExpr {
    let message = "Invalid argument (key): Key not in map.";
    DartExpr::Throw(Box::new(DartExpr::Str(message.to_owned())))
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
