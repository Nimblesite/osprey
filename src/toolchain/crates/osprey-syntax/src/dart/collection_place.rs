//! Where an in-place write goes ([FLAVOR-DART-COLLECTION-WRITES]): the place
//! `grid[i++]` names once, read before the write and given a new collection
//! after it, and the cascade that writes one more than once.
use super::ast::{DartArg, DartExpr, DartType};
use super::built::ident;
use super::collection_made::element_at;
use super::collection_ops::{Held, Kind};
use super::collection_writes::{Write, named, writes_receiver, written_places};
use super::lower::Lowerer;
use super::lower_forms::let_stmt;
use super::parser_stmt::expr_stmt;
use osprey_ast::{Expr, Position, Stmt};

impl Lowerer<'_> {
    /// `place` over names, so that reading and writing it runs its indexes and
    /// calls once. `later` is what runs behind it, which may assign a local it
    /// is indexed by.
    pub(super) fn steady(
        &mut self,
        place: &DartExpr,
        later: &[&DartExpr],
        pos: Position,
        out: &mut Vec<Stmt>,
    ) -> DartExpr {
        match place {
            DartExpr::NullCheck(inner, at) => {
                DartExpr::NullCheck(Box::new(self.steady(inner, later, pos, out)), *at)
            }
            DartExpr::Index { target, index, pos } => {
                let behind = [&[index.as_ref()], later].concat();
                let target = self.steady(target, &behind, *pos, out);
                let later = later.iter().copied();
                DartExpr::Index {
                    target: Box::new(target),
                    index: Box::new(self.settled(index, later, None, (*pos, &mut *out))),
                    pos: *pos,
                }
            }
            // `rows[f()].last`, a place of the list that is in `rows`.
            DartExpr::Field { target, field } if self.is_list_end(target, field) => {
                DartExpr::Field {
                    target: Box::new(self.steady(target, later, pos, out)),
                    field: field.clone(),
                }
            }
            DartExpr::Field { target, field } if self.runs(target) => DartExpr::Field {
                target: Box::new(self.evaluated(target, None, pos, out)),
                field: field.clone(),
            },
            // `(m[k] ??= []).add(v)`.
            DartExpr::Assign {
                target,
                op: Some(op),
                value,
                ..
            } if op == "??" => {
                let later = [&[value.as_ref()], later].concat();
                let target = self.steady(target, &later, pos, out);
                let filled = DartExpr::Assign {
                    target: Box::new(target.clone()),
                    op: Some(op.clone()),
                    value: value.clone(),
                    postfix: false,
                    pos,
                };
                self.lower_into(&expr_stmt(filled, pos), out);
                DartExpr::NullCheck(Box::new(target), pos)
            }
            // `m.putIfAbsent(k, () => []).add(v)`.
            DartExpr::Call { callee, args, .. } => self
                .steady_absent(callee, args, later, (pos, &mut *out))
                .unwrap_or_else(|| place.clone()),
            _ => place.clone(),
        }
    }

    /// Whether `target.field` is the first or the last element of a list.
    fn is_list_end(&self, target: &DartExpr, field: &str) -> bool {
        let held = self.expression_type_hint(target);
        matches!(field, "first" | "last") && held.is_some_and(|ty| Kind::of(&ty).is_some())
    }

    fn steady_absent(
        &mut self,
        callee: &DartExpr,
        args: &[DartArg],
        later: &[&DartExpr],
        (pos, out): (Position, &mut Vec<Stmt>),
    ) -> Option<DartExpr> {
        let (DartExpr::Field { target, field }, [key, make]) = (callee, args) else {
            return None;
        };
        let ty = self.expression_type_hint(target)?.non_nullable().clone();
        (field == "putIfAbsent" && Kind::of(&ty) == Some(Kind::Map)).then_some(())?;
        let behind = [&[&key.value, &make.value], later].concat();
        let map = self.steady(target, &behind, pos, out);
        let later = later.iter().copied();
        let key = self.settled(&key.value, later, None, (pos, &mut *out));
        let slot = element_at(&map, &key, &ty, pos);
        let args = [key, make.value.clone()].map(|value| DartArg { name: None, value });
        let write = Write {
            place: &map,
            method: "putIfAbsent",
            args: &args,
            ty,
            kind: Kind::Map,
            pos,
        };
        let _made = self.write_in_place(&write, false, out);
        Some(slot)
    }

    /// The collection in `place`, of type `ty`, under a name of its own.
    pub(super) fn bound(
        &mut self,
        place: &DartExpr,
        ty: &DartType,
        pos: Position,
        out: &mut Vec<Stmt>,
    ) -> String {
        let nullable = matches!(
            self.expression_type_hint(place),
            Some(DartType::Nullable(_))
        );
        let present = if nullable {
            &DartExpr::NullCheck(Box::new(place.clone()), pos)
        } else {
            place
        };
        let value = self.lower_expr(present);
        self.bind(value, ty, pos, out)
    }

    /// `value`, of type `ty`, under a name of its own.
    pub(super) fn bind(
        &mut self,
        value: Expr,
        ty: &DartType,
        pos: Position,
        out: &mut Vec<Stmt>,
    ) -> String {
        let site = self.next_synth_pos(pos);
        let name = format!("__dart#held_{}", self.synth_seq);
        self.first_into(out);
        out.push(let_stmt(&name, value, Some(site)));
        drop(self.bindings.insert(name.clone(), Some(ty.clone())));
        name
    }

    /// Puts the collection named `after` in `place`.
    pub(super) fn store(
        &mut self,
        place: &DartExpr,
        after: &str,
        pos: Position,
        out: &mut Vec<Stmt>,
    ) {
        match place {
            DartExpr::NullCheck(inner, _) => self.store(inner, after, pos, out),
            DartExpr::Index { target, index, .. } => {
                let holder = self.expression_type_hint(target);
                let holder = holder.map(|ty| ty.non_nullable().clone());
                let kind = holder.as_ref().and_then(Kind::of);
                let (Some(ty), Some(kind)) = (holder, kind) else {
                    return self.assign_place(place, after, pos, out);
                };
                let name = self.bound(target, &ty, pos, out);
                let held = Held {
                    kind,
                    name: &name,
                    ty: &ty,
                    pos,
                };
                let args = [index.as_ref().clone(), ident(after)];
                if let Some(value) = self.after_write(&held, "[]=", &args) {
                    let next = self.bind(value, &ty, pos, out);
                    self.store(target, &next, pos, out);
                }
            }
            DartExpr::Ident(name) if self.bindings.contains_key(name) => {
                self.rebind_local(name, after, pos, out);
            }
            DartExpr::Ident(_) | DartExpr::Field { .. } => {
                self.assign_place(place, after, pos, out);
            }
            _ => drop(self.unlowered("an in-place write of a collection that has no name", pos)),
        }
    }

    /// The plain local `name` bound anew, still of the type it has.
    fn rebind_local(&mut self, name: &str, after: &str, pos: Position, out: &mut Vec<Stmt>) {
        let own = Expr::Identifier(after.to_owned());
        let value = match self.bindings.get(name) {
            Some(Some(DartType::Nullable(_))) => super::nullable::some_expr(own),
            _ => own,
        };
        let site = self.next_synth_pos(pos);
        out.push(let_stmt(name, value, Some(site)));
        self.update_mirror(name, pos, out);
    }

    /// `place = after` for a variable or a field with its own way to be
    /// written; one without is refused as the write the program spells.
    fn assign_place(&mut self, place: &DartExpr, after: &str, pos: Position, out: &mut Vec<Stmt>) {
        let clean = self.errors.len();
        let written = DartExpr::Assign {
            target: Box::new(place.clone()),
            op: None,
            value: Box::new(ident(after)),
            postfix: false,
            pos,
        };
        self.lower_into(&expr_stmt(written, pos), out);
        if self.errors.len() > clean {
            self.errors.truncate(clean);
            drop(self.unlowered("an in-place write of a collection in this field", pos));
        }
    }

    /// Whether `expr` is a cascade that writes a collection in place.
    pub(super) fn writes_collection(&self, expr: &DartExpr) -> bool {
        let (receiver, sections) = super::lower_forms::cascade_steps(expr);
        let written = sections.iter().any(|(section, _)| writes_receiver(section));
        let ty = self.expression_type_hint(receiver).filter(|_| written);
        ty.is_some_and(|ty| Kind::of(&ty).is_some())
    }

    /// `xs..add(1)..sort()` as a value: each section runs on the collection
    /// where `xs` is, as a later one may read it there, or on a new collection.
    pub(super) fn collection_cascade(&mut self, expr: &DartExpr, pos: Position) -> Option<Expr> {
        let (receiver, sections) = super::lower_forms::cascade_steps(expr);
        let ty = self.expression_type_hint(receiver)?.non_nullable().clone();
        let _kind = Kind::of(&ty)?;
        let written = sections.iter().any(|(section, _)| writes_receiver(section));
        if written && let Some(refused) = self.refuse_unseen(pos) {
            return Some(refused);
        }
        let later: Vec<_> = sections.iter().map(|(section, _)| *section).collect();
        let rebound = super::branch_effects::rebound_in(later.iter().copied());
        let mut roots = written_places(receiver).filter_map(named);
        if written && roots.any(|root| rebound.contains(root)) {
            let construct = "a cascade that gives its own variable another value";
            return Some(self.unlowered(construct, pos));
        }
        let mut ran = Vec::new();
        let name = self.in_order(&mut ran, |this, ran| {
            let place = this.steady(receiver, &later, pos, ran);
            let stays = written && is_place(&place);
            let on = if stays {
                place
            } else {
                ident(&this.bound(&place, &ty, pos, ran))
            };
            for (section, at) in sections.iter().rev() {
                this.lower_into(&expr_stmt(on_place(section, &on), *at), ran);
            }
            match &on {
                DartExpr::Ident(name) if !stays => name.clone(),
                _ => this.bound(&on, &ty, pos, ran),
            }
        });
        Some(self.after_statements(expr, ran, Expr::Identifier(name), pos))
    }
}

/// Whether a collection written in `place` stays there.
fn is_place(place: &DartExpr) -> bool {
    match place {
        DartExpr::NullCheck(inner, _) => is_place(inner),
        DartExpr::Index { .. } | DartExpr::Field { .. } => true,
        _ => named(place).is_some(),
    }
}

/// The cascade section `..add(1)` on the collection in `place`.
fn on_place(section: &DartExpr, place: &DartExpr) -> DartExpr {
    let mut own = section.clone();
    let mut target = &mut own;
    loop {
        target = match target {
            DartExpr::CascadeReceiver(_) => {
                *target = place.clone();
                return own;
            }
            DartExpr::Call { callee: next, .. }
            | DartExpr::Field { target: next, .. }
            | DartExpr::Index { target: next, .. }
            | DartExpr::Assign { target: next, .. }
            | DartExpr::NullCheck(next, _) => next,
            _ => return own,
        };
    }
}
