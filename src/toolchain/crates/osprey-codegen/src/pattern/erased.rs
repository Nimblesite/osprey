//! Narrowing an erased box ([TYPE-ANY], [TYPE-ANY-REIFIED]).
//!
//! A structural arm tests the box's descriptor against each declared
//! candidate row; a literal or type-annotated arm tests it against the
//! descriptor of that arm's type, and only then reads the payload word at
//! that type. No arm ever reads a payload its descriptor has not proved.
use super::nested::{guard, Capture};
use super::{close_chain, finish_checked_arm, finish_phi, literal::gen_eq, match_state};
use crate::anybox::{candidate_rows, desc_operand, descriptor, open_box, DescKey, Family, Open};
use crate::builder::Codegen;
use crate::error::CodegenError;
use crate::error::Result;
use crate::llty::Value;
use osprey_ast::{Expr, MatchArm, Pattern};
use osprey_types::Type;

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
                    let captured =
                        super::structural::capture_row_children(cg, &payload, &row, fields, &next)?;
                    finish_checked_arm(cg, arm, &mut phi_in, &next, false, |cg| {
                        super::nested::bind(cg, captured)
                    })?;
                }
            }
            pattern if is_checked(pattern) => {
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

/// Capture a checked arm over an erased box, jumping to `failed` when the
/// descriptor names another type or the literal differs; `None` when
/// `pattern` is not a checked arm.
pub(super) fn capture_checked(
    cg: &mut Codegen,
    boxed: &Value,
    pattern: &Pattern,
    failed: &str,
) -> Result<Option<Vec<Capture>>> {
    if !is_checked(pattern) {
        return Ok(None);
    }
    let value = tested_value(cg, boxed, pattern, failed)?;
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

/// A literal arm and a type-annotated arm are the checked arms.
fn is_checked(pattern: &Pattern) -> bool {
    matches!(pattern, Pattern::TypeAnnotated { .. }) || literal_type(pattern).is_some()
}

/// The box's payload at the arm's type, reached only once its descriptor has
/// proved that type.
fn tested_value(cg: &mut Codegen, boxed: &Value, pattern: &Pattern, failed: &str) -> Result<Value> {
    if let Some(family) = arm_family(cg, pattern) {
        guard_family(cg, boxed, &family, failed)?;
        return Ok(boxed.clone());
    }
    let ty = arm_type(cg, pattern)?;
    cast(cg, boxed, &ty, failed)
}

/// The family an arm tests, when its annotation names a generic type without
/// its type arguments.
fn arm_family(cg: &Codegen, pattern: &Pattern) -> Option<Family> {
    let Pattern::TypeAnnotated { ty, .. } = pattern else {
        return None;
    };
    let written = osprey_types::ProgramTypes::written_type(ty);
    crate::anybox::family_of(cg, &written)
}

/// Jump to `failed` unless the box holds a value of `family`
/// ([TYPE-ANY-FAMILY]). The value stays erased: its type arguments are not
/// tested.
fn guard_family(cg: &mut Codegen, boxed: &Value, family: &Family, failed: &str) -> Result<()> {
    let (desc_ptr, _) = open_box(cg, boxed);
    let proved = match family {
        Family::Kind(kind) => {
            let found = crate::anybox::load_kind(cg, &desc_ptr);
            cg.emit_reg(format!("icmp eq i64 {found}, {kind}"))
        }
        Family::Row(names) => desc_is(cg, &desc_ptr, &DescKey::Row(names.clone()))?,
    };
    guard(cg, &proved, failed);
    Ok(())
}

/// The value of type `ty` a box holds, jumping to `failed` when it holds
/// any other type. An `any` is the box itself.
pub(super) fn cast(cg: &mut Codegen, boxed: &Value, ty: &Type, failed: &str) -> Result<Value> {
    if ty.is_named(osprey_types::names::ANY) {
        return Ok(boxed.clone());
    }
    if crate::anybox::is_unfilled(ty) {
        // No value has the type, so the arm never selects one.
        guard(cg, "false", failed);
        return Ok(crate::result::untyped_word());
    }
    if let Some((name, fields)) = super::erased_record::record_parts(cg, ty) {
        return super::erased_record::cast_record(cg, boxed, (&name, &fields), failed);
    }
    let untagged = || CodegenError::invalid(format!("no type tag names the arm type `{ty}`"));
    let key = crate::anybox::key_of_type(cg, ty).ok_or_else(untagged)?;
    let (desc_ptr, payload) = open_box(cg, boxed);
    let proved = proved_by(cg, &desc_ptr, &key, ty)?;
    if super::erased_result::is_result(ty) {
        let exact = (proved.as_str(), payload.as_str(), &key);
        return super::erased_result::exact_or_open(cg, boxed, exact, ty, failed);
    }
    match crate::anybox::open_key(cg, ty) {
        Some(open) => guard_or_open(cg, (&desc_ptr, &proved), &payload, &open, failed)?,
        None => guard(cg, &proved, failed),
    }
    Ok(payload_value(cg, &key, &payload, ty))
}

/// `desc_ptr` is the descriptor of `key`, or of a partly known type that
/// `ty` fills ([TYPE-ANY-REIFIED]).
fn proved_by(cg: &mut Codegen, desc_ptr: &str, key: &DescKey, ty: &Type) -> Result<String> {
    let mut proved = desc_is(cg, desc_ptr, key)?;
    for open in crate::anybox::filled_by(cg, ty)? {
        let is = desc_is(cg, desc_ptr, &open)?;
        proved = cg.emit_reg(format!("or i1 {proved}, {is}"));
    }
    Ok(proved)
}

/// The payload word read at the type its descriptor proved.
pub(super) fn payload_value(cg: &mut Codegen, key: &DescKey, payload: &str, ty: &Type) -> Value {
    if let Some(scalar) = crate::anybox::scalar_ltype(key) {
        return crate::conv::unbox_from_i64(cg, payload, scalar);
    }
    let proto = crate::anybox::prototype(cg, ty);
    crate::anybox::restore(cg, payload, &proto)
}

/// Jump to `failed` unless `desc_ptr` is the descriptor of `key`.
pub(super) fn guard_desc(
    cg: &mut Codegen,
    desc_ptr: &str,
    key: &DescKey,
    failed: &str,
) -> Result<()> {
    let proved = desc_is(cg, desc_ptr, key)?;
    guard(cg, &proved, failed);
    Ok(())
}

/// Pass when the descriptor is the arm's own, or when it is the family's
/// open descriptor and the value's runtime state proves the arm's type.
fn guard_or_open(
    cg: &mut Codegen,
    (desc_ptr, proved): (&str, &str),
    payload: &str,
    open: &Open,
    failed: &str,
) -> Result<()> {
    let passed = cg.fresh_label();
    let unproved = cg.fresh_label();
    cg.emit(format!(
        "br i1 {proved}, label %{passed}, label %{unproved}"
    ));
    cg.start_block(&unproved);
    let (Open::Empty(key, _) | Open::Variants(key, _)) = open;
    let is_open = desc_is(cg, desc_ptr, key)?;
    guard(cg, &is_open, failed);
    let fits = open_fits(cg, payload, open);
    guard(cg, &fits, failed);
    cg.emit(format!("br label %{passed}"));
    cg.start_block(&passed);
    Ok(())
}

/// The runtime fact an open descriptor leaves to test: an empty collection,
/// or a variant that carries no type parameter.
fn open_fits(cg: &mut Codegen, payload: &str, open: &Open) -> String {
    match open {
        Open::Empty(_, length) => {
            let handle = cg.emit_reg(format!("inttoptr i64 {payload} to i8*"));
            let count = cg.call("i64", length, "i8*", &[&handle]);
            cg.emit_reg(format!("icmp eq i64 {count}, 0"))
        }
        Open::Variants(_, tags) => {
            let block = cg.emit_reg(format!("inttoptr i64 {payload} to i64*"));
            let tag = cg.emit_reg(format!("load i64, i64* {block}"));
            tags.iter().fold("false".to_string(), |any, wanted| {
                let is = cg.emit_reg(format!("icmp eq i64 {tag}, {wanted}"));
                cg.emit_reg(format!("or i1 {any}, {is}"))
            })
        }
    }
}

/// `desc_ptr` is the descriptor of `key`.
fn desc_is(cg: &mut Codegen, desc_ptr: &str, key: &DescKey) -> Result<String> {
    let global = descriptor(cg, key)?;
    Ok(cg.emit_reg(format!("icmp eq i8* {desc_ptr}, {}", desc_operand(&global))))
}

/// The type a checked arm tests the box for.
fn arm_type(cg: &Codegen, pattern: &Pattern) -> Result<Type> {
    match pattern {
        Pattern::TypeAnnotated { ty, .. } => annotated_type(cg, ty),
        _ => literal_type(pattern)
            .map(|name| Type::con(name, Vec::new()))
            .ok_or_else(|| CodegenError::invalid("unchecked arm over an erased `any`")),
    }
}

/// The type an annotation names. One that names a type parameter reads the
/// type the call in force gave it, and a type of its own where the call left it
/// open ([TYPE-ANY-REIFIED]).
fn annotated_type(cg: &Codegen, annotation: &osprey_ast::TypeExpr) -> Result<Type> {
    let function = cg.source_function.as_deref();
    let Some(applied) = cg.prog.arm_type(function, annotation) else {
        return Ok(cg.prog.annotation_type(annotation));
    };
    Ok(cg.prog.canonical_type(crate::anybox::unfilled(applied)))
}

fn literal_type(pattern: &Pattern) -> Option<&'static str> {
    let Pattern::Literal(literal) = pattern else {
        return None;
    };
    Some(match literal.as_ref() {
        Expr::Integer(_) => osprey_types::names::INT,
        Expr::Float(_) => osprey_types::names::FLOAT,
        Expr::Str(_) => osprey_types::names::STRING,
        Expr::Bool(_) => osprey_types::names::BOOL,
        _ => return None,
    })
}
