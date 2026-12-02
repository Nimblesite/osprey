//! Narrowing an erased box ([TYPE-ANY], [TYPE-ANY-SCALAR-ARMS]).
//!
//! A structural arm tests the box's descriptor against each declared
//! candidate row; a literal or scalar-annotated arm tests it against that
//! scalar's descriptor, and only then reads the payload word at that scalar's
//! type. No arm ever reads a payload its descriptor has not proved.
use super::nested::{guard, Capture};
use super::{close_chain, emit_arm, finish_phi, literal::gen_eq, match_state};
use crate::anybox::{candidate_rows, desc_operand, descriptor, open_box, DescKey};
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value};
use osprey_ast::{Expr, MatchArm, Pattern};

/// Every arm over an erased box, in order; the checker requires a catch-all,
/// so control never falls out of the chain.
pub(super) fn gen_erased_match(cg: &mut Codegen, disc: &Value, arms: &[MatchArm]) -> Result<Value> {
    let (desc_ptr, payload) = open_box(cg, disc);
    let (end, mut phi_in, _, mark) = match_state(cg, arms);
    for arm in arms {
        match &arm.pattern {
            Pattern::Structural { fields, open } => {
                let names: Vec<String> = fields.iter().map(|(f, _)| f.clone()).collect();
                for row in candidate_rows(cg, &names, *open) {
                    let cond = desc_is(cg, &desc_ptr, &DescKey::Row(row.clone()))?;
                    let next = cg.open_guard(&cond);
                    emit_arm(cg, arm, &mut phi_in, |cg| {
                        super::structural::bind_row_children(cg, &payload, &row, fields);
                    })?;
                    cg.start_block(&next);
                }
            }
            pattern if scalar_arm(pattern).is_some() => {
                super::nested::refutable_arm(cg, arm, disc, &mut phi_in)?;
            }
            pattern => {
                let unchecked = "unchecked arm over an erased `any`";
                close_chain(cg, pattern, arm, disc, &mut phi_in, unchecked)?;
                return finish_phi(cg, &phi_in, &end, mark);
            }
        }
    }
    cg.emit("unreachable");
    finish_phi(cg, &phi_in, &end, mark)
}

/// Capture a checked scalar arm over an erased box, jumping to `failed` when
/// the descriptor names another shape or the literal differs; `None` when
/// `pattern` is not a checked scalar arm.
pub(super) fn capture_scalar(
    cg: &mut Codegen,
    boxed: &Value,
    pattern: &Pattern,
    failed: &str,
) -> Result<Option<Vec<Capture>>> {
    let Some((key, ty)) = scalar_arm(pattern) else {
        return Ok(None);
    };
    let (desc_ptr, payload) = open_box(cg, boxed);
    let proved = desc_is(cg, &desc_ptr, &key)?;
    guard(cg, &proved, failed);
    let value = crate::conv::unbox_from_i64(cg, &payload, ty);
    Ok(Some(match pattern {
        Pattern::Literal(literal) => {
            let equal = gen_eq(cg, &value, literal)?;
            guard(cg, &equal, failed);
            Vec::new()
        }
        Pattern::TypeAnnotated { name, .. } => vec![Capture::Value(name.clone(), value)],
        _ => Vec::new(),
    }))
}

/// `desc_ptr` is the descriptor of `key`.
fn desc_is(cg: &mut Codegen, desc_ptr: &str, key: &DescKey) -> Result<String> {
    let global = descriptor(cg, key)?;
    Ok(cg.emit_reg(format!("icmp eq i8* {desc_ptr}, {}", desc_operand(&global))))
}

/// The descriptor and payload type a checked scalar arm tests for.
fn scalar_arm(pattern: &Pattern) -> Option<(DescKey, LType)> {
    let name = match pattern {
        Pattern::Literal(literal) => match literal.as_ref() {
            Expr::Integer(_) => "int",
            Expr::Float(_) => "float",
            Expr::Str(_) => "string",
            Expr::Bool(_) => "bool",
            _ => return None,
        },
        Pattern::TypeAnnotated { ty, .. } if ty.generic_params.is_empty() => ty.name.as_str(),
        _ => return None,
    };
    Some(match name {
        "int" => (DescKey::Int, LType::I64),
        "float" => (DescKey::Float, LType::F64),
        "string" => (DescKey::Str, LType::Str),
        "bool" => (DescKey::Bool, LType::I1),
        _ => return None,
    })
}
