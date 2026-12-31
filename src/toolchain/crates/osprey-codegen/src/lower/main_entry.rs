//! What `main` runs around the program: the runtime anchors it starts with, the
//! file-scope statements, and the exit status of a test program.
use crate::builder::Codegen;
use crate::error::Result;
use osprey_ast::{Expr, Stmt};

/// The first anchor every `main` starts with.
const FIRST_BOOT: &str = "call void @osp_prof_boot()";

/// Fail a test program that exits before its plan [TESTING-EXIT]. Whether the
/// program tests anything is known only once `main` is lowered, so the call
/// goes back in at the top. Exit handlers run last-armed first: ahead of every
/// other boot call, this one ends the process after the leak report and the
/// coverage dump are out.
pub(super) fn arm_test_exit(cg: &mut Codegen) -> Result<()> {
    cg.add_extern("declare void @osp_test_arm()");
    cg.emit_before(FIRST_BOOT, "call void @osp_test_arm()")
}

/// Lower the file-scope statement `stmt`, followed by `rest` and a declared
/// main's body `entry`. Publishing and releasing a file binding belong to that
/// statement, not to main's first source line [DEBUGGER-BINDING-LIFETIME].
pub(super) fn lower_file_statement(
    cg: &mut Codegen,
    stmt: &Stmt,
    rest: &[&Stmt],
    entry: Option<&Expr>,
) -> Result<()> {
    let _ = cg.set_debug_position(crate::stmt::stmt_position(stmt));
    crate::arc::begin_file_statement(cg, stmt, rest, entry);
    let lowered = crate::stmt::gen_local_stmt(cg, stmt);
    crate::arc::end_moves(cg);
    lowered?;
    crate::stmt::publish_binding(cg, stmt)?;
    crate::arc::release_dead_after(cg, rest, entry);
    Ok(())
}

/// The runtime anchors `main` starts with, before any user code runs.
pub(super) fn emit_main_boot(cg: &mut Codegen) {
    // Anchor the profiler into the link and give it a deterministic activation
    // point: static archives only extract referenced objects, so without this
    // call a fiber-less program would link no profiler at all. A no-op unless
    // OSPREY_PROFILE is set [PROF-ACTIVATE-ENV], docs/specs/tooling/0028-Profiler.md.
    cg.add_extern("declare void @osp_prof_boot()");
    cg.emit(FIRST_BOOT);
    // Anchor the MEMORY backend the same way: an allocation-free program
    // would otherwise extract no backend object from the archive, and the ARC
    // leak sentinel (armed by OSPREY_ARC_DEBUG) must print even for a program
    // that never allocates — the differential harness requires the sentinel
    // for every passing arc run, so its absence must mean "broken", never
    // "small program" [MEM-BACKENDS].
    cg.add_extern("declare void @osp_mem_boot()");
    cg.emit("call void @osp_mem_boot()");
    // Register every coverable line's counter before user code runs; the
    // init body is rendered after all lowering [TESTING-COVERAGE-CODEGEN].
    cg.cov_emit_boot();
}
