//! Enums with fields ([FLAVOR-DART-ENUM-FIELDS]), desugared in the parser.
//!
//! `enum E { a('x'), b('y'); const E(this.label); final String label; }`
//! becomes the plain enum `E { a, b }` with the getter
//! `String get label => switch (this) { E.a => 'x', E.b => 'y' };`. Each
//! constant's constructor arguments are its field values, so a field read is
//! a match on the constant, never a stored record.

use super::ast::{DartArg, DartExpr, DartFn, DartFnBody, DartPattern, DartSwitchArm, ParamFormal};
use super::parser_member::Members;
use osprey_ast::Position;

/// One enum constant and its constructor arguments.
pub(super) struct EnumConstant {
    pub(super) name: String,
    pub(super) args: Vec<DartArg>,
}

/// A getter per field when the enum's only constructor is generative,
/// unnamed and takes each field once as a positional `this.field`, and every
/// constant passes exactly those arguments positionally; else `None`.
pub(super) fn field_getters(
    enum_name: &str,
    constants: &[EnumConstant],
    members: &Members,
    pos: Position,
) -> Option<Vec<DartFn>> {
    let [ctor] = members.constructors.as_slice() else {
        return None;
    };
    let plain = ctor.named.is_none()
        && !ctor.is_factory
        && ctor.initializers.is_empty()
        && ctor.redirect.is_none()
        && ctor.body.is_none();
    let fields_by_param = ctor.params.iter().map(|param| {
        let formal = param.formal == ParamFormal::This && !param.is_named && !param.is_optional;
        let field = members
            .fields
            .iter()
            .position(|field| field.name == param.name);
        field.filter(|_| formal)
    });
    let order: Vec<usize> = fields_by_param.collect::<Option<_>>()?;
    let complete = plain
        && order.len() == members.fields.len()
        && members
            .fields
            .iter()
            .all(|f| !f.is_static && f.init.is_none())
        && constants
            .iter()
            .all(|c| c.args.len() == order.len() && c.args.iter().all(|arg| arg.name.is_none()));
    complete.then(|| {
        order
            .iter()
            .enumerate()
            .filter_map(|(slot, &field)| {
                let field = members.fields.get(field)?;
                Some(getter(
                    enum_name,
                    constants,
                    slot,
                    &field.name,
                    field.ty.clone(),
                    pos,
                ))
            })
            .collect()
    })
}

/// `T get field => switch (this) { E.a => arg, … };`.
fn getter(
    enum_name: &str,
    constants: &[EnumConstant],
    slot: usize,
    field: &str,
    ty: Option<super::ast::DartType>,
    pos: Position,
) -> DartFn {
    let arms = constants
        .iter()
        .filter_map(|constant| {
            Some(DartSwitchArm {
                pattern: DartPattern::Qualified(enum_name.to_owned(), constant.name.clone()),
                guard: None,
                body: constant.args.get(slot)?.value.clone(),
                pos,
            })
        })
        .collect();
    DartFn {
        is_static: false,
        is_getter: true,
        is_setter: false,
        name: field.to_owned(),
        type_params: Vec::new(),
        params: Vec::new(),
        return_type: ty,
        body: Some(DartFnBody::Expr(DartExpr::SwitchExpr {
            scrutinee: Box::new(DartExpr::Ident("this".to_owned())),
            arms,
            pos,
        })),
        receiver_tests: Vec::new(),
        pos,
        start: 0,
    }
}
