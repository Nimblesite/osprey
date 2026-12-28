//! Cascade field writes on a just-constructed object ([FLAVOR-DART-CASCADE-ASSIGN]).
//! `C(a)..f = v` is `C(a, f: v)` when `f` is an initializing formal of `C`'s
//! unnamed constructor the call leaves out, and no constructor in `C`'s chain
//! has a body or an initializer that reads `f`: nothing can observe the
//! object between its construction and the write. Only writes the cascade
//! runs before any other section fold, and only values that are names or
//! literals, whose evaluation order is unobservable.
use super::ast::{DartArg, DartExpr};
use super::hierarchy::ProjectIndex;

impl ProjectIndex {
    /// The argument label that sets `field` while constructing `class`.
    fn fresh_field_label(&self, class: &str, field: &str) -> Option<String> {
        let quiet = self.instantiated_ancestors(class).iter().all(|(cls, _)| {
            cls.unnamed_constructor().is_none_or(|ctor| {
                ctor.body.is_none() && !ctor.initializers.iter().any(|i| reads_name(i, field))
            })
        });
        let param = self.field_param(class, field)?;
        quiet.then(|| param.argument_label().to_owned())
    }
}

/// `expr` with its leading fresh-object field writes folded into the
/// constructor call, or `None` when nothing folds.
pub(super) fn fold(project: &ProjectIndex, expr: &DartExpr) -> Option<DartExpr> {
    let DartExpr::Cascade {
        target,
        section,
        pos,
    } = expr
    else {
        return None;
    };
    let inner = fold(project, target);
    let receiver = inner.as_ref().unwrap_or(target);
    fold_write(project, receiver, section).or_else(|| {
        inner.map(|target| DartExpr::Cascade {
            target: Box::new(target),
            section: section.clone(),
            pos: *pos,
        })
    })
}

fn fold_write(project: &ProjectIndex, receiver: &DartExpr, section: &DartExpr) -> Option<DartExpr> {
    let DartExpr::Call {
        callee,
        type_args,
        args,
        pos,
    } = receiver
    else {
        return None;
    };
    let (
        DartExpr::Ident(class),
        DartExpr::Assign {
            target,
            op: None,
            value,
            ..
        },
    ) = (callee.as_ref(), section)
    else {
        return None;
    };
    let DartExpr::Field { target, field } = target.as_ref() else {
        return None;
    };
    if !matches!(target.as_ref(), DartExpr::CascadeReceiver(_)) || !order_free(value) {
        return None;
    }
    let label = project.fresh_field_label(class, field)?;
    if args
        .iter()
        .any(|a| a.name.as_deref() == Some(label.as_str()))
    {
        return None;
    }
    let mut args = args.clone();
    args.push(DartArg {
        name: Some(label),
        value: value.as_ref().clone(),
    });
    Some(DartExpr::Call {
        callee: callee.clone(),
        type_args: type_args.clone(),
        args,
        pos: *pos,
    })
}

/// A value whose evaluation has no effect to reorder.
fn order_free(value: &DartExpr) -> bool {
    matches!(
        value,
        DartExpr::Ident(_)
            | DartExpr::Int(_)
            | DartExpr::Float(_)
            | DartExpr::Bool(_)
            | DartExpr::Str(_)
            | DartExpr::Null
    )
}

/// Whether `node` mentions the name `name` anywhere (conservative).
pub(super) fn reads_name(node: &impl std::fmt::Debug, name: &str) -> bool {
    first_read(node, std::iter::once(name)).is_some()
}

/// The first of `names` that `node` mentions anywhere (conservative).
pub(super) fn first_read<'n>(
    node: &impl std::fmt::Debug,
    mut names: impl Iterator<Item = &'n str>,
) -> Option<&'n str> {
    let text = format!("{node:?}");
    names.find(|name| text.contains(&format!("Ident({name:?})")))
}
