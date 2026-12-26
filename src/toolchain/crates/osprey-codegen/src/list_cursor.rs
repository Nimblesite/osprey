//! Reading one list over and over in a loop [BUILTIN-LIST-GET]. A cursor
//! remembers the contiguous chunk the loop last read (32 slots for a trie, or
//! the whole buffer for a flat scalar list), so each hit is one bounds test
//! and one load (#617, #619).
//!
//! Cursor fields (`from`, `count`, `slots`) live in non-escaping scalar
//! allocas so LLVM `mem2reg` keeps them in CPU registers across the loop. The
//! `CURSOR` ABI struct is touched only on the cold miss path.

use crate::builder::Codegen;
use crate::llty::Value;

/// `OspreyListCursor` in `collection_runtime.h`: first index, count, elements,
/// and whether each element is one byte instead of a word.
pub(crate) const CURSOR: &str = "{ i64, i64, i64*, i64 }";

/// Non-escaping scalar cursor slots plus cold-miss ABI scratch (#619).
#[derive(Clone)]
pub(crate) struct ReadCursor {
    from: String,
    count: String,
    slots: String,
    packed: String,
    scratch: String,
}

/// The element word of `list` at `index` and whether there is one, as
/// `(found: i32, word: i64)`. The word of a missing element is 0.
pub(crate) fn read(cg: &mut Codegen, list: &Value, index: &str) -> (String, String) {
    if let Some((slots, from)) = cg.tail.fast_read(&list.operand, index) {
        let adj = cg.emit_reg(format!("sub i64 {index}, {from}"));
        let slot = cg.emit_reg(format!("getelementptr i64, i64* {slots}, i64 {adj}"));
        let word = cg.emit_reg(format!("load i64, i64* {slot}"));
        return ("1".to_owned(), word);
    }
    if let Some(at) = cursor(cg, &list.operand) {
        return read_at(cg, &list.operand, index, &at);
    }
    crate::collections::try_read(cg, list, index, "osprey_list_try_get")
}

/// A cursor for `list`, emptied where the outermost loop that `list` is defined
/// before is entered — or on the current loop for an append-only `fold`
/// accumulator whose cursors are invalidated when `next != prev` (#619).
fn cursor(cg: &mut Codegen, list: &str) -> Option<ReadCursor> {
    // The cold-path scratch escapes to C. Avoid paying for it in every
    // native stack frame when some recursive calls still need a frame.
    if cg.ownership.on
        && cg
            .tail
            .active
            .as_ref()
            .is_some_and(|loop_| loop_.non_tail_self_ref)
    {
        return None;
    }
    if let Some(header) = cg.loop_after_definition(list) {
        return Some(alloc_cursor(cg, &header));
    }
    if cg.tail.is_append_fold_acc(list)
        && let Some(header) = cg.current_loop_header()
    {
        let at = alloc_cursor(cg, &header);
        if let Some(af) = cg.tail.append_fold.as_mut() {
            af.cursors.push(at.clone());
        }
        return Some(at);
    }
    None
}

fn alloc_cursor(cg: &mut Codegen, header: &str) -> ReadCursor {
    let from = cg.hoist_slot("i64");
    let count = cg.hoist_slot("i64");
    let slots = cg.hoist_slot("i64*");
    let packed = cg.hoist_slot("i64");
    let scratch = cg.hoist_slot(CURSOR);
    cg.emit_on_loop_entry(header, &format!("store i64 0, i64* {from}"));
    cg.emit_on_loop_entry(header, &format!("store i64 0, i64* {count}"));
    cg.emit_on_loop_entry(header, &format!("store i64* null, i64** {slots}"));
    cg.emit_on_loop_entry(header, &format!("store i64 0, i64* {packed}"));
    ReadCursor {
        from,
        count,
        slots,
        packed,
        scratch,
    }
}

/// Clear every growing-accumulator cursor's `count` whenever `next != prev`,
/// preventing UAF and ABA if an append replaced the `OspreyList` header (#619).
pub(crate) fn invalidate_if_changed(
    cg: &mut Codegen,
    prev: &str,
    next: &str,
    cursors: &[ReadCursor],
) {
    if cursors.is_empty() {
        return;
    }
    let same = cg.emit_reg(format!("icmp eq i8* {next}, {prev}"));
    for at in cursors {
        let old = cg.emit_reg(format!("load i64, i64* {}", at.count));
        let kept = cg.emit_reg(format!("select i1 {same}, i64 {old}, i64 0"));
        cg.emit(format!("store i64 {kept}, i64* {}", at.count));
    }
}

/// Run `step` with `acc` marked as the active append-fold accumulator,
/// returning the step's result alongside any cursors opened on `acc`.
pub(crate) fn with_append_fold_acc<T>(
    cg: &mut Codegen,
    acc: &str,
    step: impl FnOnce(&mut Codegen) -> T,
) -> (T, Vec<ReadCursor>) {
    if let Some(af) = cg.tail.append_fold.as_mut() {
        af.acc_operand = Some(acc.to_owned());
    }
    let out = step(cg);
    let cursors = cg.tail.append_fold.as_mut().map_or_else(Vec::new, |af| {
        af.acc_operand = None;
        std::mem::take(&mut af.cursors)
    });
    (out, cursors)
}

fn field_of(scratch: &str, field: u8) -> String {
    format!("getelementptr {CURSOR}, {CURSOR}* {scratch}, i32 0, i32 {field}")
}

fn copy_scratch_to_slots(cg: &mut Codegen, at: &ReadCursor) {
    let from_src = cg.emit_reg(field_of(&at.scratch, 0));
    let from_val = cg.emit_reg(format!("load i64, i64* {from_src}"));
    let count_src = cg.emit_reg(field_of(&at.scratch, 1));
    let count_val = cg.emit_reg(format!("load i64, i64* {count_src}"));
    let slots_src = cg.emit_reg(field_of(&at.scratch, 2));
    let slots_val = cg.emit_reg(format!("load i64*, i64** {slots_src}"));
    let neg_from = cg.emit_reg(format!("sub i64 0, {from_val}"));
    let base_val = cg.emit_reg(format!(
        "getelementptr i64, i64* {slots_val}, i64 {neg_from}"
    ));
    cg.emit(format!("store i64 {from_val}, i64* {}", at.from));
    cg.emit(format!("store i64 {count_val}, i64* {}", at.count));
    cg.emit(format!("store i64* {base_val}, i64** {}", at.slots));
    let packed_src = cg.emit_reg(field_of(&at.scratch, 3));
    let packed_val = cg.emit_reg(format!("load i64, i64* {packed_src}"));
    cg.emit(format!("store i64 {packed_val}, i64* {}", at.packed));
}

/// The element at `index` of the run that starts at `base`: a byte of a packed
/// list, a word of any other.
fn read_near(cg: &mut Codegen, base: &str, index: &str, packed: &str) -> String {
    let packed = cg.emit_reg(format!("load i64, i64* {packed}"));
    let is_packed = cg.emit_reg(format!("icmp ne i64 {packed}, 0"));
    let (narrow, wide, joined) = cg.diamond(&is_packed);
    cg.start_block(&narrow);
    let bytes = cg.emit_reg(format!("bitcast i64* {base} to i8*"));
    let slot = cg.emit_reg(format!("getelementptr i8, i8* {bytes}, i64 {index}"));
    let byte = cg.emit_reg(format!("load i8, i8* {slot}"));
    let byte = cg.emit_reg(format!("zext i8 {byte} to i64"));
    let narrow = cg.snapshot_to(&joined);
    cg.start_block(&wide);
    let slot = cg.emit_reg(format!("getelementptr i64, i64* {base}, i64 {index}"));
    let word = cg.emit_reg(format!("load i64, i64* {slot}"));
    let wide = cg.snapshot_to(&joined);
    cg.start_block(&joined);
    cg.emit_reg(format!(
        "phi i64 [ {byte}, %{narrow} ], [ {word}, %{wide} ]"
    ))
}

fn read_at(cg: &mut Codegen, list: &str, index: &str, at: &ReadCursor) -> (String, String) {
    let out = cg.hoist_slot("i64");
    let from = cg.emit_reg(format!("load i64, i64* {}", at.from));
    let count = cg.emit_reg(format!("load i64, i64* {}", at.count));
    let nth = cg.emit_reg(format!("sub i64 {index}, {from}"));
    let missed = cg.emit_reg(format!("icmp uge i64 {nth}, {count}"));
    let (miss, hit, joined) = cg.cold_diamond(&missed);

    cg.start_block(&hit);
    let base = cg.emit_reg(format!("load i64*, i64** {}", at.slots));
    let near = read_near(cg, &base, index, &at.packed);
    let hit = cg.snapshot_to(&joined);

    cg.start_block(&miss);
    cg.emit(format!("store i64 0, i64* {out}"));
    let handle = cg.emit_reg(format!("bitcast {CURSOR}* {} to i8*", at.scratch));
    let found = cg.call(
        "i32",
        "osprey_list_read_chunk",
        "i8*, i64, i64*, i8*",
        &[list, index, &out, &handle],
    );
    let ok = cg.emit_reg(format!("icmp ne i32 {found}, 0"));
    let (refill, keep, miss_end) = cg.diamond(&ok);
    cg.start_block(&refill);
    copy_scratch_to_slots(cg, at);
    drop(cg.snapshot_to(&miss_end));
    cg.start_block(&keep);
    drop(cg.snapshot_to(&miss_end));
    cg.start_block(&miss_end);
    let far = cg.emit_reg(format!("load i64, i64* {out}"));
    let miss = cg.snapshot_to(&joined);

    cg.start_block(&joined);
    let found = cg.emit_reg(format!("phi i32 [ 1, %{hit} ], [ {found}, %{miss} ]"));
    let word = cg.emit_reg(format!("phi i64 [ {near}, %{hit} ], [ {far}, %{miss} ]"));
    (found, word)
}
