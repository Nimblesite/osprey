//! Structural pattern lowering.
use super::{bind_value, emit_arm, finish_phi, match_state, nested, take_catch_all};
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
    let record = disc
        .osp_ty
        .as_deref()
        .filter(|_| disc.ty == LType::Ptr)
        .and_then(|o| cg.record_layout(o).map(|(ty, fs)| (o.to_string(), ty, fs)));
    let (end, mut phi_in, _, mark) = match_state(cg, arms);
    let mut closed = false;
    for arm in arms {
        match (&arm.pattern, &record) {
            (Pattern::Structural { .. }, Some(_)) if !nested::is_flat(&arm.pattern) => {
                // A slot that tests its field can fail: the next arm runs
                // ([PATTERN-NESTED]).
                nested::refutable_arm(cg, arm, disc, &mut phi_in)?;
            }
            // So can an arm that names the record's constructor (#1010).
            (Pattern::Constructor { .. }, Some(_)) => {
                nested::refutable_arm(cg, arm, disc, &mut phi_in)?;
            }
            (Pattern::Structural { fields, open }, Some((owner, struct_ty, layout)))
                if row_selects(&osprey_ast::row_binders(fields), *open, layout) =>
            {
                emit_arm(cg, arm, &mut phi_in, |cg| {
                    bind_row_statically(cg, disc, owner, struct_ty, layout, fields);
                })?;
                closed = true;
                break;
            }
            (Pattern::Structural { .. }, _) => {} // can never select — skip
            _ => {
                take_catch_all(cg, arm, disc, &mut phi_in)?;
                closed = true;
                break;
            }
        }
    }
    if !closed {
        cg.emit("unreachable");
    }
    finish_phi(cg, &phi_in, &end, mark)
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
    owner: &str,
    struct_ty: &str,
    layout: &[(String, LType)],
    fields: &[(String, Pattern)],
) {
    let record = Record {
        disc,
        owner,
        struct_ty,
        layout,
    };
    for (fname, slot) in fields {
        let binder = slot.slot_binder();
        if binder.is_empty() {
            continue;
        }
        if let Some(value) = row_field(cg, record, fname) {
            bind_value(cg, binder.to_owned(), value);
        }
    }
}

/// A concrete record scrutinee and its layout.
#[derive(Clone, Copy)]
pub(super) struct Record<'a> {
    pub(super) disc: &'a Value,
    pub(super) owner: &'a str,
    pub(super) struct_ty: &'a str,
    pub(super) layout: &'a [(String, LType)],
}

/// One field of a concrete record, at the type the checker gave it; `None`
/// when the layout has no such field.
pub(super) fn row_field(cg: &mut Codegen, record: Record<'_>, fname: &str) -> Option<Value> {
    let (idx, fty) = record
        .layout
        .iter()
        .enumerate()
        .find_map(|(i, (n, t))| (n == fname).then_some((i, *t)))?;
    let src = cg.emit_reg(format!(
        "bitcast i8* {} to {}*",
        record.disc.operand, record.struct_ty
    ));
    let loaded =
        crate::aggregate::load_record_field(cg, record.owner, record.struct_ty, &src, idx, fty);
    Some(crate::aggregate::read_field(
        cg,
        record.disc,
        Value::new(loaded, fty),
        record.owner,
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
