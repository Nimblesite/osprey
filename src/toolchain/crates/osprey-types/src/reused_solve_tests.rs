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

#[test]
fn unused_names_never_repeat_the_solve_of_a_checked_program() {
    for (what, source) in [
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
    ] {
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

/// Reusing the solve changes no answer on any corpus program that checks.
#[test]
fn a_reused_solve_finds_the_unused_names_of_a_fresh_one() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../osprey/tests");
    let mut compared = 0;
    for (flavor, path) in programs(Path::new(root)) {
        let source = std::fs::read_to_string(&path).unwrap_or_default();
        let parsed = osprey_syntax::parse_program_with_flavor(&source, flavor);
        if !parsed.errors.is_empty() {
            continue;
        }
        let Ok(checked) = crate::check_and_publish(&parsed.program) else {
            continue;
        };
        compared += 1;
        assert_eq!(
            checked.unused_symbols_for(&|_| false),
            crate::unused_symbols_for(&parsed.program, &|_| false),
            "{}",
            path.display()
        );
    }
    assert!(compared > 300, "only {compared} programs compared");
}
