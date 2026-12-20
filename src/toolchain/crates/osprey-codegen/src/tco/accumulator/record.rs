//! A fresh fold record never escapes when the step only reads scalar fields,
//! computes scalars and appends to its own list. All scalar reads finish before
//! the update. The record keeps its +1 and the insert consumes the list's +1
//! [GC-ARC-PERCEUS] [MEM-OWNERSHIP-STATIC-MODEL] (#508).
use super::{builtins_stand, site, Codegen, Expr, Parameter, Stmt};
use osprey_ast::FieldAssignment;

fn reads(expr: &Expr, record: &str, field: &str) -> bool {
    matches!(expr, Expr::FieldAccess { target, field: key }
        if key == field && matches!(target.as_ref(), Expr::Identifier(id) if id == record))
}

fn scalar(expr: &Expr, record: &str, list: &str) -> bool {
    match expr {
        Expr::Float(_) | Expr::Integer(_) => true,
        Expr::Identifier(id) => id != record,
        Expr::FieldAccess { field, .. } => field != list && reads(expr, record, field),
        Expr::Binary { left, right, .. } => {
            scalar(left, record, list) && scalar(right, record, list)
        }
        _ => false,
    }
}

fn append(field: &FieldAssignment) -> Option<(&Expr, &Expr)> {
    let Expr::Call {
        function,
        arguments,
        named_arguments,
    } = &field.value
    else {
        return None;
    };
    let [source, item] = arguments.as_slice() else {
        return None;
    };
    (named_arguments.is_empty() && super::super::scan::callee_ident(function) == Some("listAppend"))
        .then_some((source, item))
}

fn updates<'a>(fields: &'a [FieldAssignment], record: &str, list: &str) -> Option<&'a Expr> {
    let mut result = None;
    for field in fields {
        if field.name == list {
            let (source, item) = append(field)?;
            if result.is_some() || !reads(source, record, list) || !plain(item, record) {
                return None;
            }
            result = Some(source);
        } else if !plain(&field.value, record) {
            return None;
        }
    }
    result
}

fn plain(expr: &Expr, record: &str) -> bool {
    matches!(expr, Expr::Float(_) | Expr::Integer(_))
        || matches!(expr, Expr::Identifier(id) if id != record)
}

fn list_field(cg: &Codegen, seed: &Expr) -> Option<String> {
    let Expr::TypeConstructor { name, .. } = seed else {
        return None;
    };
    let mut pointers = cg
        .ctor_layout(name)?
        .fields
        .into_iter()
        .filter(|(_, ty)| ty.is_managed_ptr());
    let (list, _) = pointers.next()?;
    pointers.next().is_none().then_some(list)
}

pub(super) fn source(
    cg: &Codegen,
    seed: &Expr,
    params: &[Parameter],
    body: &Expr,
) -> Option<usize> {
    let list = list_field(cg, seed)?;
    let (steps, tail) = match body {
        Expr::Block {
            statements,
            value: Some(tail),
            ..
        } => (statements.as_slice(), tail.as_ref()),
        _ => (&[][..], body),
    };
    let Expr::Update { record, fields } = tail else {
        return None;
    };
    if record != &params.first()?.name || !builtins_stand(cg) {
        return None;
    }
    let safe = steps.iter().all(|step| {
        matches!(step,
        Stmt::Let {name, mutable:false, value, ..}
        if name != record && name != "listAppend" && scalar(value,record,&list))
    });
    safe.then(|| updates(fields, record, &list).map(site))
        .flatten()
}

pub(crate) fn movable(cg: &Codegen, source: &Expr) -> bool {
    matches!(source, Expr::FieldAccess { .. }) && cg.tail.owned_inserts.contains_key(&site(source))
}

pub(crate) fn reuse(cg: &Codegen, fields: &[FieldAssignment]) -> bool {
    fields
        .iter()
        .filter_map(append)
        .any(|(source, _)| movable(cg, source))
}
