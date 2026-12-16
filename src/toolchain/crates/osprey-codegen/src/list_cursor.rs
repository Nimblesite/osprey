//! Reading one list over and over in a loop [BUILTIN-LIST-GET]. A list keeps its
//! elements in chunks of 32 under a tree, and walking that tree for every read
//! costs far more than the read. A cursor remembers the chunk the loop last read,
//! so the next element in it is one bounds test and one load (#617).
//!
//! A cursor borrows the chunk, so it must never outlive the list's value. It is
//! therefore used only for a list defined before the loop is entered, which is the
//! same live value at every read in it, and it is emptied on each entry to that loop.

use crate::builder::Codegen;
use crate::llty::Value;

/// `OspreyListCursor` in `collection_runtime.h`: first index, count, elements.
const CURSOR: &str = "{ i64, i64, i64* }";

/// The element word of `list` at `index` and whether there is one, as
/// `(found: i32, word: i64)`. The word of a missing element is 0.
pub(crate) fn read(cg: &mut Codegen, list: &Value, index: &str) -> (String, String) {
    if let Some(at) = cursor(cg, &list.operand) {
        return read_at(cg, &list.operand, index, &at);
    }
    crate::collections::try_read(cg, list, index, "osprey_list_try_get")
}

/// A cursor for `list`, emptied where the outermost loop that `list` is defined
/// before is entered. `None` outside every such loop.
fn cursor(cg: &mut Codegen, list: &str) -> Option<String> {
    let header = cg.loop_after_definition(list)?;
    let at = cg.hoist_slot(CURSOR);
    // Both are read before the first element is, so both start defined.
    for field in [0, 1] {
        let slot = cg.fresh_reg();
        cg.emit_on_loop_entry(&header, &format!("{slot} = {}", field_of(&at, field)));
        cg.emit_on_loop_entry(&header, &format!("store i64 0, i64* {slot}"));
    }
    Some(at)
}

fn field_of(at: &str, field: u8) -> String {
    format!("getelementptr {CURSOR}, {CURSOR}* {at}, i32 0, i32 {field}")
}

fn load_field(cg: &mut Codegen, at: &str, field: u8, ty: &str) -> String {
    let slot = cg.emit_reg(field_of(at, field));
    cg.emit_reg(format!("load {ty}, {ty}* {slot}"))
}

fn read_at(cg: &mut Codegen, list: &str, index: &str, at: &str) -> (String, String) {
    let out = cg.hoist_slot("i64");
    let from = load_field(cg, at, 0, "i64");
    let count = load_field(cg, at, 1, "i64");
    let nth = cg.emit_reg(format!("sub i64 {index}, {from}"));
    let held = cg.emit_reg(format!("icmp ult i64 {nth}, {count}"));
    let (hit, miss, joined) = cg.diamond(&held);

    cg.start_block(&hit);
    let slots = load_field(cg, at, 2, "i64*");
    let slot = cg.emit_reg(format!("getelementptr i64, i64* {slots}, i64 {nth}"));
    let near = cg.emit_reg(format!("load i64, i64* {slot}"));
    let hit = cg.snapshot_to(&joined);

    cg.start_block(&miss);
    cg.emit(format!("store i64 0, i64* {out}"));
    let handle = cg.emit_reg(format!("bitcast {CURSOR}* {at} to i8*"));
    let found = cg.call(
        "i32",
        "osprey_list_read_chunk",
        "i8*, i64, i64*, i8*",
        &[list, index, &out, &handle],
    );
    let far = cg.emit_reg(format!("load i64, i64* {out}"));
    let miss = cg.snapshot_to(&joined);

    cg.start_block(&joined);
    let found = cg.emit_reg(format!("phi i32 [ 1, %{hit} ], [ {found}, %{miss} ]"));
    let word = cg.emit_reg(format!("phi i64 [ {near}, %{hit} ], [ {far}, %{miss} ]"));
    (found, word)
}
