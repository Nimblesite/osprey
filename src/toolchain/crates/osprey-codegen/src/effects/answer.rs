//! What a timed worker answers with is committed when it is ready, before the
//! `finally` that follows, so a cleanup that ends after the deadline doesn't lose
//! it: "a result committed before expiry survives cleanup" [ERR-DEADLINE].
//!
//! Only the caller knows whether the value of a call is that answer. A call that
//! is the last work of an answering function says so in a thread-local byte, and
//! the callee takes it first thing, which leaves the byte 0 for every other call.
//! A program without a timed spawn has neither.

use super::abort_ctx::is_wasm;
use crate::builder::Codegen;

const ANSWERS: &str = "@__osprey_answers";
const MOD_ANSWERS: u8 = 1 << 6;

/// The function being lowered is a timed worker's own.
pub(super) fn always(cg: &mut Codegen) {
    cg.abort.answers = Some(String::from("1"));
    cg.tail.position.last = true;
}

/// Learn first thing from the caller whether a timed worker answers with the
/// value of the closure being lowered.
pub(crate) fn ask(cg: &mut Codegen) {
    if !cg.abort_mod.has_timed_spawn {
        return;
    }
    declare(cg);
    let answers = cg.emit_reg(format!("load i8, i8* {ANSWERS}"));
    cg.emit(format!("store i8 0, i8* {ANSWERS}"));
    cg.abort.answers = Some(answers);
}

fn declare(cg: &mut Codegen) {
    if cg.abort_mod.take_once(MOD_ANSWERS) {
        let kind = if is_wasm(cg) || cg.symbolic {
            "global"
        } else {
            "thread_local global"
        };
        cg.add_global(format!("{ANSWERS} = internal {kind} i8 0"));
    }
}

/// The lines of the call of `%fp`, which the C runtime makes, telling the callee first that
/// its value answers a timed request, if so [ERR-FIBER-SERVER-DEADLINE].
pub(super) fn answering_call(cg: &mut Codegen, ret: &str, args: &str, timed: bool) -> String {
    let call = super::c_bridge::call_instr_for(ret, "%fp", args);
    if !timed {
        return call;
    }
    declare(cg);
    format!("  store i8 1, i8* {ANSWERS}\n{call}")
}

/// [`ask`] in the function `name`, if it has a use for the answer.
pub(crate) fn ask_in(cg: &mut Codegen, name: &str) {
    if cg.abort_mod.asking_fns.contains(name) {
        ask(cg);
    }
}

/// Tell `name`, which is called next, what this function was told, if that call
/// is the last thing it does.
pub(crate) fn pass_answer(cg: &mut Codegen, name: &str, last: bool) {
    store(cg, last && cg.abort_mod.asking_fns.contains(name));
}

/// [`pass_answer`] for a call through a function value, which always asks. The
/// call stands at `cg.tail.position`.
pub(crate) fn pass_answer_to_value(cg: &mut Codegen) {
    let last = std::mem::take(&mut cg.tail.position).last;
    store(cg, last);
}

fn store(cg: &mut Codegen, last: bool) {
    if let Some(answers) = cg.abort.answers.clone().filter(|_| last) {
        cg.emit(format!("store i8 {answers}, i8* {ANSWERS}"));
    }
}

/// Commit the running fiber's result, and answer whether it is in time.
pub(super) fn commit(cg: &mut Codegen) -> String {
    let committed = cg.call("i64", "fiber_commit_result", "", &[]);
    cg.emit_reg(format!("icmp ne i64 {committed}, 0"))
}

/// The value is ready: commit it if a timed worker answers with it. After the
/// deadline this changes nothing, and the worker is late.
pub(super) fn commit_answer(cg: &mut Codegen) {
    let Some(answers) = cg.abort.answers.clone() else {
        return;
    };
    let on = cg.emit_reg(format!("icmp ne i8 {answers}, 0"));
    let after = cg.open_guard(&on);
    drop(commit(cg));
    cg.emit(format!("br label %{after}"));
    cg.start_block(&after);
}
