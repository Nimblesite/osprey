//! Reading one byte or code point of a string [BUILTIN-STRING-CURSOR].
use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use osprey_ast::Expr;

/// The runtime entry of `byteAt`.
const BYTE_AT: &str = "osp_string_byte_at";

/// One such builtin: its runtime entry and the types of its arguments. The
/// entry writes the number and answers its message, null when all went well.
pub(crate) struct CursorRead {
    entry: &'static str,
    parameters: &'static [LType],
}

/// The builtin called `name`, when it is one of them.
pub(crate) fn cursor_read(name: &str) -> Option<CursorRead> {
    let (entry, parameters): (_, &'static [LType]) = match name {
        "byteAt" => (BYTE_AT, &[LType::Str, LType::I64]),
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
        let (ops, params) = crate::strings::typed_args_for_types(cg, self.parameters, args)?;
        let (number, message) = match length_slot(cg, self.entry, &ops) {
            Some((text, index, length)) => read_near(cg, &text, &index, &length, |cg| {
                self.read_far(cg, &ops, &params)
            }),
            None => self.read_far(cg, &ops, &params),
        };
        let found = cg.emit_reg(format!("icmp eq i8* {message}, null"));
        Ok((
            Value::new(number, LType::I64),
            found,
            Value::new(message, LType::Str),
        ))
    }

    /// Ask the runtime for the number and the message.
    fn read_far(&self, cg: &mut Codegen, ops: &[String], params: &str) -> (String, String) {
        let slot = cg.hoist_slot("i64");
        cg.emit(format!("store i64 0, i64* {slot}"));
        let mut ops: Vec<&str> = ops.iter().map(String::as_str).collect();
        ops.push(&slot);
        let message = cg.call("i8*", self.entry, &format!("{params}, i64*"), &ops);
        (cg.emit_reg(format!("load i64, i64* {slot}")), message)
    }
}

/// The text, the index and a slot for the text's length, when a loop reads
/// bytes of a text that stays the same while it runs. The slot is 0 when the
/// loop is entered and holds the length after the first byte was read.
fn length_slot(cg: &mut Codegen, entry: &str, ops: &[String]) -> Option<(String, String, String)> {
    let [text, index] = ops else { return None };
    let header = (entry == BYTE_AT)
        .then(|| cg.loop_after_definition(text))
        .flatten()?;
    let length = cg.hoist_slot("i64");
    cg.emit_on_loop_entry(&header, &format!("store i64 0, i64* {length}"));
    Some((text.clone(), index.clone(), length))
}

/// Load a byte that lies before the known length, and ask `far` for any other,
/// which also makes the length known.
fn read_near(
    cg: &mut Codegen,
    text: &str,
    index: &str,
    length: &str,
    far: impl FnOnce(&mut Codegen) -> (String, String),
) -> (String, String) {
    let (miss, hit, joined) = branch_outside(cg, index, length);
    cg.start_block(&hit);
    let near = load_byte(cg, text, index);
    let hit = cg.snapshot_to(&joined);

    cg.start_block(&miss);
    let (number, message) = far(cg);
    let miss = keep_length(cg, text, length, &joined);

    cg.start_block(&joined);
    let number = format!("phi i64 [ {near}, %{hit} ], [ {number}, %{miss} ]");
    let message = format!("phi i8* [ null, %{hit} ], [ {message}, %{miss} ]");
    (cg.emit_reg(number), cg.emit_reg(message))
}

/// Branch on whether `index` is negative or not before the known length: the
/// block for that, the one for any other index, and the one after both.
fn branch_outside(cg: &mut Codegen, index: &str, length: &str) -> (String, String, String) {
    let known = cg.emit_reg(format!("load i64, i64* {length}"));
    let missed = cg.emit_reg(format!("icmp uge i64 {index}, {known}"));
    cg.cold_diamond(&missed)
}

/// Store how many bytes `text` has and go on to `joined`: the block it was in.
fn keep_length(cg: &mut Codegen, text: &str, length: &str, joined: &str) -> String {
    let bytes = cg.call("i64", "osp_string_byte_length", "i8*", &[text]);
    cg.emit(format!("store i64 {bytes}, i64* {length}"));
    cg.snapshot_to(joined)
}

/// The byte of `text` at `index`, as a number from 0 to 255.
fn load_byte(cg: &mut Codegen, text: &str, index: &str) -> String {
    let at = cg.emit_reg(format!("getelementptr i8, i8* {text}, i64 {index}"));
    let byte = cg.emit_reg(format!("load i8, i8* {at}"));
    cg.emit_reg(format!("zext i8 {byte} to i64"))
}

/// The builtin as a `Result` of its own, for a caller that keeps it.
pub(crate) fn unfused(cg: &mut Codegen, name: &str, args: &[Expr]) -> Result<Value> {
    let read = cursor_read(name)
        .ok_or_else(|| CodegenError::invalid(format!("{name} reads no cursor")))?;
    let (number, found, message) = read.call(cg, args)?;
    let disc = cg.emit_reg(format!("select i1 {found}, i8 0, i8 1"));
    crate::result::make_result(cg, number, LType::I64, &disc, &message.operand)
}
