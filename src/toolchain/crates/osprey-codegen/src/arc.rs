//! Perceus dup/drop insertion — the ownership ledger threaded through the
//! AST walk. Implements [MEM-OWNERSHIP] and [GC-ARC-PERCEUS]
//! (docs/specs/compiler/0018-MemoryManagement.md):
//! every producer owns (+1), stores dup, owners drop at region end, returns
//! transfer (+1). The reference algorithm is Reinking, Xie, de Moura & Leijen,
//! *Perceus: Garbage Free Reference Counting with Reuse*, MSR-TR-2020-42.
//!
//! Mechanism: each owned value is spilled to a null-initialized `alloca i8*`
//! slot hoisted into the function's entry block; a region-end drop loads the
//! slot and calls `@osp_release`, then re-nulls it. Because slots dominate
//! every block and untaken paths leave them null (release(null) is a no-op),
//! drops are correct across match arms, guard diamonds and loops with no
//! dominance analysis. The default/GC backends define `osp_retain`/
//! `osp_release` as no-ops, so one IR serves every backend.

use crate::builder::Codegen;
use crate::llty::Value;

mod aliases;
mod borrows;
pub(crate) use aliases::{forget as forget_aliases, same_as_word, same_value};
mod moves;
mod ownership;
mod params;
pub(crate) use borrows::{bind_alias, bind_let, note_pattern_borrow, note_rebound};
pub(crate) use params::{
    give_arguments, give_one_argument, infer as infer_owned_parameters, own_named_in_current_frame,
    own_parameter, owns as owns_parameter, owns_a_parameter, scope_parameters,
    take_parameter_entry, with_unscoped_parameters, OwnedParameters,
};
mod phi;
mod reads;
mod reread;
pub(crate) use moves::{
    begin as begin_moves, begin_statement as begin_statement_moves, end as end_moves,
    sealed as sealed_moves,
};
pub(crate) use ownership::{
    is_gc_mode, is_requested as is_ownership_mode, second_owner, second_owner_of,
    verdict as ownership_verdict, OwnershipCheck,
};
pub use ownership::{set_gc_mode, set_ownership_check, Need, OtherUse, SecondOwner};
#[cfg(test)]
pub(crate) use ownership::{with_thread_gc_mode, with_thread_ownership};
pub(crate) use phi::{borrowed_phi_arms, move_phi_owners, promote_phi_arm};
pub(crate) use reread::{hold_argument, let_go, Reread};

const RETAIN_DECL: &str = "declare void @osp_retain(i8*)";
const OWNERSHIP_SHARE_DECL: &str = "declare void @osp_ownership_share(i8*)";
const OWNERSHIP_FREE_DECL: &str = "declare void @osp_ownership_free(i8*)";
const RELEASE_DECL: &str = "declare void @osp_release(i8*)";
/// The proved-unique drop: `allockind("free")`/`allocptr` pair it with
/// `osp_alloc`/`osp_alloc_tagged` (same `alloc-family`), so -O2 deletes a
/// non-escaping alloc+release outright — the [MEM-OWNERSHIP] static free.
/// Sound ONLY where codegen proves rc == 1 (see [`consume_fresh`]): the
/// attributes let LLVM treat the pointee as dead after the call.
const RELEASE_UNIQUE_DECL: &str = "declare void @osp_release_unique(i8* allocptr noundef) allockind(\"free\") mustprogress nounwind willreturn \"alloc-family\"=\"osprey\"";

/// One owned value: the SSA operand it was registered under (for move
/// detection at `bind`), the binding name once `let`-bound (for last-use
/// drops, M6), the entry-block spill slot holding it, and whether the block
/// provably holds no managed references (a scalar-payload Result with no
/// heap errmsg — eligible for [`consume_fresh`]).
#[derive(Clone)]
struct Entry {
    operand: String,
    name: Option<String>,
    /// Unique lexical scope that introduced `name`; absent for temporaries.
    binding_scope: Option<usize>,
    slot: String,
    pure_scalar: bool,
    /// A closure cell holding borrowed captures [MEM-OWNERSHIP-STATIC-CLOSURES]:
    /// it dies with its statement, so no binding, store or return takes it.
    lent: bool,
}

/// The per-function ownership ledger: a stack of frames (function body,
/// statements, loop bodies). Swapped wholesale across `enter_nested_fn`.
#[derive(Clone)]
pub(crate) struct ArcLedger {
    frames: Vec<Vec<Entry>>,
    /// What each frame in `frames` delimits, kept in step with it.
    kinds: Vec<FrameKind>,
    /// Open conditional regions as (frame depth, ledger length at the branch).
    /// [`consume_fresh`] retires an owner AT ITS USE and removes its ledger
    /// entry, which is only sound when that use is on every path out of the
    /// region. Inside a conditional it is not: the sibling path reaches region
    /// end with the entry already gone and nothing releases the object. Each
    /// entry recorded here is the high-water mark of owners that existed BEFORE
    /// the branch — those must survive to region end. [GC-ARC-PERCEUS]
    cond_floors: Vec<(usize, usize)>,
    /// Bindings the statement being lowered may move at their last use.
    movable: moves::Movable,
    /// The same for each statement enclosing that one, outermost first.
    enclosing: Vec<moves::Movable>,
    /// The statement lowered last: a function body's tail, at its return.
    ended: moves::Movable,
    /// Owned parameters still waiting for the body block that scopes them.
    unscoped_parameters: Vec<String>,
    /// Whether the closure cell being built lends its captures.
    lending: bool,
    /// Whether a cell built since [`take_lent_capture`] holds a lent capture.
    lent_capture: bool,
    /// Whether the next closure cell may lend a capture it cannot take.
    may_lend_captures: bool,
    /// The binding a value being built last held lent, then, by register, the
    /// binding each lending value holds: what a refusal of that value names.
    lending_name: Option<String>,
    lent_names: std::collections::HashMap<String, String>,
    /// Registers that hold a value first made in another register.
    aliases: std::collections::HashMap<String, String>,
    /// Bindings that borrow, and what they borrow from [MEM-OWNERSHIP-STATIC-BORROWS].
    borrows: borrows::Borrows,
    /// Where each loaded register was read from [MEM-OWNERSHIP-STATIC-PATHS].
    fields: takes::FieldReads,
    /// Joins that borrow on some paths and made a value on others.
    mixed: std::collections::HashSet<String>,
    /// Non-zero while lowering a cell-mutation-free function or non-borrowing
    /// consumer whose ARC mutable-cell reads cannot dangle (Pi11 #4).
    pub(super) cell_pin_elide_depth: usize,
}

impl ArcLedger {
    pub(crate) fn new() -> ArcLedger {
        ArcLedger {
            frames: vec![Vec::new()],
            kinds: vec![FrameKind::Scope],
            cond_floors: Vec::new(),
            movable: moves::Movable::default(),
            enclosing: Vec::new(),
            ended: moves::Movable::default(),
            unscoped_parameters: Vec::new(),
            lending: false,
            lent_capture: false,
            may_lend_captures: false,
            lending_name: None,
            lent_names: std::collections::HashMap::new(),
            aliases: std::collections::HashMap::new(),
            borrows: borrows::Borrows::default(),
            fields: takes::FieldReads::new(),
            mixed: std::collections::HashSet::new(),
            cell_pin_elide_depth: 0,
        }
    }
    pub(crate) fn frame_depth(&self) -> usize {
        self.frames.len().saturating_sub(1)
    }
    pub(crate) fn elide_cell_pin(&self) -> bool {
        self.cell_pin_elide_depth > 0
    }
}

impl Default for ArcLedger {
    fn default() -> Self {
        ArcLedger::new()
    }
}

/// Whether `v` is a candidate managed pointer: a register-carried heap
/// handle/string. Literals and `null` are rodata (registry probe-miss), and so
/// is a register the builder materialised from a `private constant` global —
/// `rodata_regs` is what lets a string literal skip the dup/drop calls
/// entirely instead of paying a locked probe to learn they are no-ops.
fn managed(cg: &Codegen, v: &Value) -> bool {
    // An erased-`any` box is an ordinary tagged allocation; excluding it here
    // was exactly #208 — the epilogue could neither move an erasing return's
    // owner out nor retain a borrowed one, so the frame freed the referent.
    v.ty.is_managed_ptr() && v.operand.starts_with('%') && !cg.is_rodata(&v.operand)
}

/// `v`'s operand as a plain `i8*`, bitcasting a typed block pointer. A flat
/// list-literal handle (`[]…` owner) travels as its raw `{ i64, i8* }*`
/// register even though its [`LType`] spells `i8*` — undo that here.
pub(crate) fn as_i8ptr(cg: &mut Codegen, v: &Value) -> String {
    let spelled = if v.osp_ty.as_deref().is_some_and(|o| o.starts_with("[]")) {
        "{ i64, i8* }*".to_string()
    } else {
        v.llvm_ty()
    };
    if spelled == "i8*" {
        v.operand.clone()
    } else {
        cg.emit_reg(format!("bitcast {spelled} {} to i8*", v.operand))
    }
}

/// Register `v` as owned (+1) by the innermost open region. Producers call
/// this: fresh aggregates, list literals, Result blocks, C-runtime string /
/// container returns, user-call results (callee epilogues transfer +1).
pub(crate) fn own(cg: &mut Codegen, v: &Value) {
    register(cg, v, false);
}

/// [`own`], but in the region that OUTLIVES the closing statement. A
/// cell-backed `mut` needs this: a handler env only DUPs the cell pointer, so
/// owning the cell in its own defining statement's region would free it at the
/// statement end and leave the env — and every arm that writes through it —
/// holding a dangling pointer.
pub(crate) fn own_beyond_stmt(cg: &mut Codegen, v: &Value) {
    register(cg, v, true);
}

fn register(cg: &mut Codegen, v: &Value, beyond_stmt: bool) {
    if !managed(cg, v) {
        return;
    }
    let ptr = as_i8ptr(cg, v);
    let slot = cg.hoist_arc_slot();
    cg.emit(format!("store i8* {ptr}, i8** {slot}"));
    let entry = Entry {
        operand: v.operand.clone(),
        name: None,
        binding_scope: None,
        slot,
        pure_scalar: false,
        lent: false,
    };
    if beyond_stmt {
        push_parent(cg, entry);
    } else if let Some(frame) = cg.arc.frames.last_mut() {
        frame.push(entry);
    }
}

/// Mark the just-owned `v` as holding no managed references (its producer
/// proved a scalar payload and a non-heap errmsg), enabling [`consume_fresh`].
pub(crate) fn mark_pure_scalar(cg: &mut Codegen, v: &Value) {
    if let Some(e) = cg
        .arc
        .frames
        .last_mut()
        .and_then(|f| f.last_mut())
        .filter(|e| e.operand == v.operand)
    {
        e.pure_scalar = true;
    }
}

/// Consume a freshly produced, never-bound owner at its immediate unwrap:
/// pop the newest innermost-frame entry when it is `v` itself, unnamed and
/// pure-scalar, and drop it via `@osp_release_unique` — whose free-pair
/// attributes let -O2 delete the whole non-escaping alloc+release. The gates
/// make the rc == 1 proof: same SSA register ⇒ the creation dominates and
/// nothing was rebound; newest entry + unnamed ⇒ no store or `let` aliased
/// it; pure-scalar ⇒ eliding the pair drops no interior references either.
pub(crate) fn consume_fresh(cg: &mut Codegen, v: &Value) {
    let fresh = cg
        .arc
        .frames
        .last()
        .and_then(|f| f.last())
        .is_some_and(|e| e.operand == v.operand && e.name.is_none() && e.pure_scalar);
    if !fresh {
        return;
    }
    // The owner must also have been created INSIDE the innermost open
    // conditional. Retiring one from before the branch drops its ledger entry
    // on this path only, so the sibling path leaks it — `(1 % 0) * 5` leaked
    // one Result per evaluation exactly this way: the propagating-arithmetic
    // guard unwraps its operand in the success arm, and the error arm then had
    // nothing left to release. [GC-ARC-PERCEUS]
    if cg.arc.frames.last().map_or(0, Vec::len) <= conditional_floor(cg) {
        return;
    }
    if let Some(e) = cg.arc.frames.last_mut().and_then(Vec::pop) {
        let ptr = as_i8ptr(cg, v);
        release_unique(cg, &ptr);
        cg.emit(format!("store i8* null, i8** {}", e.slot));
    }
}

/// Drop the `i8*` block `ptr`, which codegen proves is the only reference:
/// default frees it, ARC releases it and tracing GC leaves it to the
/// collector [MEM-BACKENDS].
pub(crate) fn release_unique(cg: &mut Codegen, ptr: &str) {
    if cg.ownership.on {
        release_operand(cg, ptr);
    } else {
        ownership_call(cg, RELEASE_UNIQUE_DECL, "release_unique", ptr);
    }
}

/// A `let` bound `v` to `name`: transfer ownership out of the closing
/// statement region into its parent. A value the statement owns is moved; a
/// borrow (field load, unwrap payload, alias, phi of arm-owned values) is
/// retained so the binding survives its source. Non-candidates are untouched.
pub(crate) fn bind_owned(cg: &mut Codegen, name: &str, v: &Value) {
    if managed(cg, v) && !adopt(cg, name, v) {
        bind_counted(cg, name, v);
    }
}

/// Give `name` the reference `v` already has: the one the closing statement
/// owns, or the one a binding at its last use gives up. False when neither.
fn adopt(cg: &mut Codegen, name: &str, v: &Value) -> bool {
    // A field read out of a temporary this statement owns moves to the binding.
    if takes::take_field(cg, &v.operand) {
        own(cg, v);
    }
    if let Some(mut e) = take_entry(cg, &v.operand) {
        e.name = Some(name.to_string());
        e.binding_scope = cg.scope_id();
        push_parent(cg, e);
        return true;
    }
    // An alias made at the last use of its source takes the source's reference.
    let Some(mut e) = moves::take(cg, &v.operand) else {
        return false;
    };
    e.name = Some(name.to_string());
    push_parent(cg, e);
    true
}

/// Bind a value something else owns: count a reference of its own for `name`.
fn bind_counted(cg: &mut Codegen, name: &str, v: &Value) {
    second_owner_of(cg, v, Some(name), Need::Bound);
    retain_val(cg, v);
    let ptr = as_i8ptr(cg, v);
    let slot = cg.hoist_arc_slot();
    cg.emit(format!("store i8* {ptr}, i8** {slot}"));
    push_parent(
        cg,
        Entry {
            operand: v.operand.clone(),
            name: Some(name.to_string()),
            binding_scope: cg.scope_id(),
            slot,
            pure_scalar: false,
            lent: false,
        },
    );
}

/// Drop the ledger entry for `v` from whichever open region holds it so the
/// epilogue moves rather than retains it; false for borrows.
fn take_owner_anywhere(cg: &mut Codegen, v: &Value) -> bool {
    if !managed(cg, v) {
        return false;
    }
    let root = aliases::root(cg, &v.operand).to_owned();
    for frame in &mut cg.arc.frames {
        if let Some(at) = frame
            .iter()
            .rposition(|e| (e.operand == v.operand || e.operand == root) && !e.lent)
        {
            drop(frame.remove(at));
            return true;
        }
    }
    false
}

/// Remove an entry from the innermost frame and null its spill slot so closing
/// that frame does not release a value transferring into an outer join phi.
pub(crate) fn detach_entry(cg: &mut Codegen, operand: &str) {
    if let Some(entry) = take_entry(cg, operand) {
        cg.emit(format!("store i8* null, i8** {}", entry.slot));
    }
}

/// Remove and return the innermost-frame entry registered under `operand`.
fn take_entry(cg: &mut Codegen, operand: &str) -> Option<Entry> {
    let frame = cg.arc.frames.last_mut()?;
    let at = frame
        .iter()
        .rposition(|e| e.operand == operand && !e.lent)?;
    Some(frame.remove(at))
}

/// Push `entry` into the innermost scope frame: the region that outlives the
/// closing statement. A binding made in a loop body belongs to the iteration,
/// not the whole function: with frames `[function, loop]` and no statement
/// frame between them, choosing "the frame beneath the innermost" put a record
/// captured by the loop body's closure in the FUNCTION frame, where the loop
/// overwrote its slot each iteration and leaked every value but the last.
fn push_parent(cg: &mut Codegen, entry: Entry) {
    let at = cg
        .arc
        .kinds
        .iter()
        .rposition(|kind| *kind == FrameKind::Scope)
        .unwrap_or(0);
    if let Some(frame) = cg.arc.frames.get_mut(at) {
        frame.push(entry);
    }
}

/// Emit `osp_retain` on a raw `i8*` operand — the mirror of [`release_operand`].
/// Both hooks are null-safe and ignore unmanaged pointers (rodata).
pub(crate) fn retain_operand(cg: &mut Codegen, operand: &str) {
    second_owner(cg, operand, None, Need::Shared);
    count_call(cg, operand);
}

/// Count one more reference to the raw `i8*` `operand`. Under ownership the
/// only value that gets here in an accepted program is a shared fiber or
/// channel handle, whose sharers the runtime counts
/// [MEM-OWNERSHIP-STATIC-HANDLES].
pub(crate) fn count_call(cg: &mut Codegen, operand: &str) {
    if cg.ownership.on {
        ownership_call(cg, OWNERSHIP_SHARE_DECL, "ownership_share", operand);
    } else {
        ownership_call(cg, RETAIN_DECL, "retain", operand);
    }
}

/// Emit `osp_release` on a raw `i8*` operand (a loaded old cell value, a
/// runtime-held env whose structural end has been reached).
pub(crate) fn release_operand(cg: &mut Codegen, operand: &str) {
    if cg.ownership.on {
        ownership_call(cg, OWNERSHIP_FREE_DECL, "ownership_free", operand);
    } else {
        ownership_call(cg, RELEASE_DECL, "release", operand);
    }
}

/// Emit one runtime ownership call over a raw `i8*` operand, declaring it once.
fn ownership_call(cg: &mut Codegen, declaration: &str, call: &str, operand: &str) {
    cg.add_extern(declaration);
    cg.emit(format!("call void @osp_{call}(i8* {operand})"));
}

/// Emit `osp_retain` on a candidate value (dup).
fn retain_val(cg: &mut Codegen, v: &Value) {
    if !managed(cg, v) {
        return;
    }
    let ptr = as_i8ptr(cg, v);
    count_call(cg, &ptr);
}

/// Dup-on-store: retain `operand` when it is a register-carried pointer being
/// stored into a heap slot spelled `slot_ty` (the owning block's drop mask
/// releases it, so the store is a new reference). [GC-ARC-PERCEUS]
pub(crate) fn dup_store(cg: &mut Codegen, slot_ty: &str, operand: &str) {
    // A literal or an immortal singleton holds no count to raise.
    if slot_ty.ends_with('*') && operand.starts_with('%') && !cg.is_rodata(operand) {
        if !slot_ty.contains('(') {
            second_owner(cg, operand, None, Need::Stored);
        } else if cg.ownership.on {
            // A code pointer is no allocation: nothing owns it.
            return;
        }
        let ptr = if slot_ty == "i8*" {
            operand.to_string()
        } else {
            cg.emit_reg(format!("bitcast {slot_ty} {operand} to i8*"))
        };
        count_call(cg, &ptr);
    }
}

/// Function epilogue at the single `ret`: retain the escaping return first
/// (transfer, +1 to the caller), then drop every owner in every frame. The
/// retain-before-release order keeps the returned value's count positive
/// throughout. [GC-ARC-PERCEUS]
pub(crate) fn epilogue(cg: &mut Codegen, ret: Option<&Value>) {
    // Perceus return transfer (TR Fig. 6): when the returned value is itself
    // one of this function's owners, MOVE it out of the ledger rather than
    // dup-it-then-drop-it — the +1 the caller receives is the one the function
    // already holds. Saves a retain/release pair on every value-returning call.
    if let Some(v) =
        ret.filter(|v| !take_owner_anywhere(cg, v) && !takes::take_returned(cg, &v.operand))
    {
        if managed(cg, v) {
            second_owner_of(cg, v, None, Need::Returned);
        }
        retain_val(cg, v);
    }
    let frames = std::mem::take(&mut cg.arc.frames);
    for frame in frames.iter().rev() {
        release_exit_entries(cg, frame);
    }
    cg.arc.frames = vec![Vec::new()];
    cg.arc.kinds = vec![FrameKind::Scope];
}

/// A candidate value is about to escape boxed as an `i64` across a fiber /
/// effect / channel boundary where the pointer-ness is erased: dup it so the
/// receiving side owns +1 (the boundary's structural release lands in M5).
pub(crate) fn escape_retain(cg: &mut Codegen, v: &Value) {
    if managed(cg, v) {
        second_owner_of(cg, v, None, Need::Kept);
    }
    retain_val(cg, v);
}

/// [`escape_retain`] for a value leaving its function: when this function owns
/// it, MOVE that owner across the boundary instead of adding a second one
/// (the Perceus return transfer [`epilogue`] makes). [GC-ARC-PERCEUS]
pub(crate) fn escape_transfer(cg: &mut Codegen, v: &Value) {
    if !take_owner_anywhere(cg, v) {
        escape_retain(cg, v);
    }
}

mod cell_purity;
mod conditionals;
mod constructors;
mod frames;
mod last_use;
mod lends;
mod scrutinee;
mod takes;
mod unwind;
pub(crate) mod versions;
mod views;
pub(crate) use cell_purity::{
    can_elide_cell_pins_for_call, expr_may_mutate, expr_reads_mutable_cell, infer_pure_cell_fns,
    with_elided_cell_pin,
};
use conditionals::conditional_floor;
pub(crate) use conditionals::{close_conditional, frame_mark, open_conditional};
pub(crate) use constructors::{
    consume_into_store, give_binding, move_to_abort, store_owned, transfer_iteration_or_retain,
    transfer_loop_owner_or_retain, transfer_or_retain,
};
pub(crate) use frames::{
    detach_or_retain, drop_fn_symbol, drop_frame_inline, leave_scope_preserving, pop_frame,
    push_frame, release_frames_from, release_named_slots, release_slot_range, FrameKind,
};
use frames::{release_entries, release_exit_entries};
pub(crate) use last_use::release_dead_after;
pub(crate) use lends::{
    allow_lent_captures, hold_capture, hold_field, hold_temporary, is_lent, lends, lends_list,
    mark_lent, reading, set_lending, take_lent_capture, take_reading, Held,
};
pub(crate) use scrutinee::{
    guard_cell_before_effect, hold_cell_scrutinee, is_mutable_cell, pin_cell_read,
    share_cell_argument, share_cell_argument_for, share_cell_callee,
};
pub(crate) use takes::note_field;
pub(crate) use unwind::{instrument as instrument_unwind, program_has_control};
pub(crate) use views::{
    expr_non_escaping, fold_element_borrows, infer as infer_non_escaping_params,
    is_non_escaping_param, returns_rodata, NonEscapingParams,
};
