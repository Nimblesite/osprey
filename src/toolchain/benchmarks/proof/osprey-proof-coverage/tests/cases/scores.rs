//! [PROOF-COVERAGE-SCORES] The two scores never mix, and a model, an example
//! program, a proof for picked inputs or a package never raises one.

use osprey_proof_coverage::report::{Function, Kind, Report};
use osprey_proof_coverage::scores::{scores, text};

use super::common::{fixture, run, SUM};

fn unit(name: &str, kind: Kind, functions: Vec<Function>) -> Report {
    Report::new(name.to_owned(), kind, functions)
}

fn function(name: &str, lines: u64, gate: Option<&str>) -> Function {
    let proofs = gate.into_iter().map(str::to_owned).collect();
    Function::new(name.to_owned(), "file", lines, proofs)
}

fn picked(name: &str) -> Function {
    Function {
        picked: vec!["arc-ir-lean".to_owned()],
        ..function(name, 9, None)
    }
}

/// A compiler of 200 lines, a runtime of 4 functions and 4 features.
fn base() -> Vec<Report> {
    let four = |names: [&str; 4]| names.map(|n| function(n, 1, None)).to_vec();
    vec![
        unit(
            "compiler",
            Kind::Rust,
            vec![function("a", 150, None), function("b", 50, None)],
        ),
        unit("runtime", Kind::C, four(["f", "g", "h", "i"])),
        unit(
            "features",
            Kind::Feature,
            four(["+ int", "- int", "* int", "% int"]),
        ),
    ]
}

fn figures(reports: &[Report]) -> (u64, u64) {
    let both = scores(reports);
    (both.compiler.basis_points, both.emitted_ir.basis_points)
}

#[test]
fn each_score_moves_only_with_its_own_code() {
    let mut reports = base();
    assert_eq!(figures(&reports), (0, 0));
    let both = scores(&reports);
    assert_eq!(
        (both.compiler.total, both.emitted_ir.total),
        (200, 8),
        "the unproven stays in"
    );
    reports.push(unit(
        "generated",
        Kind::Rust,
        vec![function("c", 50, Some("generated"))],
    ));
    assert_eq!(figures(&reports), (2_000, 0), "50 of 250 lines, and no IR");
    reports.push(unit(
        "more",
        Kind::C,
        vec![
            function("big", 9_000, Some("arc-ir-lean")),
            function("j", 1, None),
        ],
    ));
    assert_eq!(
        figures(&reports),
        (2_000, 1_000),
        "one of ten items, however long it is"
    );
    let both = scores(&reports);
    assert_eq!(both.emitted_ir.proved, ["big in file"]);
    let shown = text(&both);
    assert!(shown.contains("COMPILER SCORE: 20.00% (50/250 "), "{shown}");
    assert!(shown.contains("EMITTED IR SCORE: 10.00% (1/10 "), "{shown}");
    for lumped in ["TOTAL", "15.00%", "(51/260", "main goal"] {
        assert!(!shown.contains(lumped), "{lumped} in:\n{shown}");
    }
}

#[test]
fn nothing_else_raises_a_score() {
    let mut reports = base();
    reports.extend([
        unit(
            "example (--memory=arc)",
            Kind::Ir,
            vec![
                function("main", 80, Some("safety-ir-lean")),
                function("x", 1, None),
            ],
        ),
        unit(
            "example (--memory=gc)",
            Kind::Ir,
            vec![function("main", 80, Some("safety-ir-lean"))],
        ),
        unit(
            "unproven example",
            Kind::Ir,
            vec![function("main", 80, None)],
        ),
        unit(
            "bounded",
            Kind::Osprey,
            vec![function("grow", 70, Some("generated"))],
        ),
        unit(
            "other runtime",
            Kind::C,
            vec![picked("release"), function("#define MAKE", 5, None)],
        ),
    ]);
    assert_eq!(figures(&reports), (0, 0));
    let both = scores(&reports);
    assert_eq!((both.example_functions, both.example_programs), (2, 2));
    assert_eq!((both.picked_functions, both.package_lines), (1, 70));
    assert_eq!(
        both.emitted_ir.total, 9,
        "a macro is no function of the runtime"
    );
}

/// Reports with a compiler at 0% and one of two runtime functions proven.
fn repo() -> std::path::PathBuf {
    let report = |unit: &str, kind: &str, functions: &str| {
        format!(
            r#"{{"unit": "{unit}", "kind": "{kind}", "total_lines": 0, "verified_lines": 0, "basis_points": 0, "functions": [{functions}]}}"#
        )
    };
    let rust = report(
        "alpha",
        "rust",
        r#"{"name": "a", "file": "a.rs", "lines": 30, "proofs": []}"#,
    );
    let c = report(
        "rt",
        "c",
        r#"{"name": "f", "file": "rt/f.c", "lines": 3, "proofs": ["g"]}, {"name": "h", "file": "rt/f.c", "lines": 3, "proofs": [], "picked": ["g"]}"#,
    );
    fixture(&[("r/a.json", &rust), ("r/c.json", &c)])
}

#[test]
fn both_scores_are_recorded_apart_and_held_exactly_from_the_first_hundredth() {
    let dir = repo();
    let gate = |compiler: &str, ir: &str, proved: &str| {
        let file = format!(
            r#"{{"projects": {{"scores": {{"compiler": {{"formal_verification": {{"code": {compiler}}}}},
          "emitted_ir": {{"formal_verification": {{"ir": {ir}, "ir_proved": {proved}}}}}}}}}}}"#
        );
        std::fs::write(dir.join("t.json"), file).expect("write thresholds");
        let out = run(SUM, &dir, &["--ratchet", "t.json", "r"]);
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned()
                + &String::from_utf8_lossy(&out.stderr),
        )
    };
    let f = r#"["f in rt/f.c"]"#;
    let (code, shown) = gate("0", "50", f);
    assert_eq!(code, Some(0), "{shown}");
    for (compiler, ir, proved, says) in [
        (
            "0.01",
            "50",
            f,
            "projects.scores.compiler.formal_verification.code) 0.00% is below the floor of 0.01%",
        ),
        (
            "0",
            "50.01",
            f,
            "projects.scores.emitted_ir.formal_verification.ir) 50.00% is below",
        ),
        (
            "0",
            "2",
            f,
            "projects.scores.emitted_ir.formal_verification.ir) rose to 50.00%",
        ),
        (
            "0",
            "50",
            "[]",
            "new emitted IR proof emitted_ir :: f in rt/f.c",
        ),
        (
            "0",
            "50",
            r#"["f in rt/f.c", "h in rt/f.c"]"#,
            "PROOF LOST: emitted_ir :: h in rt/f.c",
        ),
    ] {
        let (code, shown) = gate(compiler, ir, proved);
        assert_eq!(code, Some(1), "{says} in:\n{shown}");
        assert!(shown.contains(says), "{says} in:\n{shown}");
    }
    for (file, status, says) in [
        (
            r#"{"projects": {}}"#,
            1,
            "projects.scores.compiler.formal_verification.code is missing",
        ),
        (
            r#"{"projects": {}}"#,
            1,
            "projects.scores.emitted_ir.formal_verification.ir is missing",
        ),
        (
            r#"{"projects": {"scores": {"all": {"formal_verification": {"code": 1}}}}}"#,
            2,
            "projects.scores.all: no score with that figure",
        ),
        (
            r#"{"projects": {"scores": {"compiler": {"formal_verification_exempt": "why"}}}}"#,
            2,
            "projects.scores.compiler has no formal_verification",
        ),
    ] {
        std::fs::write(dir.join("t.json"), file).expect("write thresholds");
        let out = run(SUM, &dir, &["--ratchet", "t.json", "r"]);
        let shown = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(status), "{shown}");
        assert!(shown.contains(says), "{says} in:\n{shown}");
    }
}
