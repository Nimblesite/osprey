//! Result pattern lowering.
use super::result_text::{fused_cursor, fused_text, nullable_text, NullableText};
use super::{bind_catch_all, bind_value, emit_arm, finish_phi, match_mark, nested};
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value};
use crate::string_cursor::{cursor_read, CursorRead};
use osprey_ast::{Expr, MatchArm, Pattern};

pub(super) fn is_result_arm(p: &Pattern) -> bool {
    result_variant(p).is_some()
}

fn result_variant(pattern: &Pattern) -> Option<&str> {
    match pattern {
        Pattern::Constructor { name, .. } | Pattern::Binding(name)
            if name == "Success" || name == "Error" =>
        {
            Some(name)
        }
        _ => None,
    }
}

/// Result match. A struct-pointer Result (the uniform runtime ABI) branches on
/// its `i8` discriminant (`== 0` ⇒ Success) and binds the success arm's field to
/// the loaded payload; a bare scalar discriminant falls back to `disc >= 0`
/// (always Success), preserving the scalar's own type for the binding.
pub(super) fn gen_result_match(cg: &mut Codegen, disc: &Value, arms: &[MatchArm]) -> Result<Value> {
    // (cond, success-binding, error-binding) by Result shape.
    let (cond, succ_val, err_val) = if disc.result_inner.is_some() {
        let d = crate::result::load_disc(cg, disc);
        let c = cg.emit_reg(format!("icmp eq i8 {d}, 0"));
        // Success binds the value slot; Error binds the error payload at the
        // Result's own error type, whatever the success payload type.
        // Implements [ERR-PAYLOAD].
        let success = success_payload(cg, disc);
        let bound = (c, success, crate::result::load_error_payload(cg, disc)?);
        // Both slots are now in registers, so a freshly produced block is dead
        // here. Retiring it at the match — rather than letting the region-end
        // drop do it — keeps the release off the path after the arms, which is
        // what allows a self-call in an arm to stay in tail position.
        // `consume_fresh` only fires for a pure-scalar block, whose errmsg is
        // rodata and so outlives the release. [GC-ARC-PERCEUS]
        if arms.iter().all(|arm| is_result_arm(&arm.pattern)) {
            crate::arc::consume_fresh(cg, disc);
        }
        bound
    } else if matches!(disc.ty, LType::Str | LType::Ptr) {
        // A handle discriminant (e.g. a WHERE-constrained constructor that
        // currently always succeeds) has no numeric tag — take the Success arm
        // and bind the handle itself.
        always_success(cg, disc.clone())
    } else {
        // A scalar that is NOT a `Result` is matched under the auto-wrap rule:
        // "any value may be matched as if wrapped in `Success`"
        // ([`crate::pattern`] mirror of the checker's rule in
        // osprey-types/src/pattern.rs). So the Success arm is taken
        // UNCONDITIONALLY, exactly as the handle branch above does.
        //
        // This used to branch on `icmp sge i64 value, 0`, treating a negative
        // scalar as an Error — a negative-sentinel heuristic no builtin relies
        // on. It made `-1 ?: 99` evaluate to `99` and `abs(-1)` see `0`: a
        // SILENT wrong answer on every negative value reaching `?:`.
        // Implements [PATTERN-RESULT-AUTOWRAP].
        always_success(cg, disc.clone())
    };

    let (sl, el, end, mark, mut phi_in) = split_state(cg, &cond);
    let success = Side {
        label: &sl,
        variant: "Success",
        bound: succ_val,
    };
    emit_result_side(cg, arms, success, disc, &mut phi_in)?;
    let error = Side {
        label: &el,
        variant: "Error",
        bound: err_val,
    };
    emit_result_side(cg, arms, error, disc, &mut phi_in)?;

    finish_phi(cg, &phi_in, &end, mark)
}

/// The payload a Success arm binds. `Error { .. }` alone types none, so its
/// word is of the type the other arms have (#941).
fn success_payload(cg: &mut Codegen, disc: &Value) -> Value {
    if disc.result_inner_is_placeholder {
        return crate::result::untyped_word();
    }
    let known = disc.inferred_type.as_ref().or(disc.reified.as_ref());
    let open = known.is_some_and(crate::types::open_success);
    // An `Error` built in place gives its empty slot the type of its message.
    let built_open = open && disc.half_known().is_some();
    let mut payload = if built_open {
        crate::result::load_untyped(cg, disc)
    } else {
        crate::result::load_value(cg, disc)
    };
    payload.untyped_word = open && payload.ty == LType::I64;
    payload
}

/// A scrutinee the checker did not type as a `Result` is matched under the
/// auto-wrap rule — "any value may be matched as if wrapped in `Success`" — so
/// the Success arm always selects and binds the value itself
/// ([PATTERN-RESULT-AUTOWRAP]).
fn always_success(cg: &mut Codegen, disc: Value) -> (String, Value, Value) {
    let empty = Value::new(cg.string_constant("").operand, LType::Str);
    ("true".to_string(), disc, empty)
}

/// The join state of a two-way split on `cond`: the Success and Error blocks,
/// the exit, the arc frame mark taken before either arm runs, and the phi
/// inputs.
fn split_state(
    cg: &mut Codegen,
    cond: &str,
) -> (String, String, String, usize, Vec<(Value, String)>) {
    let (success, error, end) = cg.diamond(cond);
    (success, error, end, match_mark(cg), Vec::new())
}

/// Select the first matching variant or catch-all, preserving source order.
pub(super) fn result_arm<'a>(arms: &'a [MatchArm], variant: &'a str) -> Option<&'a MatchArm> {
    side_arms(arms, variant).next()
}

/// Every arm that may take one side of a Result, in source order.
fn side_arms<'a>(arms: &'a [MatchArm], variant: &'a str) -> impl Iterator<Item = &'a MatchArm> {
    arms.iter()
        .filter(move |arm| match result_variant(&arm.pattern) {
            Some(name) => name == variant,
            None => matches!(arm.pattern, Pattern::Wildcard | Pattern::Binding(_)),
        })
}

/// The payload pattern of a `Success`/`Error` arm that tests its payload
/// ([PATTERN-NESTED]); `None` when the arm takes every payload. Over an
/// erased payload a scalar-typed slot tests the box's descriptor
/// ([TYPE-ANY-REIFIED]), so it is refutable too.
fn refutable_payload(arm: &MatchArm, erased: bool) -> Option<&Pattern> {
    match &arm.pattern {
        Pattern::Constructor { sub_patterns, .. } => sub_patterns.first().filter(|slot| {
            !slot.is_irrefutable() || (erased && matches!(slot, Pattern::TypeAnnotated { .. }))
        }),
        _ => None,
    }
}

/// One side of a Result split: its block, variant and bound payload.
struct Side<'a> {
    label: &'a str,
    variant: &'a str,
    bound: Value,
}

/// The arms of one side, tried in order: an arm that tests its payload falls
/// through to the next when the test fails; the first that takes every
/// payload ends the chain ([PATTERN-NESTED]).
fn emit_result_side(
    cg: &mut Codegen,
    arms: &[MatchArm],
    side: Side<'_>,
    disc: &Value,
    phi_in: &mut Vec<(Value, String)>,
) -> Result<()> {
    cg.start_block(side.label);
    for arm in side_arms(arms, side.variant) {
        match refutable_payload(arm, side.bound.ty == LType::Any) {
            Some(slot) => nested::refutable_slot(cg, arm, &side.bound, slot, phi_in)?,
            None => return emit_result_body(cg, Some(arm), side.bound, Some(disc), phi_in),
        }
    }
    cg.emit("unreachable");
    Ok(())
}

/// Whether a Result match can fuse with its `listGet` scrutinee: every arm
/// is a Result arm or `_`, and none tests its payload (including type-annotated
/// arms over erased `any` payloads [TYPE-ANY-REIFIED]).
pub(super) fn fusible(arms: &[MatchArm]) -> bool {
    arms.iter().all(|arm| {
        (is_result_arm(&arm.pattern) || matches!(arm.pattern, Pattern::Wildcard))
            && refutable_payload(arm, true).is_none()
    })
}

/// `match` over a builtin `Result` constructor (`listGet`, `mapGet`,
/// `checkedAdd`, `checkedSub`, `checkedMul`) without building the `Result`
/// block: branch directly on the lookup/overflow bit and construct the failure
/// record only on the `Error` path when that arm reads it [BUILTIN-LIST-GET]
/// [ARITH-EFFECT-OPS].
///
/// `None` when the scrutinee is not one of those builtins, or when an arm
/// binds the whole `Result` or tests its payload.
pub(super) fn gen_list_get_match(
    cg: &mut Codegen,
    value: &Expr,
    arms: &[MatchArm],
) -> Result<Option<Value>> {
    if let Some(fused) = super::result_fused::try_fuse_local_try(cg, value, arms)? {
        return Ok(Some(fused));
    }
    let Expr::Call {
        function,
        arguments,
        named_arguments,
    } = value
    else {
        return Ok(None);
    };
    let mut callee = function.as_ref();
    let mut applications = Vec::new();
    while let Expr::TypeApply {
        function, position, ..
    } = callee
    {
        applications.push(*position);
        callee = function;
    }
    let builtin_name = match callee {
        Expr::Identifier(name)
            if matches!(
                name.as_str(),
                "listGet" | "mapGet" | "checkedAdd" | "checkedSub" | "checkedMul"
            ) || nullable_text(name).is_some()
                || cursor_read(name).is_some() =>
        {
            name.as_str()
        }
        _ => return Ok(None),
    };
    let text = nullable_text(builtin_name);
    let cursor = cursor_read(builtin_name);
    let arity = text
        .as_ref()
        .map(NullableText::arity)
        .or(cursor.as_ref().map(CursorRead::arity));
    let builtin = named_arguments.is_empty()
        && arguments.len() == arity.unwrap_or(2)
        && !crate::builtin_values::shadowed(cg, builtin_name);
    if !builtin || !fusible(arms) {
        return Ok(None);
    }
    if let Some(text) = text {
        return within(cg, callee, &applications, &mut |cg| {
            fused_text(cg, &text, arguments, arms)
        })
        .map(Some);
    }
    if let Some(read) = cursor {
        return within(cg, callee, &applications, &mut |cg| {
            fused_cursor(cg, &read, arguments, arms)
        })
        .map(Some);
    }
    let payload = success_type(cg, value);
    within(cg, callee, &applications, &mut |cg| match builtin_name {
        "mapGet" => fused_map_get(cg, arguments, arms, payload.as_ref()),
        "listGet" => fused_list_get(cg, arguments, arms, payload.as_ref()),
        _ => fused_checked_arith(cg, builtin_name, arguments, arms, payload.as_ref()),
    })
    .map(Some)
}

/// Run `generate` inside each generic application the callee carried,
/// outermost first, exactly as an ordinary call would be generated.
fn within(
    cg: &mut Codegen,
    callee: &Expr,
    applications: &[Option<osprey_ast::Position>],
    generate: &mut dyn FnMut(&mut Codegen) -> Result<Value>,
) -> Result<Value> {
    match applications.split_first() {
        Some((position, rest)) => crate::expr::with_application(cg, callee, *position, |cg| {
            within(cg, callee, rest, generate)
        }),
        None => generate(cg),
    }
}

/// The Success payload type the checker gave the fused call. `gen_expr` puts
/// it on the Result an unfused call builds, so a fused hit is bound with it
/// too: a field two records declare, read off an element of an untyped
/// collection, then names its record instead of being quarantined.
fn success_type(cg: &Codegen, call: &Expr) -> Option<osprey_types::Type> {
    match crate::expr::static_type(cg, call)? {
        osprey_types::Type::Con { name, args } if name == osprey_types::names::RESULT => {
            args.into_iter().next()
        }
        _ => None,
    }
    .filter(|ty| !osprey_types::has_type_var(ty))
}

/// `element` typed as the checker typed the fused call's payload, when it did.
fn typed_element(mut element: Value, payload: Option<&osprey_types::Type>) -> Value {
    if let Some(ty) = payload {
        element.inferred_type = Some(ty.clone());
    }
    element
}

pub(super) fn emit_fused_split(
    cg: &mut Codegen,
    cond: &str,
    arms: &[MatchArm],
    on_success: impl FnOnce(&mut Codegen) -> Result<Value>,
    on_failure: impl FnOnce(&mut Codegen, Option<&MatchArm>) -> Result<Value>,
) -> Result<Value> {
    let (sl, el, end, mark, mut phi_in) = split_state(cg, cond);
    cg.start_block(&sl);
    let value = on_success(cg)?;
    emit_result_body(cg, result_arm(arms, "Success"), value, None, &mut phi_in)?;
    cg.start_block(&el);
    let error = result_arm(arms, "Error");
    let reason = on_failure(cg, error)?;
    emit_result_body(cg, error, reason, None, &mut phi_in)?;
    finish_phi(cg, &phi_in, &end, mark)
}

fn guard_collection_operands(cg: &mut Codegen, arguments: &[Expr], handle: &Value) {
    if let [collection, rest @ ..] = arguments {
        let later: Vec<&Expr> = rest.iter().collect();
        crate::arc::guard_cell_before_effect(cg, collection, handle, &later);
    }
}

fn hold_collection_elem(cg: &mut Codegen, arguments: &[Expr], elem: &Value) {
    if let Some(collection) = arguments.first() {
        crate::arc::hold_cell_scrutinee(cg, collection, elem);
    }
}

fn fused_list_get(
    cg: &mut Codegen,
    arguments: &[Expr],
    arms: &[MatchArm],
    payload: Option<&osprey_types::Type>,
) -> Result<Value> {
    if let Some(table) = arguments
        .first()
        .and_then(|list| crate::const_table::of(cg, list))
    {
        return super::result_text::fused_table_get(cg, &table, arguments, arms);
    }
    let (list, index) = crate::collections::list_get_operands(cg, arguments)?;
    guard_collection_operands(cg, arguments, &list);
    let (has, raw) = crate::list_cursor::read(cg, &list, &index.operand);
    let cond = cg.emit_reg(format!("icmp ne i32 {has}, 0"));
    emit_fused_split(
        cg,
        &cond,
        arms,
        |cg| {
            let elem = typed_element(crate::collections::elem_value(cg, &list, &raw), payload);
            hold_collection_elem(cg, arguments, &elem);
            Ok(elem)
        },
        |cg, error| {
            // The record is built only for an arm that reads it: a miss in a
            // scan is otherwise as free as a hit [BUILTIN-LIST-GET].
            if error.is_some_and(reads_payload) {
                let length = crate::collections::list_length(cg, &list);
                crate::aggregate::index_out_of_bounds(cg, &index.operand, &length)
            } else {
                Ok(Value::new("null", LType::Ptr))
            }
        },
    )
}

fn fused_map_get(
    cg: &mut Codegen,
    arguments: &[Expr],
    arms: &[MatchArm],
    payload: Option<&osprey_types::Type>,
) -> Result<Value> {
    let (map, key) = crate::collections::list_get_operands(cg, arguments)?;
    guard_collection_operands(cg, arguments, &map);
    let slot = cg.hoist_slot("i64");
    let operands = [map.operand.as_str(), key.operand.as_str(), slot.as_str()];
    let has = cg.call("i32", "osprey_map_try_get", "i8*, i64, i64*", &operands);
    let cond = cg.emit_reg(format!("icmp ne i32 {has}, 0"));
    emit_fused_split(
        cg,
        &cond,
        arms,
        |cg| {
            let raw = cg.emit_reg(format!("load i64, i64* {slot}"));
            let elem = typed_element(crate::collections::map_elem_value(cg, &map, &raw), payload);
            hold_collection_elem(cg, arguments, &elem);
            Ok(elem)
        },
        |cg, _| Ok(cg.string_constant("mapGet: key not found")),
    )
}

fn checked_arith_operands(cg: &mut Codegen, arguments: &[Expr]) -> Result<(Value, Value)> {
    let [left_expr, right_expr] = arguments else {
        return Err(crate::error::CodegenError::invalid(
            "checked arithmetic expects two operands",
        ));
    };
    let saved_tail = std::mem::replace(&mut cg.tail.arm_position, false);
    let pair = (|| {
        let left = crate::expr::gen_expr(cg, left_expr)?;
        let right = crate::expr::gen_expr(cg, right_expr)?;
        Ok((left, right))
    })();
    cg.tail.arm_position = saved_tail;
    pair
}

fn fused_checked_arith(
    cg: &mut Codegen,
    name: &str,
    arguments: &[Expr],
    arms: &[MatchArm],
    payload: Option<&osprey_types::Type>,
) -> Result<Value> {
    let (left, right) = checked_arith_operands(cg, arguments)?;
    let numeric = payload
        .and_then(osprey_types::numeric::Numeric::of_type)
        .filter(|n| !n.is_float())
        .unwrap_or_else(|| crate::arithmetic::operand_numeric(&left, &right));
    let stem = match name {
        "checkedSub" => "sub",
        "checkedMul" => "mul",
        _ => "add",
    };
    let (wrapped, bad) = crate::arithmetic::wrapped_and_fault(cg, stem, numeric, left, right)?;
    let ok = cg.emit_reg(format!("xor i1 {bad}, true"));
    emit_fused_split(
        cg,
        &ok,
        arms,
        |cg| {
            let reg = cg.emit_reg(wrapped);
            Ok(typed_element(Value::new(reg, LType::Num(numeric)), payload))
        },
        |cg, error| {
            crate::effects::record_arith_trace_site(cg, "overflow");
            if error.is_some_and(reads_payload) {
                crate::aggregate::arith_fault(cg, osprey_types::names::ARITH_OVERFLOW)
            } else {
                Ok(Value::new("null", LType::Ptr))
            }
        },
    )
}

/// The arm's bindings and body in the current block. A catch-all binds the
/// whole discriminant, which a fused match does not have (`disc` is `None`)
/// and so never offers to one.
fn emit_result_body(
    cg: &mut Codegen,
    arm: Option<&MatchArm>,
    bound: Value,
    disc: Option<&Value>,
    phi_in: &mut Vec<(Value, String)>,
) -> Result<()> {
    let Some(arm) = arm else {
        cg.emit("unreachable");
        return Ok(());
    };
    emit_arm(cg, arm, phi_in, |cg| {
        if matches!(arm.pattern, Pattern::Constructor { .. }) {
            if let Some(f) = payload_binder(arm) {
                bind_value(cg, f.clone(), bound);
            }
        } else if let (false, Some(disc)) = (is_result_arm(&arm.pattern), disc) {
            bind_catch_all(cg, &arm.pattern, disc);
        }
    })
}

/// Whether the arm's body reads the payload it binds. `Error _message` binds a
/// name the body never uses, exactly like `Error`.
pub(super) fn reads_payload(arm: &MatchArm) -> bool {
    payload_binder(arm).is_some_and(|name| {
        let mut free = std::collections::BTreeSet::new();
        osprey_ast::freevars::free_idents(&arm.body, &mut free);
        free.contains(name)
    })
}

/// The name a variant arm binds its payload to: its first field, or its first
/// sub-pattern when that is a plain binding.
pub(super) fn payload_binder(arm: &MatchArm) -> Option<&String> {
    let Pattern::Constructor {
        fields,
        sub_patterns,
        ..
    } = &arm.pattern
    else {
        return None;
    };
    if sub_patterns.is_empty() {
        return fields.first();
    }
    sub_patterns.first().and_then(|pattern| match pattern {
        Pattern::Binding(name) | Pattern::TypeAnnotated { name, .. } => Some(name),
        _ => None,
    })
}
