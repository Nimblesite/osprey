//! A record built again from its own fields is an update of it [MEM-REUSE-VARIANT].
//!
//! `State { count: wrapAdd(s.count, 1), total: s.total }` names every field of
//! `s`'s type and reads `s` only through its fields, so it means what
//! `s { count: wrapAdd(s.count, 1) }` means, and takes the same path: the block
//! of an `s` nothing else holds is written in place [MEM-REUSE-WHEN].
use super::Codegen;
use crate::builder::CtorView;
use osprey_ast::{AstNode, Expr, FieldAssignment};

/// How the fields of one constructor read the records in scope.
#[derive(Default)]
struct Uses<'a> {
    /// `(record, field)` of each `record.field` read.
    parts: Vec<(&'a str, &'a str)>,
    /// Names read whole.
    whole: Vec<&'a str>,
    /// A form whose reads this walk does not follow: no rewrite.
    opaque: bool,
}

impl<'a> Uses<'a> {
    fn visit(&mut self, value: &'a Expr) {
        match value {
            Expr::Integer(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) => {}
            Expr::Identifier(name) => self.whole.push(name),
            Expr::FieldAccess { target, field } => match target.as_ref() {
                Expr::Identifier(record) => self.parts.push((record, field)),
                _ => self.opaque = true,
            },
            Expr::Binary { left, right, .. } => {
                self.visit(left);
                self.visit(right);
            }
            Expr::Unary { operand, .. } => self.visit(operand),
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } if named_arguments.is_empty() && named(function) => {
                for argument in arguments {
                    self.visit(argument);
                }
            }
            _ => self.opaque = true,
        }
    }
}

/// Whether a call's function is a name, with or without type arguments.
fn named(function: &Expr) -> bool {
    match function {
        Expr::Identifier(_) => true,
        Expr::TypeApply { function, .. } => named(function),
        _ => false,
    }
}

/// Whether `field: value` copies that field of `record` unchanged.
fn kept(field: &FieldAssignment, record: &str) -> bool {
    matches!(&field.value, Expr::FieldAccess { target, field: read }
        if *read == field.name && matches!(target.as_ref(), Expr::Identifier(name) if name == record))
}

/// Whether the new value of a changed field leaves `record` free to be written
/// over: a field that is no managed pointer may read anything of it, and a
/// pointer field may read only fields that are none. A pointer field that
/// feeds a new pointer keeps the constructor's own path, where the old record
/// can be let go before the new value is made.
fn settles(view: &CtorView, field: &FieldAssignment, record: &str) -> bool {
    let pointer = |name: &str| {
        let slot = view.fields.iter().find(|(declared, _)| declared == name);
        slot.is_none_or(|(_, ty)| ty.is_managed_ptr())
    };
    let mut uses = Uses::default();
    uses.visit(&field.value);
    let mut read = uses.parts.iter().filter(|(owner, _)| *owner == record);
    !pointer(&field.name) || !read.any(|(_, part)| pointer(part))
}

/// The record this constructor rebuilds, and the fields it changes: `Some`
/// when the fields name every field of the non-generic record `name` and one
/// binding that `typed` says is of that type is read only as `binding.field`.
fn shape<'a>(
    cg: &Codegen,
    name: &str,
    fields: &'a [FieldAssignment],
    typed: &dyn Fn(&str) -> bool,
) -> Option<(&'a str, Vec<FieldAssignment>)> {
    let view = cg.ctor_layout(name).filter(|view| view.owner_is_record)?;
    let complete = fields.len() == view.fields.len() && cg.ctor_type_params(name).is_empty();
    let mut uses = Uses::default();
    for field in fields {
        uses.visit(&field.value);
    }
    if !(crate::arc::reuses(cg) && complete && view.owner == name) || uses.opaque {
        return None;
    }
    let rebuilt = |record: &str| {
        let mut changed = fields.iter().filter(|field| !kept(field, record));
        !uses.whole.contains(&record)
            && typed(record)
            && fields.iter().any(|field| !kept(field, record))
            && changed.all(|field| settles(&view, field, record))
    };
    let record = *uses
        .parts
        .iter()
        .map(|(record, _)| record)
        .find(|record| rebuilt(record))?;
    let changed = fields.iter().filter(|field| !kept(field, record)).cloned();
    Some((record, changed.collect()))
}

/// [`shape`] for the bindings in scope where the constructor is lowered.
pub(crate) fn as_update<'a>(
    cg: &Codegen,
    name: &str,
    fields: &'a [FieldAssignment],
) -> Option<(&'a str, Vec<FieldAssignment>)> {
    let typed = |record: &str| {
        let owner = cg.lookup(record).and_then(|value| value.osp_ty);
        owner.as_deref() == Some(name)
    };
    shape(cg, name, fields, &typed)
}

/// Whether the function body under `node` rebuilds its parameter `name`, a
/// record of type `owner`: such a function owns that parameter, as one that
/// updates it does [MEM-REUSE-WHEN]. A nested closure is a function of its own.
pub(crate) fn rebuilds(cg: &Codegen, node: AstNode<'_>, name: &str, owner: &str) -> bool {
    let here = match node {
        AstNode::Expression(Expr::Lambda { .. }) => return false,
        AstNode::Expression(Expr::TypeConstructor {
            name: made, fields, ..
        }) => {
            let found = shape(cg, made, fields, &|record| record == name && made == owner);
            found.is_some_and(|(record, _)| record == name)
        }
        _ => false,
    };
    let mut below = false;
    node.for_each_child(|child| below = below || rebuilds(cg, child, name, owner));
    here || below
}
