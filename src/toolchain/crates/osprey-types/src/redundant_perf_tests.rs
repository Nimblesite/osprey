//! Deterministic cost and scaling gates for [ANALYZER-PERF-SCC],
//! [ANALYZER-PERF-ROOTS] and [ANALYZER-PERF-GATE] (#467).

use std::fmt::Write as _;
use std::sync::atomic::Ordering;

use osprey_ast::Program;

fn parse(source: &str) -> Program {
    let parsed = osprey_syntax::parse_program(source);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    parsed.program
}

/// Multi-module projects with shared record field names (`id`, `val`) must
/// slice per binding group instead of re-inferring the whole program (#467).
#[test]
fn multi_module_slicing_bounds_work_to_binding_group() -> Result<(), String> {
    let mut source = format!(
        "type {} = {{ value: int }}\n",
        super::cost_tests::MODULE_WORK_SENTINEL
    );
    for m in 0..32 {
        writeln!(source, "module M{m} {{").map_err(|e| e.to_string())?;
        writeln!(source, "  type Rec{m} = {{ id: int, val: int }}").map_err(|e| e.to_string())?;
        writeln!(source, "  fn pin{m}(x: int) -> int = x").map_err(|e| e.to_string())?;
        writeln!(source, "  fn read{m}(r: Rec{m}) = r.id + r.val").map_err(|e| e.to_string())?;
        writeln!(source, "}}").map_err(|e| e.to_string())?;
    }
    let program = parse(&source);
    let checked = crate::check_and_publish(&program, &[]).map_err(|e| format!("{e:?}"))?;
    super::cost_tests::MODULE_FN_WORK.store(0, Ordering::Relaxed);
    let found = checked.redundant_annotation_sites(|_| true, &|_| false);
    let fn_work = super::cost_tests::MODULE_FN_WORK.load(Ordering::Relaxed);
    assert_eq!(found.len(), 32, "one redundant annotation per module");
    // 64 functions across 32 modules; without module slicing, ~100 trials x 64
    // functions = ~6,400 function solves. With module slicing, each suspect
    // trial infers only its own binding group (< 12x the 64 functions).
    assert!(
        fn_work <= 12 * 64,
        "multi-module function work {fn_work} exceeded bound (expected <= {})",
        12 * 64
    );
    Ok(())
}

/// Sites owned by another project's manifest (`owned == false`) are neither
/// erased nor proved when checking a dependent project ([ANALYZER-PERF-ROOTS]).
#[test]
fn owned_scope_skips_foreign_project_sites_completely() -> Result<(), String> {
    let mut source = format!(
        "type {} = {{ value: int }}\n",
        super::cost_tests::FOREIGN_WORK_SENTINEL
    );
    for m in 0..30 {
        writeln!(source, "fn foreign{m}(x: int) -> int = x").map_err(|e| e.to_string())?;
    }
    let local_start_line = u32::try_from(source.lines().count() + 1).unwrap_or(u32::MAX);
    writeln!(source, "fn local0(x: int) -> int = x").map_err(|e| e.to_string())?;
    writeln!(source, "fn local1(x: int) -> int = x").map_err(|e| e.to_string())?;
    let program = parse(&source);
    let checked = crate::check_and_publish(&program, &[]).map_err(|e| format!("{e:?}"))?;
    super::cost_tests::FOREIGN_WORK.store(0, Ordering::Relaxed);
    let found = checked.redundant_annotation_sites_owned(
        |pos| pos.is_some_and(|at| at.line >= local_start_line),
        &|_| false,
    );
    let work = super::cost_tests::FOREIGN_WORK.load(Ordering::Relaxed);
    assert_eq!(found.len(), 2, "only the 2 local sites are reported");
    assert!(
        work <= 6 * program.statements.len(),
        "foreign sites caused excessive work: {work}"
    );
    Ok(())
}
