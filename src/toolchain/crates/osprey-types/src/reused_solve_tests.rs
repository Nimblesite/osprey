//! The check's one solve answers for unused names too, whatever elaboration
//! rewrote: counted in function bodies inferred. [ANALYZER-PERF-BASELINE]

use crate::check::LATE_TRIAL_BODY_CHECKS;
use crate::located_corpus_tests::programs;
use osprey_ast::Program;
use std::path::Path;

fn program(source: &str) -> Program {
    let parsed = osprey_syntax::parse_program(source);
    assert_eq!(parsed.errors, Vec::new(), "{source}");
    parsed.program
}

/// Every rewrite elaboration makes before the solve, over the same finding.
const REWRITTEN: [(&str, &str); 4] = [
    ("plain", "fn late_trial_body(spare: int) = 1\n"),
    (
        "an object literal in its declared record",
        "type P = { x: int }\nfn point() -> P = { x: 1 }\nfn late_trial_body(spare: int) = point().x\n",
    ),
    (
        "a builtin used as a value",
        "fn late_trial_body(spare: int) = mapList([1, 2], toString)\n",
    ),
    (
        "a static handler over an object literal",
        "static effect Size { get: fn() -> int }\ntype P = { x: int }\nfn point() -> P = { x: 1 }\nfn late_trial_body(spare: int) = { handle static Size { get => 2 }\nperform Size.get() + point().x }\n",
    ),
];

#[test]
fn unused_names_never_repeat_the_solve_of_a_checked_program() {
    for (what, source) in REWRITTEN {
        let program = program(source);
        let checked = crate::check_and_publish(&program)
            .unwrap_or_else(|errors| panic!("{what}: {errors:?}"));
        LATE_TRIAL_BODY_CHECKS.with(|bodies| bodies.set(0));
        let unused = checked.unused_symbols_for(&|_| false);
        let bodies = LATE_TRIAL_BODY_CHECKS.with(std::cell::Cell::get);
        let names: Vec<_> = unused.iter().map(|symbol| symbol.name.as_str()).collect();
        assert_eq!(names, ["spare"], "{what}");
        assert_eq!(bodies, 0, "{what}: the program was solved again");
        assert_eq!(unused, crate::unused_symbols_for(&program, &|_| false));
    }
}

const SIGNAL_FORWARDER: &str = "\
static effect Signal { read: fn() -> int }
effect Boxed<T> { get: fn() -> T }
fn leaf() -> int = perform Signal.read()
fn invoke(work: fn() -> int) -> int = work()
fn forward(work: fn() -> int) -> List<string> = signalDependencies(work)
fn late_trial_body(spare: int) -> int = {
    handle static Signal { read => 1 }
    handle Boxed { get => 1 }
    let _ = forward(leaf)
    let _ = invoke(fn() => leaf())
    let x: int = 1
    x + perform Boxed.get()
}
";

#[test]
fn a_signal_forwarder_reuses_one_source_solve_across_warning_passes() {
    let source = program(SIGNAL_FORWARDER);
    let checked = crate::check_and_publish(&source).expect("forwarder checks");
    let types_a = checked.source_types_arc().expect("source types cached");
    let before = crate::effect_check_count();
    let unused = checked.unused_symbols_for(&|_| false);
    let types_b = checked.source_types_arc().expect("source types reused");
    let after_reuse = crate::effect_check_count() - before;
    let callbacks = checked.redundant_callbacks();
    let callback_checks = crate::effect_check_count() - before - after_reuse;
    let names: Vec<_> = unused.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["spare"]);
    assert_eq!(callbacks, crate::redundant_callbacks(&source));
    assert!(std::sync::Arc::ptr_eq(&types_a, &types_b));
    assert_eq!(after_reuse, 0, "cached source solve was repeated");
    assert_eq!(callback_checks, 1, "baseline was recomputed for callbacks");
}

#[test]
fn discard_codegen_releases_lowered_ast_while_keeping_diagnostics_and_source_types() {
    for source_text in [REWRITTEN[0].1, SIGNAL_FORWARDER] {
        let source = program(source_text);
        let mut checked = crate::check_and_publish(&source).expect("checks");
        checked.discard_codegen();
        let names: Vec<_> = checked
            .unused_symbols_for(&|_| false)
            .into_iter()
            .map(|s| s.name)
            .collect();
        let types = checked.source_types_arc().expect("source types kept");
        let (lowered, _) = checked.into_parts();
        assert_eq!(names, ["spare"]);
        assert!(types.functions.contains_key("late_trial_body"));
        assert_eq!(lowered.statements.len(), 0);
    }
}

/// The unused names of the corpus program at `path` from the check's solve and
/// from a fresh one; `None` when it does not check.
fn both_ways(flavor: osprey_syntax::Flavor, path: &Path) -> Option<[Vec<crate::UnusedSymbol>; 2]> {
    let source = std::fs::read_to_string(path).ok()?;
    let parsed = osprey_syntax::parse_program_with_flavor(&source, flavor);
    if !parsed.errors.is_empty() {
        return None;
    }
    let checked = crate::check_and_publish(&parsed.program).ok()?;
    let reused = checked.unused_symbols_for(&|_| false);
    Some([
        reused,
        crate::unused_symbols_for(&parsed.program, &|_| false),
    ])
}

/// Reusing the solve changes no answer on any corpus program that checks.
#[test]
fn a_reused_solve_finds_the_unused_names_of_a_fresh_one() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../osprey/tests");
    let mut compared = 0;
    for (flavor, path) in programs(Path::new(root)) {
        let Some([reused, fresh]) = both_ways(flavor, &path) else {
            continue;
        };
        compared += 1;
        assert_eq!(reused, fresh, "{}", path.display());
    }
    assert!(compared > 300, "only {compared} programs compared");
}
