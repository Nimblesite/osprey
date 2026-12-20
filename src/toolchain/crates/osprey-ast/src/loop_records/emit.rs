//! The two functions a split loop is compiled as [OPT-LOOP-RECORD-SPLIT].

use super::{call, spliced, Split};
use crate::{Expr, Parameter, Stmt, TypeExpr};

/// The function as written, now only reading the record's fields into the loop.
pub(super) fn wrapper(statement: &Stmt, split: &Split<'_>) -> Stmt {
    let mut wrapper = statement.clone();
    if let Stmt::Function {
        parameters, body, ..
    } = &mut wrapper
    {
        let reads = split.fields.iter().map(|field| Expr::FieldAccess {
            target: Box::new(Expr::Identifier(split.record.to_owned())),
            field: field.clone(),
        });
        let arguments: Vec<Expr> = parameters
            .iter()
            .map(|p| Expr::Identifier(p.name.clone()))
            .collect();
        *body = call(
            &split.worker,
            spliced(&arguments, split.index, reads.collect()),
        );
        if let Some(parameter) = parameters.get_mut(split.index)
            && parameter.ty.is_none()
        {
            parameter.ty = Some(named_type(split.type_name));
        }
    }
    wrapper
}

pub(super) fn worker(
    statement: &Stmt,
    split: &Split<'_>,
    loop_body: Expr,
    locals: &[String],
) -> Stmt {
    let mut worker = statement.clone();
    if let Stmt::Function {
        name,
        parameters,
        body,
        doc,
        ..
    } = &mut worker
    {
        name.clone_from(&split.worker);
        *body = loop_body;
        *doc = None;
        let fields = locals.iter().map(|local| Parameter {
            name: local.clone(),
            ty: None,
            inline_constraint: false,
        });
        drop(parameters.splice(split.index..=split.index, fields));
    }
    worker
}

fn named_type(name: &str) -> TypeExpr {
    TypeExpr {
        name: name.to_owned(),
        generic_params: Vec::new(),
        is_array: false,
        array_element: None,
        is_function: false,
        parameter_types: Vec::new(),
        return_type: None,
        position: None,
    }
}
