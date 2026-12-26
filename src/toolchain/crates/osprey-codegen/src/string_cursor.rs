//! Reading one byte or code point of a string [BUILTIN-STRING-CURSOR].
use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use osprey_ast::Expr;

/// One such builtin: its runtime entry and the types of its arguments. The
/// entry writes the number and answers its message, null when all went well.
pub(crate) struct CursorRead {
    entry: &'static str,
    parameters: &'static [LType],
}

/// The builtin called `name`, when it is one of them.
pub(crate) fn cursor_read(name: &str) -> Option<CursorRead> {
    let (entry, parameters): (_, &'static [LType]) = match name {
        "byteAt" => ("osp_string_byte_at", &[LType::Str, LType::I64]),
        "codePointAt" => ("osp_string_codepoint_at", &[LType::Str, LType::I64]),
        "codePointWidth" => ("osp_string_codepoint_width", &[LType::I64]),
        _ => return None,
    };
    Some(CursorRead { entry, parameters })
}

impl CursorRead {
    /// How many arguments a call must give.
    pub(crate) fn arity(&self) -> usize {
        self.parameters.len()
    }

    /// Call the entry: the number, whether there is one, and the message.
    pub(crate) fn call(&self, cg: &mut Codegen, args: &[Expr]) -> Result<(Value, String, Value)> {
        let (mut ops, params) = crate::strings::typed_args_for_types(cg, self.parameters, args)?;
        let slot = cg.hoist_slot("i64");
        cg.emit(format!("store i64 0, i64* {slot}"));
        ops.push(slot.clone());
        let ops: Vec<&str> = ops.iter().map(String::as_str).collect();
        let message = cg.call("i8*", self.entry, &format!("{params}, i64*"), &ops);
        let number = cg.emit_reg(format!("load i64, i64* {slot}"));
        let found = cg.emit_reg(format!("icmp eq i8* {message}, null"));
        Ok((
            Value::new(number, LType::I64),
            found,
            Value::new(message, LType::Str),
        ))
    }
}

/// The builtin as a `Result` of its own, for a caller that keeps it.
pub(crate) fn unfused(cg: &mut Codegen, name: &str, args: &[Expr]) -> Result<Value> {
    let read = cursor_read(name)
        .ok_or_else(|| CodegenError::invalid(format!("{name} reads no cursor")))?;
    let (number, found, message) = read.call(cg, args)?;
    let disc = cg.emit_reg(format!("select i1 {found}, i8 0, i8 1"));
    crate::result::make_result(cg, number, LType::I64, &disc, &message.operand)
}
