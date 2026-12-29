//! The order of an in-place write ([FLAVOR-DART-COLLECTION-WRITES]). Dart
//! changes the collection after it evaluates what goes into it. Osprey reads
//! the old collection to build the new one, so an argument that may write the
//! same collection runs first, into a local of its own.
use super::ast::{DartArg, DartExpr, DartStmt, DartType, DartVar};
use super::chosen::{is_null, only_if, written};
use super::collection_ops::Kind;
use super::collection_writes::{with_parameter_types, Write};
use super::implied_calls::implied;
use super::lower::Lowerer;
use super::operand_order::is_core_value;
use osprey_ast::{Position, Stmt};
use std::collections::BTreeSet;

/// The operators of a compound write that always evaluates its value.
const COMPOUND: [&str; 12] = [
    "+", "-", "*", "/", "~/", "%", "&", "|", "^", "<<", ">>", ">>>",
];

impl Lowerer<'_> {
    /// The arguments of `write`, each one a name or a literal that reads the
    /// same after the ones behind it ran.
    pub(super) fn steady_arguments(
        &mut self,
        write: &Write<'_>,
        out: &mut Vec<Stmt>,
    ) -> Vec<DartExpr> {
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

    /// `target op= value` as the target and value of `target = target op value`,
    /// when `value` assigns a plain local.
    pub(super) fn old_value_first(
        &mut self,
        target: &DartExpr,
        (op, value): (Option<&str>, &DartExpr),
        (pos, out): (Position, &mut Vec<Stmt>),
    ) -> Option<(DartExpr, DartExpr)> {
        let op = op.filter(|op| COMPOUND.contains(op) && self.assigns_one_of([value]))?;
        let target = self.read_ahead(target, value, out)?;
        let value = DartExpr::Binary {
            op: op.to_owned(),
            left: Box::new(target.clone()),
            right: Box::new(value.clone()),
            pos,
        };
        Some((target, value))
    }

    /// `target ??= value` as `if (target == null) { target = value; }`: Dart
    /// neither runs `value` nor writes `target` when it holds something.
    fn filled_when_null(
        &mut self,
        target: &DartExpr,
        (op, value): (Option<&str>, &DartExpr),
        (pos, out): (Position, &mut Vec<Stmt>),
    ) -> Option<DartStmt> {
        if op != Some("??") {
            return None;
        }
        let target = self.read_ahead(target, value, out)?;
        let absent = is_null(target.clone(), pos);
        Some(only_if(absent, vec![written(target, value, pos)], pos))
    }

    /// `target`, which a write reads before it runs `value`, over names for
    /// what it is a member of. `None` for a plain local, which
    /// [`Self::old_value`] reads, and for an element of a collection.
    pub(super) fn read_ahead(
        &mut self,
        target: &DartExpr,
        value: &DartExpr,
        out: &mut Vec<Stmt>,
    ) -> Option<DartExpr> {
        let mut target = target.clone();
        let held = match &mut target {
            DartExpr::Ident(name) if self.bindings.contains_key(name) => return None,
            DartExpr::Field { target, .. } => vec![target.as_mut()],
            DartExpr::Index { target, index, .. } => {
                let ty = self.expression_type_hint(target)?;
                Kind::of(ty.non_nullable()).is_none().then_some(())?;
                vec![target.as_mut(), index.as_mut()]
            }
            _ => Vec::new(),
        };
        let assigned = self.assigned_locals(value);
        let mut ran = Vec::new();
        for operand in held {
            let itself = matches!(operand, DartExpr::Ident(name) if name == "this");
            if !itself && self.tells(operand, &assigned) {
                *operand = self.kept_in_turn(operand, None, &mut ran);
            }
        }
        // An assignment in `value` runs ahead of the statement, and these
        // before it.
        if assigned.is_empty() {
            out.append(&mut ran);
        }
        for stmt in ran {
            self.run_first(stmt);
        }
        Some(target)
    }

    /// `stmt`, a write that has to read what it writes first, or one in place
    /// of a collection that code it calls can write too, over what its calls
    /// answered; `out` then evaluates those first.
    pub(super) fn arguments_first(
        &mut self,
        stmt: &DartStmt,
        out: &mut Vec<Stmt>,
    ) -> Option<DartStmt> {
        match stmt {
            DartStmt::Assign {
                name,
                op,
                value,
                pos,
            } => {
                let target = DartExpr::Ident(name.clone());
                let write = (op.as_deref(), value);
                if let Some(filled) = self.filled_when_null(&target, write, (*pos, &mut *out)) {
                    return Some(filled);
                }
                let (_, value) = self.old_value_first(&target, write, (*pos, out))?;
                Some(DartStmt::Assign {
                    name: name.clone(),
                    op: None,
                    value,
                    pos: *pos,
                })
            }
            DartStmt::MemberAssign {
                target:
                    DartExpr::Index {
                        target,
                        index,
                        pos: at,
                    },
                op,
                value,
                pos,
            } if self.shared_collection(target).is_some() => {
                let collection = self.shared_collection(target)?;
                if !self.calls(value) {
                    return None;
                }
                let element = element_type(&collection);
                let index = Box::new(self.settled(index, [value], None, (*pos, &mut *out)));
                let slot = DartExpr::Index {
                    target: target.clone(),
                    index,
                    pos: *at,
                };
                let value = match op {
                    None => self.evaluated(value, element, *pos, out),
                    Some(op) if COMPOUND.contains(&op.as_str()) => DartExpr::Binary {
                        op: op.clone(),
                        left: Box::new(self.evaluated(&slot, element, *pos, out)),
                        right: Box::new(self.evaluated(value, None, *pos, out)),
                        pos: *pos,
                    },
                    Some(_) => return None,
                };
                Some(DartStmt::MemberAssign {
                    target: slot,
                    op: None,
                    value,
                    pos: *pos,
                })
            }
            DartStmt::MemberAssign {
                target,
                op,
                value,
                pos,
            } => {
                let write = (op.as_deref(), value);
                if let Some(filled) = self.filled_when_null(target, write, (*pos, &mut *out)) {
                    return Some(filled);
                }
                let (target, value) = self.old_value_first(target, write, (*pos, out))?;
                Some(DartStmt::MemberAssign {
                    target,
                    op: None,
                    value,
                    pos: *pos,
                })
            }
            _ => None,
        }
    }

    /// The type of the collection `target` names, when it is not a plain
    /// local, which nothing the statement calls can write.
    fn shared_collection(&self, target: &DartExpr) -> Option<DartType> {
        let shared = match target {
            DartExpr::Ident(name) => !self.bindings.contains_key(name),
            DartExpr::Field { target, .. } => !self.calls(target),
            _ => false,
        };
        let ty = shared.then(|| self.expression_type_hint(target))??;
        let ty = ty.non_nullable().clone();
        matches!(&ty, DartType::Named { name, .. } if matches!(name.as_str(), "List" | "Map" | "Set"))
            .then_some(ty)
    }

    /// Whether `expr` runs code of the program. Building an object does when
    /// its class has something to run.
    pub(super) fn calls(&self, expr: &DartExpr) -> bool {
        let itself = match self.constructor_type(expr) {
            Some(DartType::Named { name, .. }) => self.building_runs_code(&name),
            _ => is_call(expr) || self.reads_running_getter(expr),
        };
        let itself = itself || self.implies_acts(expr);
        itself
            || super::local_slots::direct_children(expr)
                .into_iter()
                .any(|child| self.calls(child))
    }

    /// Whether an operator or a text in `expr` itself runs code of the program
    /// that writes, prints or throws.
    pub(super) fn implies_acts(&self, expr: &DartExpr) -> bool {
        let Some(project) = self.project else {
            return false;
        };
        let calls = implied(expr).into_iter();
        let mut calls = calls.filter(|call| !call.on.is_some_and(|on| self.is_plain(on)));
        calls.any(|call| project.shows.implies(&[call.method]))
    }

    /// Whether `expr` is a number, a text or a truth value.
    fn is_plain(&self, expr: &DartExpr) -> bool {
        let ty = self.expression_type_hint(expr);
        ty.is_some_and(|ty| is_core_value(&ty) && Kind::of(ty.non_nullable()).is_none())
    }

    /// Whether `expr` names a getter that runs code: `c.tick`, `C.tick`, or
    /// `tick` where no local hides it.
    fn reads_running_getter(&self, expr: &DartExpr) -> bool {
        let running = |name: &str| {
            self.project
                .is_some_and(|project| project.running_getters.contains(name))
        };
        match expr {
            DartExpr::Field { target, field } => running(field) && !self.is_core(target),
            DartExpr::Ident(name) => running(name) && !self.is_local(name),
            _ => false,
        }
    }

    /// Whether reading `expr` twice is not the same as reading it once: it
    /// calls something, or assigns something (`i++`).
    pub(super) fn runs(&self, expr: &DartExpr) -> bool {
        self.calls(expr) || assigns(expr)
    }

    /// Whether building a `class` runs a constructor body, a factory or an
    /// initializer that calls something, its superclasses' included.
    pub(super) fn building_runs_code(&self, class: &str) -> bool {
        let mut seen = BTreeSet::new();
        let mut next = Some(class);
        while let Some(name) = next.filter(|name| seen.insert(*name)) {
            let Some((_, class)) = self.project.and_then(|project| project.classes.get(name))
            else {
                return false;
            };
            let bodies = class.constructors.iter();
            let set = bodies.clone().flat_map(|ctor| &ctor.initializers);
            let fields = class.fields.iter().filter_map(|field| field.init.as_ref());
            if bodies
                .clone()
                .any(|ctor| ctor.is_factory || ctor.body.is_some())
                || set.chain(fields).any(|value| self.holds_call(value))
            {
                return true;
            }
            next = match &class.superclass {
                Some(DartType::Named { name, .. }) => Some(name),
                _ => None,
            };
        }
        false
    }

    fn holds_call(&self, expr: &DartExpr) -> bool {
        let children = super::local_slots::direct_children(expr);
        is_call(expr)
            || self.implies_acts(expr)
            || children.into_iter().any(|child| self.holds_call(child))
    }

    /// `expr`, or a local that `out` binds to it when it is not the same
    /// whenever it is read.
    pub(super) fn evaluated(
        &mut self,
        expr: &DartExpr,
        ty: Option<DartType>,
        pos: Position,
        out: &mut Vec<Stmt>,
    ) -> DartExpr {
        let fixed = match expr {
            DartExpr::Ident(name) => self.bindings.contains_key(name),
            DartExpr::Lambda { .. }
            | DartExpr::Int(_)
            | DartExpr::Float(_)
            | DartExpr::Bool(_)
            | DartExpr::Str(_)
            | DartExpr::Null => true,
            _ => false,
        };
        if fixed {
            return expr.clone();
        }
        self.kept(expr, ty, pos, out)
    }

    /// A local that `out` binds to the value of `expr`.
    pub(super) fn kept(
        &mut self,
        expr: &DartExpr,
        ty: Option<DartType>,
        pos: Position,
        out: &mut Vec<Stmt>,
    ) -> DartExpr {
        let at = self.next_synth_pos(pos);
        let name = format!("__dart#arg_{}", self.synth_seq);
        let first = DartStmt::Vars(vec![DartVar {
            name: name.clone(),
            ty: ty.filter(|ty| !self.is_open(ty)),
            init: Some(expr.clone()),
            late: false,
            pos: at,
            start: 0,
        }]);
        self.lower_into(&first, out);
        DartExpr::Ident(name)
    }

    /// [`Self::evaluated`] for an `expr` that runs before `later`, which may
    /// assign the local it is.
    pub(super) fn settled<'e>(
        &mut self,
        expr: &DartExpr,
        later: impl IntoIterator<Item = &'e DartExpr>,
        ty: Option<DartType>,
        (pos, out): (Position, &mut Vec<Stmt>),
    ) -> DartExpr {
        let changed = match expr {
            DartExpr::Ident(name) => self.assigned_in(later).contains(name),
            _ => false,
        };
        if changed {
            self.kept(expr, ty, pos, out)
        } else {
            self.evaluated(expr, ty, pos, out)
        }
    }

    /// `stmt` in `out`, after what it runs ahead of itself.
    pub(super) fn lower_into(&mut self, stmt: &DartStmt, out: &mut Vec<Stmt>) {
        let start = out.len();
        let outer = self.open_pending_of(stmt);
        drop(self.lower_one_stmt(stmt, false, &[], out));
        self.flush_pending(outer, out, start);
    }
}

pub(super) fn is_call(expr: &DartExpr) -> bool {
    matches!(
        expr,
        DartExpr::Call { .. }
            | DartExpr::Cascade { .. }
            | DartExpr::NullAware { .. }
            | DartExpr::SwitchExpr { .. }
    )
}

fn assigns(expr: &DartExpr) -> bool {
    let children = super::local_slots::direct_children(expr);
    matches!(expr, DartExpr::Assign { .. }) || children.into_iter().any(assigns)
}

/// What a write puts into a `collection`: an element, or a map's value.
fn element_type(collection: &DartType) -> Option<DartType> {
    match collection {
        DartType::Named { args, .. } => args.last().cloned(),
        _ => None,
    }
}
