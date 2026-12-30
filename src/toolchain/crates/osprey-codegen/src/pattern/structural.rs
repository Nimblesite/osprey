//! Structural pattern lowering.
use super::{bind_value, emit_arm, finish_phi, match_state, nested, take_catch_all};
use crate::aggregate::RecordShape;
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value};
use osprey_ast::{MatchArm, Pattern};

/// Structural-pattern match ([PATTERN-STRUCTURAL], [PATTERN-TUPLE]). Three
/// scrutinee shapes:
///   * an erased box ([`LType::Any`]) — arms select by descriptor identity
///     against the compile-time candidate set;
///   * a concrete record handle — the first well-typed structural arm always
///     selects, statically;
///   * any other representation (an `any`-typed binding still carrying its
///     concrete scalar form) — every field-naming arm declines and the
///     catch-all takes it.
pub(super) fn gen_structural_match(
    cg: &mut Codegen,
    disc: &Value,
    arms: &[MatchArm],
) -> Result<Value> {
    if disc.ty == LType::Any {
        return super::erased::gen_erased_match(cg, disc, arms);
    }
    let record = (disc.ty == LType::Ptr)
        .then(|| crate::aggregate::record_of(cg, disc))
        .flatten();
    let (end, mut phi_in, _, mark) = match_state(cg, arms);
    let mut closed = false;
    for arm in arms {
        closed = structural_arm(cg, disc, record.as_ref(), arm, &mut phi_in)?;
        if closed {
            break;
        }
    }
    if !closed {
        cg.emit("unreachable");
    }
    finish_phi(cg, &phi_in, &end, mark)
}

/// Emit one arm. Whether it takes every value that reaches it, so no later arm runs.
fn structural_arm(
    cg: &mut Codegen,
    disc: &Value,
    record: Option<&RecordShape>,
    arm: &MatchArm,
    phi_in: &mut Vec<(Value, String)>,
) -> Result<bool> {
    match (&arm.pattern, record) {
        (pattern, Some(_)) if can_fail(pattern) => {
            nested::refutable_arm(cg, arm, disc, phi_in)?;
            return Ok(false);
        }
        (Pattern::Structural { fields, open }, Some(record))
            if row_selects(&osprey_ast::row_binders(fields), *open, &record.fields) =>
        {
            emit_arm(cg, arm, phi_in, |cg| {
                bind_row_statically(cg, disc, record, fields);
            })?;
        }
        (Pattern::Structural { .. }, _) => return Ok(false), // can never select
        _ => take_catch_all(cg, arm, disc, phi_in)?,
    }
    Ok(true)
}

/// Whether the next arm can run after this one: a slot tests its field
/// ([PATTERN-NESTED]), or the arm names the record's constructor (#1010).
fn can_fail(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Structural { .. } => !nested::is_flat(pattern),
        _ => matches!(pattern, Pattern::Constructor { .. }),
    }
}

/// Whether a structural arm selects this concrete layout: an open pattern
/// needs its named fields present, a closed one the exact row ([TYPE-ROW]).
pub(super) fn row_selects(
    fields: &[(String, String)],
    open: bool,
    layout: &[(String, LType)],
) -> bool {
    let present = |f: &str| layout.iter().any(|(n, _)| n == f);
    fields.iter().all(|(f, _)| present(f)) && (open || fields.len() == layout.len())
}

/// Bind a structural arm's fields straight off a concrete record block — the
/// binder takes the DECLARED slot type, exactly as the checker typed it.
pub(super) fn bind_row_statically(
    cg: &mut Codegen,
    disc: &Value,
    record: &RecordShape,
    fields: &[(String, Pattern)],
) {
    for (fname, slot) in fields {
        let binder = slot.slot_binder();
        if binder.is_empty() {
            continue;
        }
        if let Some(value) = row_field(cg, disc, record, fname) {
            bind_value(cg, binder.to_owned(), value);
        }
    }
}

/// One field of a concrete record, at the type the checker gave it; `None`
/// when the layout has no such field.
pub(super) fn row_field(
    cg: &mut Codegen,
    disc: &Value,
    record: &RecordShape,
    fname: &str,
) -> Option<Value> {
    let (idx, fty) = record
        .fields
        .iter()
        .enumerate()
        .find_map(|(i, (n, t))| (n == fname).then_some((i, *t)))?;
    let src = cg.emit_reg(format!(
        "bitcast i8* {} to {}*",
        disc.operand, record.struct_ty
    ));
    let loaded =
        crate::aggregate::load_record_field(cg, &record.owner, &record.struct_ty, &src, idx, fty);
    Some(crate::aggregate::read_field(
        cg,
        disc,
        Value::new(loaded, fty),
        &record.owner,
        fname,
    ))
}

/// Capture each named field of a matched candidate row: slot index comes from
/// THAT row's layout order, and each loaded `any` child box is matched against
/// its field sub-pattern — testing type annotations, literals, nested rows, or
/// alternatives and jumping to `failed` on mismatch (OF-18, #555).
pub(super) fn capture_row_children(
    cg: &mut Codegen,
    payload: &str,
    row: &[String],
    fields: &[(String, Pattern)],
    failed: &str,
) -> Result<Vec<nested::Capture>> {
    let row_ty = crate::anybox::row_block_ty(row.len());
    let block = cg.emit_reg(format!("inttoptr i64 {payload} to {row_ty}*"));
    let mut captured = Vec::new();
    for (fname, slot) in fields {
        if matches!(slot, Pattern::Wildcard) {
            continue;
        }
        let Some(idx) = row.iter().position(|n| n == fname) else {
            continue;
        };
        let child = crate::aggregate::load_field(cg, &row_ty, &block, idx, LType::Any);
        captured.extend(nested::capture(
            cg,
            Value::new(child, LType::Any),
            slot,
            failed,
        )?);
    }
    Ok(captured)
}
