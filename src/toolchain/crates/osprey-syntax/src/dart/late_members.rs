//! [FLAVOR-DART-LATE-MEMBERS] `late T x = f();` in a class runs `f` at the
//! first read of `x`, and never when nothing reads it or a write comes first
//! (#962). The value lives in an object of a class of its own, so the class of
//! `x` needs no mutable field, which an abstract class can't have:
//!
//! ```dart
//! class LateMember { T? value; }
//! final LateMember held = LateMember();
//! T get x { if (held.value == null) { held.value = f(); } return held.value!; }
//! set x(T next) { held.value = next; }
//! ```
//!
//! A `T` that takes `null` has none to spare, so there a `bool` says whether `x`
//! has a value. An initializer that throws leaves the field without one, and the
//! next read runs it again.
use super::ast::{
    DartClass, DartDecl, DartExpr, DartField, DartFn, DartFnBody, DartParam, DartStmt, DartType,
    ParamFormal,
};
use super::built::{binary, helper, ident, member, not};
use super::late_locals::runs_unseen;
use super::library_parts::SyntaxFile;
use super::local_slots::{names_type, plain_type};
use super::nullable::takes_null;
use crate::SyntaxError;
use osprey_ast::Position;
use std::collections::BTreeSet;

/// What the parameter of the setter is called.
const NEXT: &str = "__dart#late_next";

/// Why a late field is refused, and what to do about it.
const UNTYPED: (&str, &str) = ("has no written type", "Write its type before its name.");
const OPEN: (&str, &str) = (
    "has a type that names a type parameter of its class",
    "Compute it in a getter.",
);

/// The fields of a holder: the value, and whether there is one.
const VALUE: &str = "value";
const READY: &str = "ready";

/// Rewrites every late field whose initializer shows when it runs, and says so
/// of one whose type nothing here tells.
pub(super) fn settle(files: &mut [SyntaxFile], errors: &mut [Vec<SyntaxError>]) {
    let plain: BTreeSet<String> = files
        .iter()
        .flatten()
        .flat_map(|(file, _)| &file.decls)
        .filter_map(|decl| match decl {
            DartDecl::Class(class) if class.type_params.is_empty() => Some(class.name.clone()),
            _ => None,
        })
        .collect();
    for (number, (file, errors)) in files.iter_mut().zip(errors).enumerate() {
        let Some((file, _)) = file else {
            continue;
        };
        let mut holders = Vec::new();
        for decl in &mut file.decls {
            if let DartDecl::Class(class) = decl {
                settle_class(class, &plain, number, &mut holders, errors);
            }
        }
        file.decls.extend(holders.into_iter().map(DartDecl::Class));
    }
}

fn settle_class(
    class: &mut DartClass,
    plain: &BTreeSet<String>,
    file: usize,
    holders: &mut Vec<DartClass>,
    errors: &mut Vec<SyntaxError>,
) {
    let mut fields = Vec::with_capacity(class.fields.len());
    for field in std::mem::take(&mut class.fields) {
        let Some(init) = waits(class, &field) else {
            fields.push(field);
            continue;
        };
        let ty = field
            .ty
            .clone()
            .or_else(|| type_of(&init, plain, field.pos));
        let held = ty.ok_or(UNTYPED).and_then(|ty| {
            let open = class.type_params.iter().any(|param| names_type(&ty, param));
            let known = (!open).then_some(ty);
            known.ok_or(OPEN)
        });
        match held {
            Ok(ty) => {
                let holder = format!("LateMember{file}_{}", holders.len());
                let cell = Cell::of(holder, &field, ty, init);
                holders.push(cell.holder(&field));
                fields.push(cell.field(&field));
                class.methods.push(cell.getter(&field));
                // A list is written in place by a write of the field.
                if !field.is_final || cell.holds_collection() {
                    class.methods.push(cell.setter(&field));
                }
            }
            Err(why) => {
                errors.push(refused(&field, why));
                fields.push(field);
            }
        }
    }
    class.fields = fields;
}

/// The initializer of `field`, when its first read runs it.
fn waits(class: &DartClass, field: &DartField) -> Option<DartExpr> {
    let init = field.init.clone()?;
    let given = |ctor| super::late_fields::sets(ctor, &field.name);
    // A function made here may read `this`, which only a late field may do.
    let closes = matches!(init, DartExpr::Lambda { .. }) && field.ty.is_some();
    let waits = field.is_late && !field.is_static && (closes || !runs_unseen(&init));
    (waits && !class.constructors.iter().any(given)).then_some(init)
}

/// The type of `init` as far as its own text tells: a text, or a new object of
/// a class without type parameters.
fn type_of(init: &DartExpr, plain: &BTreeSet<String>, pos: Position) -> Option<DartType> {
    let name = match init {
        DartExpr::Interpolated(_) => "String",
        DartExpr::Call { callee, .. } => match callee.as_ref() {
            DartExpr::Ident(class) if plain.contains(class) => class,
            _ => return None,
        },
        _ => return None,
    };
    Some(plain_type(name, pos))
}

fn refused(field: &DartField, (why, fix): (&str, &str)) -> SyntaxError {
    let name = &field.name;
    SyntaxError {
        message: format!(
            "The `late` field `{name}` {why}, so its initializer can't wait for the first read. {fix}"
        ),
        position: field.pos,
    }
}

/// Where a late field keeps its value.
struct Cell {
    /// The class of the object that holds it, and the field that holds that.
    holder: String,
    held: String,
    /// Whether the type takes `null`, so [`READY`] says whether there is a value.
    flagged: bool,
    ty: DartType,
    init: DartExpr,
}

impl Cell {
    fn of(holder: String, field: &DartField, ty: DartType, init: DartExpr) -> Cell {
        Cell {
            held: format!("__dart#{holder}_{}", field.name),
            holder,
            flagged: takes_null(&ty),
            ty,
            init,
        }
    }

    fn holds_collection(&self) -> bool {
        ["List", "Map", "Set"]
            .iter()
            .any(|name| matches!(self.ty.non_nullable(), DartType::Named { name: own, .. } if own == name))
    }

    fn part(&self, name: &str) -> DartExpr {
        member(ident(&self.held), name)
    }

    /// The field that takes the place of `field`.
    fn field(&self, field: &DartField) -> DartField {
        DartField {
            is_final: true,
            is_late: false,
            name: self.held.clone(),
            ty: Some(plain_type(&self.holder, field.pos)),
            init: Some(helper(&self.holder, Vec::new())),
            ..field.clone()
        }
    }

    /// `class LateMember { T? value; }`.
    fn holder(&self, field: &DartField) -> DartClass {
        let slot = |name: &str, ty: DartType, init| DartField {
            is_final: false,
            is_late: false,
            name: name.to_owned(),
            ty: Some(ty),
            init: Some(init),
            ..field.clone()
        };
        let fields = if self.flagged {
            let ready = plain_type("bool", field.pos);
            vec![
                slot(VALUE, self.ty.clone(), DartExpr::Null),
                slot(READY, ready, DartExpr::Bool(false)),
            ]
        } else {
            let maybe = DartType::Nullable(Box::new(self.ty.clone()));
            vec![slot(VALUE, maybe, DartExpr::Null)]
        };
        super::local_slots::plain_class(&self.holder, fields, Vec::new(), field.pos)
    }

    /// The statements that give the field `value`.
    fn given(&self, value: DartExpr, field: &DartField) -> Vec<DartStmt> {
        let assign = |name: &str, value| DartStmt::MemberAssign {
            target: self.part(name),
            op: None,
            value,
            pos: field.pos,
        };
        let ready = self.flagged.then(|| assign(READY, DartExpr::Bool(true)));
        let held = assign(VALUE, value);
        std::iter::once(held).chain(ready).collect()
    }

    fn getter(&self, field: &DartField) -> DartFn {
        let held = self.part(VALUE);
        let (missing, value) = if self.flagged {
            (not(self.part(READY)), held)
        } else {
            let missing = binary("==", held.clone(), DartExpr::Null);
            (missing, DartExpr::NullCheck(Box::new(held), field.pos))
        };
        let fill = DartStmt::If {
            cond: missing,
            then_branch: self.given(self.init.clone(), field),
            else_branch: None,
            pos: field.pos,
        };
        let body = vec![fill, DartStmt::Return(Some(value), field.pos)];
        DartFn {
            is_getter: true,
            ..accessor(&field.name, Vec::new(), Some(self.ty.clone()), body, field)
        }
    }

    fn setter(&self, field: &DartField) -> DartFn {
        let param = DartParam {
            name: NEXT.to_owned(),
            ty: Some(self.ty.clone()),
            is_named: false,
            is_optional: false,
            formal: ParamFormal::Plain,
            default: None,
        };
        // Inference keys a function by where it is, and the getter is at `field`.
        let after = DartField {
            pos: Position {
                column: field.pos.column.saturating_add(1),
                ..field.pos
            },
            ..field.clone()
        };
        let body = self.given(ident(NEXT), &after);
        DartFn {
            is_setter: true,
            ..accessor(
                &format!("set_{}", field.name),
                vec![param],
                None,
                body,
                &after,
            )
        }
    }
}

fn accessor(
    name: &str,
    params: Vec<DartParam>,
    return_type: Option<DartType>,
    body: Vec<DartStmt>,
    field: &DartField,
) -> DartFn {
    DartFn {
        is_static: false,
        is_getter: false,
        is_setter: false,
        name: name.to_owned(),
        type_params: Vec::new(),
        params,
        return_type,
        body: Some(DartFnBody::Block(body, field.pos)),
        receiver_tests: Vec::new(),
        pos: field.pos,
        start: 0,
    }
}
