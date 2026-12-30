//! `match` over a string builtin that answers null for "no text", without the
//! `Result` block between them [BUILTIN-STRING-FUSED].
use super::result::{emit_fused_split, reads_payload};
use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use crate::string_cursor::{cursor_read, CursorRead};
use osprey_ast::{Expr, MatchArm};

/// What the `Error` of `substring` and of `replace` says.
pub(crate) const SUBSTRING_RANGE: &str = "substring: index out of range";
pub(crate) const REPLACE_EMPTY: &str = "replace: needle must not be empty";

/// One such builtin: its runtime entry, the types of its arguments and what
/// its `Error` says.
pub(super) struct NullableText {
    entry: &'static str,
    parameters: &'static [LType],
    reason: &'static str,
}

/// The builtin called `name`, when it is one of them.
fn nullable_text(name: &str) -> Option<NullableText> {
    let (entry, parameters, reason): (_, &'static [LType], _) = match name {
        "substring" => (
            "osp_string_substring",
            &[LType::Str, LType::I64, LType::I64],
            SUBSTRING_RANGE,
        ),
        "replace" => (
            "osp_string_replace",
            &[LType::Str, LType::Str, LType::Str],
            REPLACE_EMPTY,
        ),
        _ => return None,
    };
    Some(NullableText {
        entry,
        parameters,
        reason,
    })
}

/// How many arguments the string builtin `name` takes, when [`fused_string`]
/// can call it.
pub(super) fn string_arity(name: &str) -> Option<usize> {
    nullable_text(name)
        .map(|text| text.parameters.len())
        .or_else(|| cursor_read(name).map(|read| read.arity()))
}

/// Call the string builtin `name` and branch on its answer.
pub(super) fn fused_string(
    cg: &mut Codegen,
    name: &str,
    arguments: &[Expr],
    arms: &[MatchArm],
) -> Result<Value> {
    match (nullable_text(name), cursor_read(name)) {
        (Some(text), _) => fused_text(cg, &text, arguments, arms),
        (_, Some(read)) => fused_cursor(cg, &read, arguments, arms),
        _ => Err(CodegenError::unknown(name)),
    }
}

/// Call the builtin and branch on its answer: the text itself on `Success`,
/// the reason on `Error`, and only when that arm reads it.
fn fused_text(
    cg: &mut Codegen,
    text: &NullableText,
    arguments: &[Expr],
    arms: &[MatchArm],
) -> Result<Value> {
    let saved_tail = std::mem::replace(&mut cg.tail.arm_position, false);
    let called = crate::strings::nullable_text_call(cg, text.entry, text.parameters, arguments);
    cg.tail.arm_position = saved_tail;
    let answer = Value::new(called?, LType::Str);
    let cond = cg.emit_reg(format!("icmp ne i8* {}, null", answer.operand));
    emit_fused_split(
        cg,
        &cond,
        arms,
        |cg| {
            // Owned inside the arm, so an arm that is the text itself hands
            // it on without a retain.
            crate::arc::own(cg, &answer);
            Ok(answer.clone())
        },
        |cg, error| {
            Ok(if error.is_some_and(reads_payload) {
                cg.string_constant(text.reason)
            } else {
                Value::new("null", LType::Str)
            })
        },
    )
}

/// Read a byte or code point and branch on whether there is one.
fn fused_cursor(
    cg: &mut Codegen,
    read: &CursorRead,
    arguments: &[Expr],
    arms: &[MatchArm],
) -> Result<Value> {
    let saved_tail = std::mem::replace(&mut cg.tail.arm_position, false);
    let called = read.call(cg, arguments);
    cg.tail.arm_position = saved_tail;
    let (number, found, message) = called?;
    emit_fused_split(cg, &found, arms, |_| Ok(number), |_, _| Ok(message))
}

/// `listGet` on a list whose every word is known while compiling.
pub(super) fn fused_table_get(
    cg: &mut Codegen,
    table: &crate::const_table::ConstTable,
    arguments: &[Expr],
    arms: &[MatchArm],
) -> Result<Value> {
    let index = crate::collections::boxed_arg(cg, arguments, 1)?;
    let cond = table.has(cg, &index.operand);
    emit_fused_split(
        cg,
        &cond,
        arms,
        |cg| Ok(table.word(cg, &index.operand)),
        |cg, error| {
            if error.is_some_and(reads_payload) {
                let length = table.count.to_string();
                crate::aggregate::index_out_of_bounds(cg, &index.operand, &length)
            } else {
                Ok(Value::new("null", LType::Ptr))
            }
        },
    )
}
