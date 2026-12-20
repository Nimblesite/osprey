//! Inline write cursor for exclusively-owned scalar list append loops
//! [BUILTIN-LIST-APPEND] (#619).
//!
//! Fields (`owner`, `slots`, `len`, `cap`) live in non-escaping scalar allocas
//! so LLVM `mem2reg` promotes them to CPU registers across the loop.
//! - Write-only loops (`deferred == true`) skip both `list == owner` and the
//!   per-iteration `list->length` store, flushing `len` to `owner->length` only
//!   on capacity growth and once on loop exit — matching hand-written C.
//! - Read-and-append loops (`deferred == false`) check `list == owner && len < cap`
//!   and keep `list->length` live on every iteration for mid-loop readers.

use crate::builder::Codegen;

/// `OspreyListAppendCursor` in `collection_runtime.h`: owner, slots, len, cap.
const WRITE_CURSOR: &str = "{ i8*, i64*, i64, i64 }";

/// Non-escaping scalar write-cursor slots initialized before the loop.
#[derive(Clone)]
pub(crate) struct WriteCursor {
    owner: String,
    slots: String,
    len: String,
    cap: String,
    deferred: bool,
}

impl WriteCursor {
    pub(super) fn alloc(cg: &mut Codegen, deferred: bool) -> Self {
        let owner = cg.hoist_slot("i8*");
        let slots = cg.hoist_slot("i64*");
        let len = cg.hoist_slot("i64");
        let cap = cg.hoist_slot("i64");
        cg.emit(format!("store i8* null, i8** {owner}"));
        cg.emit(format!("store i64* null, i64** {slots}"));
        cg.emit(format!("store i64 0, i64* {len}"));
        cg.emit(format!("store i64 0, i64* {cap}"));
        Self {
            owner,
            slots,
            len,
            cap,
            deferred,
        }
    }
}

fn field_of(scratch: &str, field: u8) -> String {
    format!("getelementptr {WRITE_CURSOR}, {WRITE_CURSOR}* {scratch}, i32 0, i32 {field}")
}

fn copy_scratch(cg: &mut Codegen, scratch: &str, cur: &WriteCursor) {
    for (field, ty, dst) in [
        (0u8, "i8*", cur.owner.as_str()),
        (1u8, "i64*", cur.slots.as_str()),
        (2u8, "i64", cur.len.as_str()),
        (3u8, "i64", cur.cap.as_str()),
    ] {
        let src = cg.emit_reg(field_of(scratch, field));
        let val = cg.emit_reg(format!("load {ty}, {ty}* {src}"));
        cg.emit(format!("store {ty} {val}, {ty}* {dst}"));
    }
}

/// Write a deferred cursor's register length back to `owner->length` when open.
pub(crate) fn flush(cg: &mut Codegen, cur: &WriteCursor) {
    if !cur.deferred {
        return;
    }
    let owner = cg.emit_reg(format!("load i8*, i8** {}", cur.owner));
    let live = cg.emit_reg(format!("icmp ne i8* {owner}, null"));
    let (write, skip, done) = cg.diamond(&live);
    cg.start_block(&write);
    let len = cg.emit_reg(format!("load i64, i64* {}", cur.len));
    let hdr = cg.emit_reg(format!("bitcast i8* {owner} to i64*"));
    cg.emit(format!("store i64 {len}, i64* {hdr}"));
    drop(cg.snapshot_to(&done));
    cg.start_block(&skip);
    drop(cg.snapshot_to(&done));
    cg.start_block(&done);
}

/// Emit an inline flat-buffer append with cold-path fallback to
/// `osprey_list_append_take_owned_cursor`.
pub(super) fn append_scalar(
    cg: &mut Codegen,
    list: &str,
    word: &str,
    made: &str,
    cur: &WriteCursor,
) -> String {
    let scratch = cg.hoist_slot(WRITE_CURSOR);
    let len = cg.emit_reg(format!("load i64, i64* {}", cur.len));
    let cap = cg.emit_reg(format!("load i64, i64* {}", cur.cap));
    let full = cg.emit_reg(format!("icmp sge i64 {len}, {cap}"));
    let slow = if cur.deferred {
        full
    } else {
        let owner = cg.emit_reg(format!("load i8*, i8** {}", cur.owner));
        let diff = cg.emit_reg(format!("icmp ne i8* {list}, {owner}"));
        cg.emit_reg(format!("or i1 {diff}, {full}"))
    };
    let (miss, hit, joined) = cg.cold_diamond(&slow);

    cg.start_block(&hit);
    let slots = cg.emit_reg(format!("load i64*, i64** {}", cur.slots));
    let dst = cg.emit_reg(format!("getelementptr i64, i64* {slots}, i64 {len}"));
    cg.emit(format!("store i64 {word}, i64* {dst}"));
    let next_len = cg.emit_reg(format!("add i64 {len}, 1"));
    cg.emit(format!("store i64 {next_len}, i64* {}", cur.len));
    if !cur.deferred {
        let hdr = cg.emit_reg(format!("bitcast i8* {list} to i64*"));
        cg.emit(format!("store i64 {next_len}, i64* {hdr}"));
    }
    let hit = cg.snapshot_to(&joined);

    cg.start_block(&miss);
    flush(cg, cur);
    let handle = cg.emit_reg(format!("bitcast {WRITE_CURSOR}* {scratch} to i8*"));
    let grown = cg.call(
        "i8*",
        "osprey_list_append_take_owned_cursor",
        "i8*, i64, i8**, i8*",
        &[list, word, made, &handle],
    );
    copy_scratch(cg, &scratch, cur);
    let miss = cg.snapshot_to(&joined);

    cg.start_block(&joined);
    cg.emit_reg(format!("phi i8* [ {list}, %{hit} ], [ {grown}, %{miss} ]"))
}
