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
    pub(in crate::tco) owner: String,
    pub(in crate::tco) slots: String,
    pub(in crate::tco) len: String,
    pub(in crate::tco) cap: String,
    scratch: String,
    deferred: bool,
}

impl WriteCursor {
    pub(super) fn alloc(cg: &mut Codegen, deferred: bool) -> Self {
        let owner = cg.hoist_slot("i8*");
        let slots = cg.hoist_slot("i64*");
        let len = cg.hoist_slot("i64");
        let cap = cg.hoist_slot("i64");
        let scratch = cg.hoist_slot(WRITE_CURSOR);
        cg.emit(format!("store i8* null, i8** {owner}"));
        cg.emit(format!("store i64* null, i64** {slots}"));
        cg.emit(format!("store i64 0, i64* {len}"));
        cg.emit(format!("store i64 0, i64* {cap}"));
        Self {
            owner,
            slots,
            len,
            cap,
            scratch,
            deferred,
        }
    }

    /// Pre-reserve a flat scalar list of `max(0, end - start)` slots (capped at
    /// [`MAX_FLAT_PRE_RESERVE`]) and load its register cursor for an unfiltered
    /// scalar range builder (#565).
    pub(crate) fn reserve(cg: &mut Codegen, start: &str, end: &str) -> (Self, String, String) {
        let diff = cg.emit_reg(format!("sub i64 {end}, {start}"));
        let pos = cg.emit_reg(format!("icmp sgt i64 {end}, {start}"));
        let nonneg = cg.emit_reg(format!("icmp sgt i64 {diff}, 0"));
        let within_limit = cg.emit_reg(format!("icmp sle i64 {diff}, {MAX_FLAT_PRE_RESERVE}"));
        let pos_ok = cg.emit_reg(format!("and i1 {pos}, {nonneg}"));
        let valid = cg.emit_reg(format!("and i1 {pos_ok}, {within_limit}"));
        let cap = cg.emit_reg(format!("select i1 {valid}, i64 {diff}, i64 0"));
        let scratch = cg.hoist_slot(WRITE_CURSOR);
        let handle = cg.emit_reg(format!("bitcast {WRITE_CURSOR}* {scratch} to i8*"));
        let initial = cg.call(
            "i8*",
            "osprey_list_flat_reserve",
            "i64, i8*",
            &[&cap, &handle],
        );
        let cur = Self {
            owner: cg.hoist_slot("i8*"),
            slots: cg.hoist_slot("i64*"),
            len: cg.hoist_slot("i64"),
            cap: cg.hoist_slot("i64"),
            scratch,
            deferred: true,
        };
        copy_scratch(cg, &cur);
        let made = cg.hoist_slot("i8*");
        cg.emit(format!("store i8* {initial}, i8** {made}"));
        let slot = crate::arc::own_in_slot(
            cg,
            &crate::llty::Value::handle(initial, crate::collections::LIST_OWNER),
        );
        (cur, made, slot)
    }
}

/// Append one boxed scalar word into a reserved range write cursor (`acc_slot`).
pub(crate) fn push_reserved(
    cg: &mut Codegen,
    cur: &WriteCursor,
    made: &str,
    acc_slot: &str,
    word: &str,
) {
    let list = cg.emit_reg(format!("load i8*, i8** {acc_slot}"));
    cg.emit(format!("store i8* null, i8** {acc_slot}"));
    let next = append_scalar(cg, &list, word, made, cur);
    cg.emit(format!("store i8* {next}, i8** {acc_slot}"));
}

/// Flush a reserved range write cursor and move its finished list out of `acc_slot`.
pub(crate) fn finish_reserved(
    cg: &mut Codegen,
    cur: &WriteCursor,
    acc_slot: &str,
    out_elem: Option<&str>,
) -> crate::llty::Value {
    flush(cg, cur);
    let res = cg.emit_reg(format!("load i8*, i8** {acc_slot}"));
    cg.emit(format!("store i8* null, i8** {acc_slot}"));
    let owner = crate::collections::list_owner(out_elem);
    let val = crate::llty::Value::handle(res, &owner);
    crate::arc::own(cg, &val);
    val
}

fn field_of(scratch: &str, field: u8) -> String {
    format!("getelementptr {WRITE_CURSOR}, {WRITE_CURSOR}* {scratch}, i32 0, i32 {field}")
}

fn copy_scratch(cg: &mut Codegen, cur: &WriteCursor) {
    for (field, ty, dst) in [
        (0u8, "i8*", cur.owner.as_str()),
        (1u8, "i64*", cur.slots.as_str()),
        (2u8, "i64", cur.len.as_str()),
        (3u8, "i64", cur.cap.as_str()),
    ] {
        let src = cg.emit_reg(field_of(&cur.scratch, field));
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

/// Flush any deferred self-TCO write cursors once at a loop exit.
pub(crate) fn flush_self_tco_deferred(cg: &mut Codegen) {
    let cursors = cg.tail.deferred_cursors.clone();
    for cur in &cursors {
        flush(cg, cur);
    }
}

fn write_slot(cg: &mut Codegen, slots: &str, len: &str, word: &str, len_slot: &str) -> String {
    let dst = cg.emit_reg(format!("getelementptr i64, i64* {slots}, i64 {len}"));
    cg.emit(format!("store i64 {word}, i64* {dst}"));
    let next_len = cg.emit_reg(format!("add i64 {len}, 1"));
    cg.emit(format!("store i64 {next_len}, i64* {len_slot}"));
    next_len
}

fn append_slow_cond(cg: &mut Codegen, list: &str, len: &str, cur: &WriteCursor) -> String {
    let cap = cg.emit_reg(format!("load i64, i64* {}", cur.cap));
    let full = cg.emit_reg(format!("icmp sge i64 {len}, {cap}"));
    if cur.deferred {
        return full;
    }
    let owner = cg.emit_reg(format!("load i8*, i8** {}", cur.owner));
    let diff = cg.emit_reg(format!("icmp ne i8* {list}, {owner}"));
    cg.emit_reg(format!("or i1 {diff}, {full}"))
}

fn append_hit(
    cg: &mut Codegen,
    list: &str,
    word: &str,
    len: &str,
    cur: &WriteCursor,
    joined: &str,
) -> String {
    let slots = cg.emit_reg(format!("load i64*, i64** {}", cur.slots));
    let next_len = write_slot(cg, &slots, len, word, &cur.len);
    if !cur.deferred {
        let hdr = cg.emit_reg(format!("bitcast i8* {list} to i64*"));
        cg.emit(format!("store i64 {next_len}, i64* {hdr}"));
    }
    cg.snapshot_to(joined)
}

fn append_miss(
    cg: &mut Codegen,
    list: &str,
    word: &str,
    made: &str,
    cur: &WriteCursor,
    joined: &str,
) -> (String, String) {
    flush(cg, cur);
    let handle = cg.emit_reg(format!("bitcast {WRITE_CURSOR}* {} to i8*", cur.scratch));
    let grown = cg.call(
        "i8*",
        "osprey_list_append_take_owned_cursor",
        "i8*, i64, i8**, i8*",
        &[list, word, made, &handle],
    );
    copy_scratch(cg, cur);
    (grown, cg.snapshot_to(joined))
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
    let len = cg.emit_reg(format!("load i64, i64* {}", cur.len));
    if let Some(slots) = cg.tail.fast_write_slots(&cur.owner) {
        drop(write_slot(cg, &slots, &len, word, &cur.len));
        return list.to_owned();
    }
    let slow = append_slow_cond(cg, list, &len, cur);
    let (miss, hit, joined) = cg.cold_diamond(&slow);
    cg.start_block(&hit);
    let hit = append_hit(cg, list, word, &len, cur, &joined);
    cg.start_block(&miss);
    let (grown, miss) = append_miss(cg, list, word, made, cur, &joined);
    cg.start_block(&joined);
    cg.emit_reg(format!("phi i8* [ {list}, %{hit} ], [ {grown}, %{miss} ]"))
}

/// Whether calling `callee` directly borrows its `idx`-th argument without
/// escaping it (checking local/closure shadows, allowing top-level functions).
pub(crate) fn borrows_arg(cg: &Codegen, callee: &str, idx: usize) -> bool {
    !cg.is_local_binding(callee)
        && !cg.extern_params.contains_key(callee)
        && crate::arc::is_non_escaping_param(cg, callee, idx)
}

/// The `made` slot when `source` is an owned accumulator version (#565).
pub(crate) fn owned_made(cg: &Codegen, source: &osprey_ast::Expr) -> Option<String> {
    cg.tail
        .owned_inserts
        .get(&super::site(source))
        .map(|entry| entry.made.clone())
}

/// Maximum element count pre-reserved for a counted flat-span write loop
/// (4M scalars = 32 MiB): covers large DSP/image buffers without allowing
/// speculative multi-GiB allocations on extreme loop bounds (#565).
pub(crate) const MAX_FLAT_PRE_RESERVE: i64 = 4 * 1024 * 1024;

/// Reserve an exact flat buffer of `want` slots inside `fast_pre` after the
/// pre-check has verified `0 < want <= MAX_FLAT_PRE_RESERVE`, empty incoming
/// accumulator, all read spans, and zero early exits (#565).
/// Returns `(ok_i1, slots_ptr)` proving `owner != null && cap >= want`.
pub(crate) fn reserve_exact(
    cg: &mut Codegen,
    acc_slot: &str,
    made: &str,
    cur: &WriteCursor,
    want: &str,
) -> (String, String) {
    let incoming = cg.emit_reg(format!("load i8*, i8** {acc_slot}"));
    let handle = cg.emit_reg(format!("bitcast {WRITE_CURSOR}* {} to i8*", cur.scratch));
    let fresh = cg.call(
        "i8*",
        "osprey_list_flat_reserve",
        "i64, i8*",
        &[want, &handle],
    );
    crate::arc::release_operand(cg, &incoming);
    cg.emit(format!("store i8* {fresh}, i8** {acc_slot}"));
    cg.emit(format!("store i8* {fresh}, i8** {made}"));
    copy_scratch(cg, cur);
    let owner = cg.emit_reg(format!("load i8*, i8** {}", cur.owner));
    let slots = cg.emit_reg(format!("load i64*, i64** {}", cur.slots));
    let cap = cg.emit_reg(format!("load i64, i64* {}", cur.cap));
    let has_owner = cg.emit_reg(format!("icmp ne i8* {owner}, null"));
    let fits = cg.emit_reg(format!("icmp sge i64 {cap}, {want}"));
    let ok = cg.emit_reg(format!("and i1 {has_owner}, {fits}"));
    (ok, slots)
}
