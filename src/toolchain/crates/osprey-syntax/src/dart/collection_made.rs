//! `m.putIfAbsent(k, make)` and `m.update(k, f)` ([FLAVOR-DART-COLLECTION-WRITES]):
//! the writes whose value a function of the program makes, from what the map
//! holds at the key.
use super::ast::{DartExpr, DartFnBody, DartStmt, DartType};
use super::built::{call, ident, method_call, not};
use super::collection_ops::{element_of, Kind};
use super::collection_writes::Write;
use super::lower::Lowerer;
use osprey_ast::{Position, Stmt};

impl Lowerer<'_> {
    /// `m.putIfAbsent(k, make);` as `if (!m.containsKey(k)) m[k] = make();`.
    pub(super) fn put_if_absent(&mut self, write: &Write<'_>, out: &mut Vec<Stmt>) -> bool {
        let (Kind::Map, "putIfAbsent", [key, make]) = (write.kind, write.method, write.args) else {
            return false;
        };
        let map = self.steady(write.place, &[&key.value, &make.value], write.pos, out);
        let key = self.evaluated(&key.value, None, write.pos, out);
        let make = self.evaluated(&make.value, None, write.pos, out);
        let there = method_call(map.clone(), "containsKey", vec![key.clone()]);
        let put = DartStmt::MemberAssign {
            target: DartExpr::Index {
                target: Box::new(map),
                index: Box::new(key),
                pos: write.pos,
            },
            op: None,
            value: called(&make, Vec::new()),
            pos: write.pos,
        };
        let absent = DartStmt::If {
            cond: not(there),
            then_branch: vec![put],
            else_branch: None,
            pos: write.pos,
        };
        self.lower_into(&absent, out);
        true
    }

    /// `m.putIfAbsent(k, make)` and `m.update(k, f)` as `m[k] = value`, with
    /// that value, which the call answers. `make` may read or write `m`, so it
    /// runs before `m` is read to be written.
    pub(super) fn made_first<'w>(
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
            else_expr: Box::new(
                absent.map_or_else(|| no_such_key(key), |make| called(make, Vec::new())),
            ),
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

/// What `m.update(key, f)` throws for a key `m` lacks.
fn no_such_key(key: &DartExpr) -> DartExpr {
    let said = ["key", "Key not in map."].map(|text| DartExpr::Str(text.to_owned()));
    let args = std::iter::once(key.clone()).chain(said).collect();
    let error = method_call(ident("ArgumentError"), "value", args);
    DartExpr::Throw(Box::new(error))
}
