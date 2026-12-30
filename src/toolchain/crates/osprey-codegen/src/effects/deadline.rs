//! Timed-fiber deadline polls and sealed `OSP_ABORT_DEADLINE` (`target == 1`)
//! propagation [ERR-DEADLINE] [ERR-MODEL-SEVEN].
//!
//! Programs with no `spawn(deadline: ...)` pay zero overhead: `record_deadlines`
//! leaves `has_timed_spawn == false`, so `effects_abort_abi` keeps `SwiftError`
//! / `None` and no deadline poll is emitted anywhere.

use super::abort_ctx::{
    abort_target_address, ctx_struct_ptr, emit_unhandled_die, is_wasm, wasm_target_address,
    ABORT_CTX_TY, ABORT_DEADLINE, ABORT_NONE,
};
use super::landing::landing_at;
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value};
use osprey_ast::{AstNode, Expr, Program, Stmt};
use std::collections::{HashMap, HashSet};

/// What a function does by itself, and which functions it calls.
#[derive(Default)]
struct Reach {
    blocks: bool,
    /// It has a `finally`, or calls a function value, which may have one.
    asks: bool,
    calls: HashSet<String>,
    /// The functions whose result it calls, after how many argument groups.
    curried: Vec<(String, usize)>,
    /// How many lambdas the body is, one inside the other: `f a b c` is two.
    lambdas: usize,
}

/// Scan `program` once before emitting functions: detect any `spawn(deadline: …)`
/// and, when present, mark every function that can reach a blocking channel or
/// fiber primitive (`select`, `await`, `recv`, `send`) or a handler turn so
/// even a bounded wait carries `%__ctx` and aborts on worker deadline expiry.
/// Marks those that ask whether a timed worker answers with their value too
/// ([`super::answer`]).
pub(crate) fn record_deadlines(cg: &mut Codegen, program: &Program) {
    let has_timed = program.statements.iter().any(stmt_has_timed_spawn);
    cg.abort_mod.has_timed_spawn = has_timed;
    if !has_timed {
        return;
    }
    let mut functions = HashMap::new();
    for stmt in &program.statements {
        collect_functions(stmt, &mut functions);
    }
    let known: HashMap<String, usize> = functions
        .iter()
        .map(|(name, reach)| (name.clone(), reach.lambdas))
        .collect();
    for reach in functions.values_mut() {
        reach.asks |= calls_a_value(reach, &known);
    }
    cg.abort_mod.blocking_fns = reaching(&functions, |reach| reach.blocks);
    cg.abort_mod.asking_fns = reaching(&functions, |reach| reach.asks);
}

type Functions = HashMap<String, Reach>;

/// Whether `reach` calls a function value that comes from elsewhere. A name that no
/// function has is a parameter's or a local's. The lambdas that a curried function
/// consists of are its own code [FLAVOR-ML-CURRY].
fn calls_a_value(reach: &Reach, known: &HashMap<String, usize>) -> bool {
    let unknown = |name: &str| {
        !known.contains_key(name) && osprey_types::builtin_function_type(name).is_none()
    };
    let past = |(name, groups): &(String, usize)| known.get(name).is_none_or(|own| own < groups);
    reach.calls.iter().any(|name| unknown(name)) || reach.curried.iter().any(past)
}

/// The functions that do what `does` asks, themselves or through one they call.
fn reaching(functions: &Functions, does: impl Fn(&Reach) -> bool) -> HashSet<String> {
    let mut callers: HashMap<&str, Vec<&str>> = HashMap::new();
    for (name, reach) in functions {
        for callee in &reach.calls {
            callers.entry(callee).or_default().push(name);
        }
    }
    let direct = functions.iter().filter(|(_, reach)| does(reach));
    let mut found: HashSet<String> = direct.map(|(name, _)| name.clone()).collect();
    let mut stack: Vec<String> = found.iter().cloned().collect();
    while let Some(callee) = stack.pop() {
        for parent in callers.get(callee.as_str()).into_iter().flatten() {
            if found.insert((*parent).to_owned()) {
                stack.push((*parent).to_owned());
            }
        }
    }
    found
}

fn stmt_has_timed_spawn(stmt: &Stmt) -> bool {
    let mut found = false;
    AstNode::Statement(stmt).for_each_child(|child| {
        if !found {
            found = match child {
                AstNode::Expression(e) => expr_has_timed_spawn(e),
                AstNode::Statement(s) => stmt_has_timed_spawn(s),
            };
        }
    });
    found
}

fn is_timed_http_listen(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Call {
            function,
            named_arguments,
            ..
        } if matches!(function.as_ref(), Expr::Identifier(name) if name == "httpListen")
            && named_arguments.iter().any(|arg| arg.name == "deadline")
    )
}

fn expr_has_timed_spawn(expr: &Expr) -> bool {
    if matches!(
        expr,
        Expr::Spawn {
            deadline: Some(_),
            ..
        }
    ) || is_timed_http_listen(expr)
    {
        return true;
    }
    let mut found = false;
    AstNode::Expression(expr).for_each_child(|child| {
        if !found {
            found = match child {
                AstNode::Expression(e) => expr_has_timed_spawn(e),
                AstNode::Statement(s) => stmt_has_timed_spawn(s),
            };
        }
    });
    found
}

fn collect_functions(stmt: &Stmt, functions: &mut Functions) {
    if let Stmt::Function {
        name,
        parameters,
        body,
        ..
    } = stmt
    {
        drop(functions.insert(name.clone(), reach_of(parameters, body)));
        return;
    }
    AstNode::Statement(stmt).for_each_child(|child| {
        if let AstNode::Statement(inner) = child {
            collect_functions(inner, functions);
        }
    });
}

fn reach_of(parameters: &[osprey_ast::Parameter], body: &Expr) -> Reach {
    let mut reach = Reach {
        lambdas: lambdas(body),
        ..Reach::default()
    };
    scan(AstNode::Expression(body), &mut reach);
    let mut given = parameters.iter();
    reach.asks |= given.any(|one| reach.calls.contains(&one.name));
    reach
}

fn lambdas(body: &Expr) -> usize {
    match body {
        Expr::Lambda { body, .. } => 1 + lambdas(body),
        _ => 0,
    }
}

fn scan(node: AstNode<'_>, reach: &mut Reach) {
    if let AstNode::Expression(expr) = node {
        reach.blocks |= blocks(expr);
        reach.asks |= asks(expr);
        if let Expr::Call { function, .. } = expr {
            match crate::curry::applied(function) {
                Some((name, 0)) => drop(reach.calls.insert(name.to_owned())),
                Some((name, groups)) => reach.curried.push((name.to_owned(), groups)),
                None => reach.asks = true,
            }
        }
    }
    node.for_each_child(|child| scan(child, reach));
}

const fn blocks(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Select { .. }
            | Expr::Await(_)
            | Expr::Recv(_)
            | Expr::Send { .. }
            | Expr::Perform { .. }
    )
}

/// Whether `expr` has a `finally`, or calls a method.
const fn asks(expr: &Expr) -> bool {
    match expr {
        Expr::Handler { finally, .. } => finally.is_some(),
        Expr::MethodCall { .. } => true,
        _ => false,
    }
}

/// Poll first thing in `name`, if it needs that.
pub(crate) fn poll_on_entry(cg: &mut Codegen, name: &str) {
    if fn_needs_deadline_poll(cg, name) {
        emit_deadline_poll(cg);
    }
}

/// True when `name` may diverge or run a blocking primitive in a program that
/// spawns timed fibers, so its entry / loop back-edges must poll the deadline.
fn fn_needs_deadline_poll(cg: &Codegen, name: &str) -> bool {
    if !cg.abort_mod.has_timed_spawn {
        return false;
    }
    cg.abort_mod.blocking_fns.contains(name)
        || cg.prog.function_effects.get(name).is_some_and(|req| {
            req.unresolved_callbacks
                || req.unresolved_instances
                || req.operations.iter().any(|op| op == "div")
        })
}

/// Poll the monotonic clock for the current timed fiber; on expiry, raise the
/// sealed `OSP_ABORT_DEADLINE` abort so pending `finally` clauses run and inner
/// `try` handlers are bypassed [ERR-DEADLINE].
/// The clock call sits behind an inline load of the runtime's per-thread
/// armed flag, set only while an uncommitted timed fiber runs, so untimed
/// threads skip the call while every timed back-edge still polls. The flag's
/// address comes from one `osp_fiber_poll_armed_ptr()` call hoisted to the
/// function entry.
pub(crate) fn emit_deadline_poll(cg: &mut Codegen) {
    if !cg.abort_mod.has_timed_spawn {
        return;
    }
    let flag_p = poll_armed_ptr(cg);
    let armed = cg.emit_reg(format!("load i8, i8* {flag_p}"));
    let on = cg.emit_reg(format!("icmp ne i8 {armed}, 0"));
    let poll_lbl = cg.fresh_label();
    let skip_lbl = cg.fresh_label();
    let prof = cg.cold_branch_suffix();
    cg.emit(format!(
        "br i1 {on}, label %{poll_lbl}, label %{skip_lbl}{prof}"
    ));
    cg.start_block(&poll_lbl);
    emit_deadline_check(cg, "fiber_deadline_reached");
    cg.emit(format!("br label %{skip_lbl}"));
    cg.start_block(&skip_lbl);
}

fn poll_armed_ptr(cg: &mut Codegen) -> String {
    if let Some(reg) = &cg.abort.poll_armed {
        return reg.clone();
    }
    cg.add_extern("declare i8* @osp_fiber_poll_armed_ptr()");
    let reg = cg.hoist_entry("call i8* @osp_fiber_poll_armed_ptr()");
    cg.abort.poll_armed = Some(reg.clone());
    reg
}

/// Check whether the immediately preceding blocking runtime primitive
/// (`fiber_await`, `channel_recv`, `channel_send`, `channel_select`) exited due
/// to worker-deadline expiry without re-reading the clock, so a just-committed
/// value is never dropped and an expired raw `0`/`count` is never used.
pub(crate) fn emit_deadline_expired_check(cg: &mut Codegen) {
    emit_deadline_check(cg, "fiber_deadline_expired");
}

/// Runs `cleanup` where no deadline can end it, even one already past, so a
/// `finally` that calls a function runs whole [CANCEL-FINALLY]. Cleanup from the
/// runtime's finalizer stack is shielded there.
pub(super) fn shielded<T>(cg: &mut Codegen, cleanup: impl FnOnce(&mut Codegen) -> T) -> T {
    if !cg.abort_mod.has_timed_spawn {
        return cleanup(cg);
    }
    cg.call_void("fiber_shield_enter", "", &[]);
    let ran = cleanup(cg);
    cg.call_void("fiber_shield_leave", "", &[]);
    ran
}

fn emit_deadline_check(cg: &mut Codegen, runtime_fn: &str) {
    if !cg.abort_mod.has_timed_spawn {
        return;
    }
    let expired = cg.call("i64", runtime_fn, "", &[]);
    let hit = cg.emit_reg(format!("icmp ne i64 {expired}, 0"));
    branch_to_deadline_abort(cg, &hit);
}

/// A handler arm whose contested turn ran out of deadline budget raises the
/// deadline abort; an uncontested arm (a `finally` after expiry) still runs,
/// so the fiber's sticky expired flag is not consulted here [ERR-DEADLINE].
pub(crate) fn emit_turn_missed_abort(cg: &mut Codegen, acquired: &str) {
    if !cg.abort_mod.has_timed_spawn {
        return;
    }
    let hit = cg.emit_reg(format!("icmp eq i32 {acquired}, 0"));
    branch_to_deadline_abort(cg, &hit);
}

pub(super) fn branch_to_deadline_abort(cg: &mut Codegen, hit: &str) {
    let raise_lbl = cg.fresh_label();
    let cont = cg.fresh_label();
    let prof = cg.cold_branch_suffix();
    cg.emit(format!(
        "br i1 {hit}, label %{raise_lbl}, label %{cont}{prof}"
    ));
    cg.start_block(&raise_lbl);
    raise_deadline_abort(cg);
    cg.start_block(&cont);
}

fn raise_deadline_abort(cg: &mut Codegen) {
    let ctx_p = ctx_struct_ptr(cg);
    let tgt_p = abort_target_address(cg, Some(&ctx_p));
    cg.emit(format!("store i64 {ABORT_DEADLINE}, {tgt_p}"));
    super::abort_try::branch_to_outer_abort(cg, &ctx_p);
}

struct SavedWasmAbortCtx {
    context: String,
    slot: String,
    target: Option<String>,
}

fn save_wasm_abort_ctx(cg: &mut Codegen) -> Option<SavedWasmAbortCtx> {
    if !is_wasm(cg) {
        return None;
    }
    let ctx_p = ctx_struct_ptr(cg);
    let saved = cg.hoist_slot(ABORT_CTX_TY);
    let cur = cg.emit_reg(format!("load {ABORT_CTX_TY}, {ABORT_CTX_TY}* {ctx_p}"));
    cg.emit(format!(
        "store {ABORT_CTX_TY} {cur}, {ABORT_CTX_TY}* {saved}"
    ));
    cg.emit(format!(
        "store {ABORT_CTX_TY} zeroinitializer, {ABORT_CTX_TY}* {ctx_p}"
    ));
    let target = wasm_target_address(cg).map(|address| {
        let previous = cg.emit_reg(format!("load i64, {address}"));
        cg.emit(format!("store i64 {ABORT_NONE}, {address}"));
        previous
    });
    Some(SavedWasmAbortCtx {
        context: ctx_p,
        slot: saved,
        target,
    })
}

fn restore_wasm_abort_ctx(cg: &mut Codegen, saved: Option<&SavedWasmAbortCtx>) {
    if let Some(saved) = saved {
        let prev = cg.emit_reg(format!(
            "load {ABORT_CTX_TY}, {ABORT_CTX_TY}* {}",
            saved.slot
        ));
        cg.emit(format!(
            "store {ABORT_CTX_TY} {prev}, {ABORT_CTX_TY}* {}",
            saved.context
        ));
        if let Some(previous) = &saved.target {
            let address = abort_target_address(cg, Some(&saved.context));
            cg.emit(format!("store i64 {previous}, {address}"));
        }
    }
}

/// Lower a `spawn(deadline: ms)` worker thunk with a sealed deadline abort
/// boundary: normal completion commits before cleanup, while an expired worker
/// or deadline abort releases its slots and returns `0` so `run_fiber_body`
/// produces `Error { message: DeadlineExceeded }` [ERR-DEADLINE].
pub(crate) fn emit_timed_thunk_body(cg: &mut Codegen, e: &Expr) -> Result<Value> {
    let wasm_saved = save_wasm_abort_ctx(cg);
    let abort_lbl = cg.fresh_label();
    super::answer::always(cg);
    let (v, slots) = landing_at(cg, &abort_lbl, |cg| crate::expr::gen_body(cg, e))?;
    let slots = 0..slots.end;
    if v.is_never() {
        cg.emit("unreachable");
        emit_timed_abort_block(cg, &abort_lbl, slots, wasm_saved.as_ref());
        return Ok(Value::result("0", LType::I64));
    }
    let ok = super::answer::commit(cg);
    let ok_lbl = cg.fresh_label();
    let expired_lbl = cg.fresh_label();
    cg.emit(format!("br i1 {ok}, label %{ok_lbl}, label %{expired_lbl}"));

    cg.start_block(&ok_lbl);
    let wrapped = wrap_committed_value(cg, v, wasm_saved.as_ref())?;

    cg.start_block(&expired_lbl);
    crate::arc::release_slot_range(cg, slots.clone());
    restore_wasm_abort_ctx(cg, wasm_saved.as_ref());
    cg.emit("ret i64 0");

    emit_timed_abort_block(cg, &abort_lbl, slots, wasm_saved.as_ref());
    Ok(wrapped)
}

/// The type of a timed worker's result that came in time.
fn in_time(ty: osprey_types::Type) -> osprey_types::Type {
    let expired = osprey_types::Type::con(osprey_types::names::DEADLINE_EXCEEDED, vec![]);
    osprey_types::Type::con(osprey_types::names::RESULT, vec![ty, expired])
}

fn wrap_committed_value(
    cg: &mut Codegen,
    v: Value,
    wasm_saved: Option<&SavedWasmAbortCtx>,
) -> Result<Value> {
    let v = crate::listlit::escaping(cg, v);
    let inner = v.ty;
    let (inferred, built) = (v.inferred_type.clone(), v.reified.clone());
    let mut wrapped = crate::result::make_ok(cg, v, inner)?;
    if let Some(ty) = inferred {
        wrapped.inferred_type = Some(in_time(ty));
    }
    wrapped.reified = built.map(in_time);
    crate::arc::escape_transfer(cg, &wrapped);
    let boxed = crate::conv::box_to_i64(cg, wrapped.clone());
    crate::arc::epilogue(cg, None);
    restore_wasm_abort_ctx(cg, wasm_saved);
    cg.emit(format!("ret i64 {}", boxed.operand));
    Ok(wrapped)
}

fn emit_timed_abort_block(
    cg: &mut Codegen,
    abort_lbl: &str,
    slots: std::ops::Range<usize>,
    wasm_saved: Option<&SavedWasmAbortCtx>,
) {
    cg.start_block(abort_lbl);
    let ctx_p = ctx_struct_ptr(cg);
    let tgt_p = abort_target_address(cg, Some(&ctx_p));
    let tgt = cg.emit_reg(format!("load i64, {tgt_p}"));
    let is_deadline = cg.emit_reg(format!("icmp eq i64 {tgt}, 1"));
    let bad_lbl = cg.open_guard(&is_deadline);
    cg.emit(format!("store i64 0, {tgt_p}"));
    crate::arc::release_slot_range(cg, slots);
    restore_wasm_abort_ctx(cg, wasm_saved);
    cg.emit("ret i64 0");
    cg.start_block(&bad_lbl);
    emit_unhandled_die(cg, "Abort", "unhandled");
}
