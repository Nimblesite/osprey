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
    let plain = plain_classes(files);
    for (number, (file, errors)) in files.iter_mut().zip(errors).enumerate() {
        let Some((file, _)) = file else {
            continue;
        };
        let mut holders = Holders::new(number);
        for decl in &mut file.decls {
            if let DartDecl::Class(class) = decl {
                settle_class(class, &plain, &mut holders, errors);
            }
        }
        let made = holders.made.into_iter().map(DartDecl::Class);
        file.decls.extend(made);
    }
}

/// The names of the classes without type parameters.
fn plain_classes(files: &[SyntaxFile]) -> BTreeSet<String> {
    files
        .iter()
        .flatten()
        .flat_map(|(file, _)| &file.decls)
        .filter_map(|decl| match decl {
            DartDecl::Class(class) if class.type_params.is_empty() => Some(class.name.clone()),
            _ => None,
        })
        .collect()
}

fn settle_class(
    class: &mut DartClass,
    plain: &BTreeSet<String>,
    holders: &mut Holders,
    errors: &mut Vec<SyntaxError>,
) {
    for field in std::mem::take(&mut class.fields) {
        let kept = waits(class, &field).and_then(|init| {
            let ty = type_held(class, &field, &init, plain);
            let ty = ty.map_err(|why| errors.push(refused(&field, why)));
            Some(holders.put_off(class, &field, ty.ok()?, init))
        });
        class.fields.push(kept.unwrap_or(field));
    }
}

/// The type of what a late field holds, or why its initializer can't wait.
fn type_held(
    class: &DartClass,
    field: &DartField,
    init: &DartExpr,
    plain: &BTreeSet<String>,
) -> Result<DartType, (&'static str, &'static str)> {
    let written = field.ty.clone();
    let ty = written
        .or_else(|| type_of(init, plain, field.pos))
        .ok_or(UNTYPED)?;
    let open = class.type_params.iter().any(|param| names_type(&ty, param));
    if open {
        Err(OPEN)
    } else {
        Ok(ty)
    }
}

/// The classes made for the late fields of one file.
struct Holders {
    file: usize,
    made: Vec<DartClass>,
}

impl Holders {
    fn new(file: usize) -> Holders {
        let made = Vec::new();
        Holders { file, made }
    }

    /// Gives `class` the accessors of `field`, and answers what it holds instead.
    fn put_off(
        &mut self,
        class: &mut DartClass,
        field: &DartField,
        ty: DartType,
        init: DartExpr,
    ) -> DartField {
        let holder = format!("LateMember{}_{}", self.file, self.made.len());
        let cell = Cell::of(holder, field, ty, init);
        self.made.push(cell.holder(field));
        class.methods.push(cell.getter(field));
        // A list is written in place by a write of the field.
        if !field.is_final || cell.holds_collection() {
            class.methods.push(cell.setter(field));
        }
        cell.field(field)
    }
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
        let ready = plain_type("bool", field.pos);
        let maybe = DartType::Nullable(Box::new(self.ty.clone()));
        let fields = if self.flagged {
            vec![
                slot(VALUE, self.ty.clone(), DartExpr::Null, field),
                slot(READY, ready, DartExpr::Bool(false), field),
            ]
        } else {
            vec![slot(VALUE, maybe, DartExpr::Null, field)]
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

    /// Whether the cell is still empty, and what it holds once it isn't.
    fn read(&self, pos: Position) -> (DartExpr, DartExpr) {
        let held = self.part(VALUE);
        if self.flagged {
            return (not(self.part(READY)), held);
        }
        let there = DartExpr::NullCheck(Box::new(held.clone()), pos);
        (binary("==", held, DartExpr::Null), there)
    }

    fn getter(&self, field: &DartField) -> DartFn {
        let (cond, value) = self.read(field.pos);
        let fill = DartStmt::If {
            cond,
            then_branch: self.given(self.init.clone(), field),
            else_branch: None,
            pos: field.pos,
        };
        let body = vec![fill, DartStmt::Return(Some(value), field.pos)];
        let mut getter = accessor(&field.name, body, field);
        getter.is_getter = true;
        getter.return_type = Some(self.ty.clone());
        getter
    }

    fn setter(&self, field: &DartField) -> DartFn {
        // Inference keys a function by where it is, and the getter is at `field`.
        let mut after = field.clone();
        after.pos.column = after.pos.column.saturating_add(1);
        let body = self.given(ident(NEXT), &after);
        let mut setter = accessor(&format!("set_{}", field.name), body, &after);
        setter.is_setter = true;
        setter.params.push(DartParam {
            name: NEXT.to_owned(),
            ty: Some(self.ty.clone()),
            is_named: false,
            is_optional: false,
            formal: ParamFormal::Plain,
            default: None,
        });
        setter
    }
}

/// The field `name` of a holder.
fn slot(name: &str, ty: DartType, init: DartExpr, field: &DartField) -> DartField {
    DartField {
        is_final: false,
        is_late: false,
        name: name.to_owned(),
        ty: Some(ty),
        init: Some(init),
        ..field.clone()
    }
}

fn accessor(name: &str, body: Vec<DartStmt>, field: &DartField) -> DartFn {
    DartFn {
        is_static: false,
        is_getter: false,
        is_setter: false,
        name: name.to_owned(),
        type_params: Vec::new(),
        params: Vec::new(),
        return_type: None,
        body: Some(DartFnBody::Block(body, field.pos)),
        receiver_tests: Vec::new(),
        pos: field.pos,
        start: 0,
    }
}
