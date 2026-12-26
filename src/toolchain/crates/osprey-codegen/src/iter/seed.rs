//! What a fold starts from.

use super::{callback, Callback};
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value};
use osprey_ast::Expr;

/// The seed at the type of the whole fold.
pub(super) fn initial_value(
    cg: &mut Codegen,
    args: &[Expr],
    numeric: Option<osprey_types::numeric::Numeric>,
) -> Result<Value> {
    let initial = crate::expr::gen_expr(cg, super::nth(args, 1)?)?;
    match numeric {
        Some(n) if matches!(initial.ty, LType::Num(_)) => {
            crate::cast::coerce_to(cg, initial, LType::Num(n))
        }
        // The steps of a fold that starts from an `Error` succeed into its empty slot.
        _ => {
            let ty = cg.expression_type.clone();
            crate::result::relaid_placeholder(cg, initial, ty.as_ref())
        }
    }
}

/// The accumulator template, tagged with the element its callback inferred.
/// An empty `Map()`/`List()` seed names no element, yet the template re-tags
/// the accumulator at every step and at the end: a fold stepped by a lambda
/// that alone fixes the value type read a stored list as an integer word
/// (`mapGet(m, p) ?: []` — "match arms disagree on type") and returned a map
/// whose strings came back as numbers [BUILTIN-LIST-FOLD].
pub(super) fn typed_seed(cg: &Codegen, mut seed: Value, combine: &Callback) -> Value {
    let bare = matches!(
        seed.osp_ty.as_deref(),
        Some(crate::collections::MAP_OWNER | crate::collections::LIST_OWNER)
    );
    let inferred =
        callback::param_type(cg, combine, 0).and_then(|ty| crate::types::owner_name(&cg.prog, &ty));
    if let (true, Some(owner)) = (bare, inferred) {
        seed.osp_ty = Some(owner);
    }
    seed
}
