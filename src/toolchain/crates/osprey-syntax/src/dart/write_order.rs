//! The order of an in-place write ([FLAVOR-DART-COLLECTION-WRITES]). Dart
//! changes the collection after it evaluates what goes into it. Osprey reads
//! the old collection to build the new one, so an argument that may write the
//! same collection runs first, into a local of its own.
use super::ast::{DartArg, DartExpr, DartStmt, DartType, DartVar};
use super::lower::Lowerer;
use osprey_ast::{Position, Stmt};

/// The mutators that keep the collection's other elements.
const KEEPING: [&str; 5] = ["add", "addAll", "insert", "remove", "putIfAbsent"];

/// The operators of a compound write that always evaluates its value.
const COMPOUND: [&str; 12] = [
    "+", "-", "*", "/", "~/", "%", "&", "|", "^", "<<", ">>", ">>>",
];

impl Lowerer<'_> {
    /// `stmt`, an in-place write of a collection that code it calls can write
    /// too, over what its calls answered; `out` then evaluates those first.
    pub(super) fn arguments_first(
        &mut self,
        stmt: &DartStmt,
        out: &mut Vec<Stmt>,
    ) -> Option<DartStmt> {
        match stmt {
            DartStmt::Expr(DartExpr::Call { callee, args, .. }, _) => {
                let DartExpr::Field { target, field } = callee.as_ref() else {
                    return None;
                };
                let collection = self.shared_collection(target)?;
                let late = args.iter().any(|arg| self.calls(&arg.value));
                (late && KEEPING.contains(&field.as_str()))
                    .then(|| self.call_over_locals(stmt, field, &collection, out))?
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
            } => {
                let collection = self.shared_collection(target)?;
                if !self.calls(value) {
                    return None;
                }
                let element = element_type(&collection);
                let index = Box::new(self.evaluated(index, None, *pos, out));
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
            _ => None,
        }
    }

    fn call_over_locals(
        &mut self,
        stmt: &DartStmt,
        mutator: &str,
        collection: &DartType,
        out: &mut Vec<Stmt>,
    ) -> Option<DartStmt> {
        let mut written = stmt.clone();
        let DartStmt::Expr(DartExpr::Call { args, .. }, pos) = &mut written else {
            return None;
        };
        for DartArg { value, .. } in args {
            let ty = element_type(collection).filter(|_| mutator == "add");
            *value = self.evaluated(value, ty, *pos, out);
        }
        Some(written)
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

    /// Whether `expr` calls code other than a constructor.
    fn calls(&self, expr: &DartExpr) -> bool {
        let itself = match expr {
            DartExpr::Call { .. } => self.constructor_type(expr).is_none(),
            _ => matches!(
                expr,
                DartExpr::Cascade { .. } | DartExpr::NullAware { .. } | DartExpr::SwitchExpr { .. }
            ),
        };
        itself
            || super::local_slots::direct_children(expr)
                .into_iter()
                .any(|child| self.calls(child))
    }

    /// `expr`, or a local that `out` binds to it when it is not the same
    /// whenever it is read.
    fn evaluated(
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
        let at = self.next_synth_pos(pos);
        let name = format!("__dart#arg_{}", self.synth_seq);
        let first = DartStmt::Vars(vec![DartVar {
            name: name.clone(),
            ty: ty.filter(|ty| !self.is_open(ty)),
            init: Some(expr.clone()),
            pos: at,
            start: 0,
        }]);
        drop(self.lower_one_stmt(&first, false, &[], out));
        DartExpr::Ident(name)
    }
}

/// What a write puts into a `collection`: an element, or a map's value.
fn element_type(collection: &DartType) -> Option<DartType> {
    match collection {
        DartType::Named { args, .. } => args.last().cloned(),
        _ => None,
    }
}
