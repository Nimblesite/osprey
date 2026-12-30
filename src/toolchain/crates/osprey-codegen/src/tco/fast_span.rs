//! Counted flat-span versioning for self-tail loops [OPT-LIST-FLAT-SPAN] (#565).
//!
//! For a counted self-TCO loop `match idx < end { true => .. self(.., idx + 1, ..), false => .. }`
//! whose body reads invariant `List` parameters at `idx` (`listGet(xs, idx)`)
//! and/or appends scalars into a pre-reserved deferred `WriteCursor`, probe
//! each read list's chunk and the write cursor's capacity ONCE before the loop.
//! When one contiguous span covers `[start, end)`, branch into a branchless
//! fast loop with zero runtime calls so LLVM auto-vectorizes and unrolls; every
//! other case (trie chunks, out-of-bounds, non-empty accumulator, negative
//! `start`, empty range) takes the general self-TCO fallback loop unchanged.

mod analyze;
pub(super) use analyze::{is_scalar_list_slot, plan};

use super::accumulator::write_cursor::{reserve_exact, MAX_FLAT_PRE_RESERVE};
use super::position::TailPosition;
use super::self_loop::{
    load_varying_params, PreparedSelfTco, SelfTailLoop, TailState, WriteCandidate,
};
use crate::builder::Codegen;
use crate::error::Result;
use crate::list_cursor::CURSOR as READ_CURSOR;
use crate::llty::Value;
use osprey_ast::Expr;

/// One invariant list whose chunk covers `[start, end)` on the fast path.
#[derive(Clone)]
pub(crate) struct FastRead {
    pub(crate) list_operand: String,
    pub(crate) slots: String,
    pub(crate) from: String,
}

/// One pre-reserved scalar write cursor whose capacity covers `[start, end)`.
#[derive(Clone)]
pub(crate) struct FastWrite {
    pub(crate) owner_slot: String,
    pub(crate) slots: String,
}

/// Active fast-span tables while lowering the `true` arm of a fast loop.
#[derive(Clone, Default)]
pub(crate) struct ActiveFastSpan {
    pub(crate) idx_operand: String,
    pub(crate) reads: Vec<FastRead>,
    pub(crate) writes: Vec<FastWrite>,
}

/// Verified counted loop plan eligible for fast-span versioning.
pub(super) struct FastSpanPlan<'a> {
    pub(super) idx_index: usize,
    pub(super) start: String,
    pub(super) end: String,
    pub(super) body_true: &'a Expr,
    pub(super) body_false: &'a Expr,
    pub(super) read_lists: Vec<String>,
    pub(super) write_candidates: Vec<WriteCandidate>,
}

struct LoopEmitters<'a, L, E> {
    lower_expr: &'a mut L,
    emit_exit: &'a mut E,
}

struct PrecheckResult {
    reads: Vec<FastRead>,
    writes: Vec<FastWrite>,
    gc_roots: Vec<String>,
}

/// Emit the fast-span pre-check, fast loop, and fallback slow loop.
pub(super) fn emit<R, L, E>(
    cg: &mut Codegen,
    prep: &PreparedSelfTco,
    plan: &FastSpanPlan<'_>,
    full_body: &Expr,
    lower_expr: &mut L,
    emit_exit: &mut E,
) -> Result<Option<R>>
where
    L: FnMut(&mut Codegen, &Expr) -> Result<Value>,
    E: FnMut(&mut Codegen, Value) -> Result<R>,
{
    let slow_pre = cg.fresh_label();
    let fast_pre = cg.fresh_label();
    let precheck = emit_precheck(cg, plan, &fast_pre, &slow_pre);
    let entry_arc = cg.arc.clone();
    let mut emitters = LoopEmitters {
        lower_expr,
        emit_exit,
    };

    let fast_ret = emit_fast_loop(
        cg,
        prep,
        plan,
        &fast_pre,
        (precheck.reads, precheck.writes),
        &precheck.gc_roots,
        &mut emitters,
    )?;
    cg.arc = entry_arc;
    let slow_ret = emit_slow_loop(
        cg,
        prep,
        full_body,
        &slow_pre,
        &precheck.gc_roots,
        &mut emitters,
    )?;
    cg.tail = TailState::default();
    Ok(fast_ret.or(slow_ret))
}

/// Under conservative tracing GC, the fast loop keeps only each read list's
/// interior `slots` pointer; spilling the base `OspreyList*` header into a
/// volatile stack slot keeps it rooted across pre-check allocations and every
/// fast-loop safepoint regardless of register allocation (#565).
fn pin_gc_read_roots(cg: &mut Codegen, read_lists: &[String]) -> Vec<String> {
    if !crate::arc::is_gc_mode() {
        return Vec::new();
    }
    read_lists
        .iter()
        .map(|list_op| {
            let slot = cg.hoist_slot("i8*");
            cg.emit(format!("store volatile i8* {list_op}, i8** {slot}"));
            slot
        })
        .collect()
}

fn clear_gc_read_roots(cg: &mut Codegen, gc_roots: &[String]) {
    for slot in gc_roots {
        cg.emit(format!("store volatile i8* null, i8** {slot}"));
    }
}

fn emit_precheck(
    cg: &mut Codegen,
    plan: &FastSpanPlan<'_>,
    fast_pre: &str,
    slow_pre: &str,
) -> PrecheckResult {
    let gc_roots = pin_gc_read_roots(cg, &plan.read_lists);
    let want = cg.emit_reg(format!("sub i64 {}, {}", plan.end, plan.start));
    let nonneg = cg.emit_reg(format!("icmp sge i64 {}, 0", plan.start));
    let pos = cg.emit_reg(format!("icmp sgt i64 {}, {}", plan.end, plan.start));
    let mut ok = cg.emit_reg(format!("and i1 {nonneg}, {pos}"));
    if !plan.write_candidates.is_empty() {
        let within_limit = cg.emit_reg(format!("icmp sle i64 {want}, {MAX_FLAT_PRE_RESERVE}"));
        ok = cg.emit_reg(format!("and i1 {ok}, {within_limit}"));
    }
    let has_reads = !plan.read_lists.is_empty();
    let has_writes = !plan.write_candidates.is_empty();
    let mut next_stage = if has_reads || has_writes {
        cg.fresh_label()
    } else {
        fast_pre.to_owned()
    };
    cg.emit(format!(
        "br i1 {ok}, label %{next_stage}, label %{slow_pre}"
    ));

    let mut reads = Vec::with_capacity(plan.read_lists.len());
    for (i, list_op) in plan.read_lists.iter().enumerate() {
        let after = if i + 1 == plan.read_lists.len() && !has_writes {
            fast_pre.to_owned()
        } else {
            cg.fresh_label()
        };
        let fast_read = probe_read_span(
            cg,
            list_op,
            &plan.start,
            &want,
            &next_stage,
            &after,
            slow_pre,
        );
        reads.push(fast_read);
        next_stage = after;
    }

    let writes = if has_writes {
        reserve_writes_in_precheck(
            cg,
            &plan.write_candidates,
            &want,
            &next_stage,
            fast_pre,
            slow_pre,
        )
    } else {
        Vec::new()
    };
    PrecheckResult {
        reads,
        writes,
        gc_roots,
    }
}

/// Only after bounds and every read-span probe succeed: verify every write
/// candidate starts empty (zero allocations on non-empty accumulators), then
/// reserve `want` slots once and verify capacity before entering `fast_pre`.
fn reserve_writes_in_precheck(
    cg: &mut Codegen,
    candidates: &[WriteCandidate],
    want: &str,
    check_lbl: &str,
    fast_pre: &str,
    slow_pre: &str,
) -> Vec<FastWrite> {
    cg.start_block(check_lbl);
    let mut all_empty = String::from("1");
    for cand in candidates {
        let incoming = cg.emit_reg(format!("load i8*, i8** {}", cand.acc_slot));
        let len0 = cg.call("i64", "osprey_list_length", "i8*", &[&incoming]);
        let empty = cg.emit_reg(format!("icmp eq i64 {len0}, 0"));
        all_empty = if all_empty == "1" {
            empty
        } else {
            cg.emit_reg(format!("and i1 {all_empty}, {empty}"))
        };
    }
    let reserve_lbl = cg.fresh_label();
    cg.emit(format!(
        "br i1 {all_empty}, label %{reserve_lbl}, label %{slow_pre}"
    ));
    cg.start_block(&reserve_lbl);
    let mut all_ok = String::from("1");
    let mut writes = Vec::with_capacity(candidates.len());
    for cand in candidates {
        let (ok, slots) = reserve_exact(cg, &cand.acc_slot, &cand.made, &cand.cur, want);
        all_ok = if all_ok == "1" {
            ok
        } else {
            cg.emit_reg(format!("and i1 {all_ok}, {ok}"))
        };
        writes.push(FastWrite {
            owner_slot: cand.cur.owner.clone(),
            slots,
        });
    }
    cg.emit(format!(
        "br i1 {all_ok}, label %{fast_pre}, label %{slow_pre}"
    ));
    writes
}

fn probe_read_span(
    cg: &mut Codegen,
    list_op: &str,
    start: &str,
    want: &str,
    probe_lbl: &str,
    next_ok: &str,
    slow_pre: &str,
) -> FastRead {
    cg.start_block(probe_lbl);
    let dummy = cg.hoist_slot("i64");
    let scratch = cg.hoist_slot(READ_CURSOR);
    cg.emit(format!("store i64 0, i64* {dummy}"));
    let handle = cg.emit_reg(format!("bitcast {READ_CURSOR}* {scratch} to i8*"));
    let found = cg.call(
        "i32",
        "osprey_list_read_chunk",
        "i8*, i64, i64*, i8*",
        &[list_op, start, &dummy, &handle],
    );
    let hit = cg.emit_reg(format!("icmp ne i32 {found}, 0"));
    let check_lbl = cg.fresh_label();
    cg.emit(format!(
        "br i1 {hit}, label %{check_lbl}, label %{slow_pre}"
    ));
    cg.start_block(&check_lbl);
    let from = load_cursor_field(cg, &scratch, 0, "i64");
    let count = load_cursor_field(cg, &scratch, 1, "i64");
    let slots = load_cursor_field(cg, &scratch, 2, "i64*");
    let packed = load_cursor_field(cg, &scratch, 3, "i64");
    let in_words = cg.emit_reg(format!("icmp eq i64 {packed}, 0"));
    let covers = span_covers_range(cg, &from, &count, start, want);
    let covers = cg.emit_reg(format!("and i1 {covers}, {in_words}"));
    cg.emit(format!(
        "br i1 {covers}, label %{next_ok}, label %{slow_pre}"
    ));
    FastRead {
        list_operand: list_op.to_owned(),
        slots,
        from,
    }
}

fn load_cursor_field(cg: &mut Codegen, scratch: &str, field: u8, ty: &str) -> String {
    let ptr = cg.emit_reg(format!(
        "getelementptr {READ_CURSOR}, {READ_CURSOR}* {scratch}, i32 0, i32 {field}"
    ));
    cg.emit_reg(format!("load {ty}, {ty}* {ptr}"))
}

/// Overflow-free proof that `0 <= from <= start` and `end <= from + count`.
fn span_covers_range(cg: &mut Codegen, from: &str, count: &str, start: &str, want: &str) -> String {
    let from_nonneg = cg.emit_reg(format!("icmp sge i64 {from}, 0"));
    let ge_from = cg.emit_reg(format!("icmp sge i64 {start}, {from}"));
    let off = cg.emit_reg(format!("sub i64 {start}, {from}"));
    let in_chunk = cg.emit_reg(format!("icmp slt i64 {off}, {count}"));
    let rem = cg.emit_reg(format!("sub i64 {count}, {off}"));
    let fits = cg.emit_reg(format!("icmp sle i64 {want}, {rem}"));
    let a = cg.emit_reg(format!("and i1 {from_nonneg}, {ge_from}"));
    let b = cg.emit_reg(format!("and i1 {in_chunk}, {fits}"));
    cg.emit_reg(format!("and i1 {a}, {b}"))
}

fn emit_fast_loop<R, L, E>(
    cg: &mut Codegen,
    prep: &PreparedSelfTco,
    plan: &FastSpanPlan<'_>,
    fast_pre: &str,
    (reads, writes): (Vec<FastRead>, Vec<FastWrite>),
    gc_roots: &[String],
    emitters: &mut LoopEmitters<'_, L, E>,
) -> Result<Option<R>>
where
    L: FnMut(&mut Codegen, &Expr) -> Result<Value>,
    E: FnMut(&mut Codegen, Value) -> Result<R>,
{
    let fast_hdr = cg.fresh_label();
    cg.start_block(fast_pre);
    cg.emit(format!("br label %{fast_hdr}"));
    cg.enter_loop(&fast_hdr);
    cg.start_block(&fast_hdr);
    crate::arc::push_frame(cg, crate::arc::FrameKind::Scope);
    let loop_frame_depth = cg.arc.frame_depth();
    let loaded = load_varying_params(cg, &prep.varying);
    if crate::effects::fn_needs_deadline_poll(cg, &prep.name) {
        crate::effects::emit_deadline_poll(cg);
    }
    let idx_operand = loaded
        .iter()
        .find(|(idx, _, _)| *idx == plan.idx_index)
        .map_or_default(|(_, _, val)| val.operand.clone());
    let cond = cg.emit_reg(format!("icmp slt i64 {idx_operand}, {}", plan.end));
    let true_lbl = cg.fresh_label();
    let false_lbl = cg.fresh_label();
    cg.emit(format!(
        "br i1 {cond}, label %{true_lbl}, label %{false_lbl}"
    ));

    let hdr_arc = cg.arc.clone();
    install_tail_state(
        cg,
        prep,
        &fast_hdr,
        loop_frame_depth,
        Some(ActiveFastSpan {
            idx_operand,
            reads,
            writes,
        }),
    );

    cg.start_block(&true_lbl);
    cg.tail.position = TailPosition::body(cg);
    let true_val = (emitters.lower_expr)(cg, plan.body_true)?;
    cg.tail.fast_span = None;
    let mut ret = None;
    if !cg.tail.jumped && !true_val.is_never() {
        clear_gc_read_roots(cg, gc_roots);
        super::accumulator::flush_self_tco_deferred(cg);
        ret = Some((emitters.emit_exit)(cg, true_val)?);
    } else if !cg.tail.jumped {
        cg.emit("unreachable");
    }

    cg.arc = hdr_arc;
    for (_, name, val) in loaded {
        cg.bind(name, val);
    }
    cg.tail.position = TailPosition::body(cg).inside();
    cg.tail.jumped = false;
    cg.tail.fast_span = None;
    cg.start_block(&false_lbl);
    clear_gc_read_roots(cg, gc_roots);
    let false_val = (emitters.lower_expr)(cg, plan.body_false)?;
    if false_val.is_never() {
        cg.emit("unreachable");
    } else {
        super::accumulator::flush_self_tco_deferred(cg);
        let r = (emitters.emit_exit)(cg, false_val)?;
        if ret.is_none() {
            ret = Some(r);
        }
    }
    cg.leave_loop();
    Ok(ret)
}

fn emit_slow_loop<R, L, E>(
    cg: &mut Codegen,
    prep: &PreparedSelfTco,
    full_body: &Expr,
    slow_pre: &str,
    gc_roots: &[String],
    emitters: &mut LoopEmitters<'_, L, E>,
) -> Result<Option<R>>
where
    L: FnMut(&mut Codegen, &Expr) -> Result<Value>,
    E: FnMut(&mut Codegen, Value) -> Result<R>,
{
    let slow_hdr = cg.fresh_label();
    cg.start_block(slow_pre);
    clear_gc_read_roots(cg, gc_roots);
    cg.emit(format!("br label %{slow_hdr}"));
    cg.enter_loop(&slow_hdr);
    cg.start_block(&slow_hdr);
    crate::arc::push_frame(cg, crate::arc::FrameKind::Scope);
    let loop_frame_depth = cg.arc.frame_depth();
    drop(load_varying_params(cg, &prep.varying));
    if crate::effects::fn_needs_deadline_poll(cg, &prep.name) {
        crate::effects::emit_deadline_poll(cg);
    }
    install_tail_state(cg, prep, &slow_hdr, loop_frame_depth, None);
    cg.tail.position = TailPosition::body(cg);
    let body_val = (emitters.lower_expr)(cg, full_body)?;
    let ret = if !cg.tail.jumped && !body_val.is_never() {
        super::accumulator::flush_self_tco_deferred(cg);
        Some((emitters.emit_exit)(cg, body_val)?)
    } else {
        if !cg.tail.jumped {
            cg.emit("unreachable");
        }
        None
    };
    cg.leave_loop();
    Ok(ret)
}

fn install_tail_state(
    cg: &mut Codegen,
    prep: &PreparedSelfTco,
    loop_label: &str,
    loop_frame_depth: usize,
    fast_span: Option<ActiveFastSpan>,
) {
    let state = SelfTailLoop {
        name: prep.name.clone(),
        param_names: prep.param_names.clone(),
        loop_label: loop_label.to_owned(),
        loop_frame_depth,
        varying: prep.varying.clone(),
        invariants: prep.invariants.clone(),
        wasm_remainder: prep.wasm_remainder.clone(),
        non_tail_self_ref: prep.non_tail_self_ref,
    };
    cg.tail = TailState {
        active: Some(state),
        position: TailPosition::body(cg),
        arm_position: TailPosition::default(),
        jumped: false,
        owned_inserts: std::mem::take(&mut cg.tail.owned_inserts),
        append_fold: None,
        deferred_cursors: std::mem::take(&mut cg.tail.deferred_cursors),
        fast_span,
    };
}
