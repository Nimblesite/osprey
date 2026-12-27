//! [COVERAGE-PER-PROJECT] Per-project figures end to end: a C library
//! counts the runtime headers it includes, every node states its figures or
//! why it is exempt, a package records 0 until a gate measures it, and
//! `--projects` prints what `scripts/proof/record-proof-floors.py` writes.

use super::common::{field, fixture, json, run, SUM};

/// A Rust crate a quarter proved, a C runtime of two libraries (`lib` reads
/// `hdr.h`), and an emitted-IR program proving two of its three functions.
const CRATE: &str = r#"{"unit": "alpha", "kind": "rust", "total_lines": 0, "verified_lines": 0, "basis_points": 0,
  "functions": [{"name": "a", "file": "a.rs", "lines": 30, "proofs": []}, {"name": "b", "file": "a.rs", "lines": 10, "proofs": ["x-ir-lean"]}]}"#;
const RUNTIME: &str = r#"{"unit": "rt", "kind": "c", "total_lines": 0, "verified_lines": 0, "basis_points": 0,
  "functions": [{"name": "f", "file": "rt/lib.c", "lines": 10, "proofs": ["arc-ir-lean"]},
                {"name": "g", "file": "rt/hdr.h", "lines": 30, "proofs": []},
                {"name": "h", "file": "rt/other.c", "lines": 60, "proofs": ["arc-ir-lean"]}]}"#;
const DELTA: &str = r#"{"unit": "delta (--memory=arc)", "kind": "ir", "total_lines": 0, "verified_lines": 0, "basis_points": 0,
  "functions": [{"name": "safeAdd", "file": "d.osp", "lines": 30, "proofs": ["safety-ir-lean"]},
                {"name": "main", "file": "d.osp", "lines": 70, "proofs": []}]}"#;

const PACKAGE: &str = r#"{"unit": "src/osprey/packages/json", "kind": "osprey", "total_lines": 0, "verified_lines": 0, "basis_points": 0,
  "functions": [{"name": "json.ospml", "file": "json.ospml", "lines": 9, "proofs": []}]}"#;

fn repo() -> std::path::PathBuf {
    fixture(&[
        ("r/alpha.json", CRATE),
        ("r/rt.json", RUNTIME),
        ("r/delta.json", DELTA),
        ("r/json.json", PACKAGE),
        (
            "rt/lib.c",
            "#include \"hdr.h\"\n#include \"absent.h\"\nint f(void) { return 0; }\n",
        ),
        ("rt/hdr.h", "int g(void);\n"),
        ("rt/other.c", "int h(void) { return 1; }\n"),
    ])
}

/// Every kind of node: figures, an exemption, a package with code and IR.
fn thresholds(lib: &str, other: &str, delta: &str) -> String {
    format!(
        r#"{{"projects": {{
  "scores": {{"compiler": {{"formal_verification": {{"code": 25}}}},
              "emitted_ir": {{"formal_verification": {{"ir": 66.66, "ir_proved": ["f in rt/lib.c", "h in rt/other.c"]}}}}}},
  "rust": {{"alpha": {{"threshold": 95, "formal_verification": {{"code": 25}}}},
            "zed": {{"threshold": 0, "formal_verification_exempt": "editor host glue"}}}},
  "c_runtime": {{"lib": {{"threshold": 90, "formal_verification": {{"code": {lib}}}}},
                 "other": {{"threshold": 90, "formal_verification": {{"code": {other}}}}}}},
  "packages": {{"json": {{"threshold": 100, "formal_verification": {{"code": 0, "ir": 0, "ir_proved": []}}}}}},
  "editor": {{"vscode-extension": {{"threshold": 95, "formal_verification_exempt": "editor extension I/O"}}}},
  "emitted_ir": {{"delta (--memory=arc)": {{"formal_verification": {{"ir": {delta}, "ir_proved": ["safeAdd"]}}}}}}
}}}}"#
    )
}

#[test]
fn a_c_library_counts_its_headers_and_only_figures_from_30_percent_fail() {
    let dir = repo();
    let gate = |file: String| {
        std::fs::write(dir.join("t.json"), file).expect("write thresholds");
        let out = run(SUM, &dir, &["--ratchet", "t.json", "r"]);
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    };
    // lib = lib.c + hdr.h = 10/40 = 25%; other.c alone 60/60 = 100%; delta 30/100.
    let (code, text) = gate(thresholds("25", "100", "30"));
    assert_eq!(code, Some(0), "{text}");
    for note in [
        "projects.rust.alpha.formal_verification.code: 25.00% proved (recorded 25.00%; held exactly from 30%)",
        "projects.c_runtime.lib.formal_verification.code: 25.00% proved (recorded 25.00%",
        "projects.packages.json.formal_verification.code: 0.00% proved (recorded 0.00%",
        "projects.packages.json.formal_verification.ir: 0.00% proved (recorded 0.00%",
    ] {
        assert!(text.contains(note), "{note} in:\n{text}");
    }
    for silent in [
        "zed",
        "vscode-extension",
        "other.formal_verification",
        "delta (--memory=arc).formal_verification",
    ] {
        assert!(
            !text.contains(silent),
            "{silent} has nothing to report:\n{text}"
        );
    }
    // The header counts toward lib: a floor of 40% (lib.c alone would be 100%) fails below.
    let (code, text) = gate(thresholds("40", "100", "30"));
    assert_eq!(code, Some(1));
    assert!(text.contains("proof coverage (projects.c_runtime.lib.formal_verification.code) 25.00% is below the floor of 40.00%"), "{text}");
    // A program reaching 30% is held from then on; one below 30% never fails.
    let (code, text) = gate(thresholds("25", "100", "29.99"));
    assert_eq!(code, Some(1), "measured 30.00% is held:\n{text}");
    assert!(
        text.contains("rose to 30.00% above the floor of 29.99%"),
        "{text}"
    );
    for (lib, delta) in [("0", "30"), ("29.99", "30"), ("10", "30")] {
        let (code, text) = gate(thresholds(lib, "100", delta));
        assert_eq!(code, Some(0), "lib {lib} is reported only:\n{text}");
    }
    // A program proved to 30% or more with no node fails; an unproved one may go unnamed.
    let (code, text) = gate(
        thresholds("25", "100", "30").replace(r#""emitted_ir": {"delta"#, r#""retired": {"delta"#),
    );
    assert_eq!(
        code,
        Some(1),
        "a node under a kind no gate measures records 0:\n{text}"
    );
    assert!(text.contains("proof coverage (projects.retired.delta (--memory=arc).formal_verification.ir) 0.00% is below the floor of 30.00%"), "{text}");
    assert!(
        text.contains(r#"projects.emitted_ir."delta (--memory=arc)" is missing"#),
        "{text}"
    );
    let unnamed = r#"{"projects": {"rust": {"alpha": {"formal_verification": {"code": 25}}}}}"#;
    let (code, text) = gate(unnamed.to_owned());
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains(r#"projects.emitted_ir."delta (--memory=arc)" is missing: its emitted IR is 30.00% proved; record it"#), "{text}");
}

#[test]
fn the_measured_figures_print_as_json_for_the_record_script() {
    let dir = repo();
    std::fs::write(dir.join("t.json"), thresholds("0", "0", "0")).expect("write thresholds");
    let rows = json(&run(SUM, &dir, &["--projects", "t.json", "r"]));
    let rows = rows.as_array().expect("a list of figures");
    let row = |kind: &str, name: &str, figure: &str| {
        rows.iter()
            .find(|r| {
                field(r, "kind") == kind && field(r, "name") == name && field(r, "figure") == figure
            })
            .unwrap_or_else(|| panic!("{kind} {name} {figure} in {rows:?}"))
    };
    for (kind, name, figure, points) in [
        ("scores", "compiler", "code", 2_500),
        ("scores", "emitted_ir", "ir", 6_666),
        ("rust", "alpha", "code", 2_500),
        ("c_runtime", "lib", "code", 2_500),
        ("c_runtime", "other", "code", 10_000),
        ("packages", "json", "code", 0),
        ("packages", "json", "ir", 0),
        ("emitted_ir", "delta (--memory=arc)", "ir", 3_000),
    ] {
        assert_eq!(
            field(row(kind, name, figure), "basis_points"),
            points,
            "{kind} {name} {figure}"
        );
    }
    assert_eq!(
        field(row("emitted_ir", "delta (--memory=arc)", "ir"), "ir_proved"),
        &serde_json::json!(["safeAdd"])
    );
    assert_eq!(rows.len(), 8, "an exempt project has no row: {rows:?}");
    let renamed = thresholds("0", "0", "0").replace("delta (--memory=arc)", "gone (--memory=arc)");
    std::fs::write(dir.join("t.json"), renamed).expect("write thresholds");
    let refused = run(SUM, &dir, &["--projects", "t.json", "r"]);
    assert_eq!(
        refused.status.code(),
        Some(2),
        "a node no report measures is refused"
    );
    assert!(String::from_utf8_lossy(&refused.stderr)
        .contains("projects.emitted_ir.gone (--memory=arc): no ir units were measured for it"));
    let without = r#"{"projects": {"rust": {"alpha": {"formal_verification": {"code": 0}}}}}"#;
    std::fs::write(dir.join("t.json"), without).expect("write thresholds");
    let rows = json(&run(SUM, &dir, &["--projects", "t.json", "r"]));
    assert!(
        rows.as_array().expect("rows").iter().any(
            |r| field(r, "name") == "delta (--memory=arc)" && field(r, "basis_points") == 3_000
        ),
        "a program the file does not name yet still gets a row, so recording adds its node: {rows}"
    );
}

#[test]
fn every_project_states_its_figures_or_why_it_is_exempt() {
    let dir = repo();
    let refused = |file: &str| {
        std::fs::write(dir.join("t.json"), file).expect("write thresholds");
        let out = run(SUM, &dir, &["--ratchet", "t.json", "r"]);
        assert_eq!(out.status.code(), Some(2), "{file} is refused");
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let node = |body: &str| format!(r#"{{"projects": {{"rust": {{"alpha": {body}}}}}}}"#);
    for (body, why) in [
        (r#"{"threshold": 95}"#, "projects.rust.alpha has no formal_verification: record its code and IR figures, or formal_verification_exempt with the reason"),
        (r#"{"formal_verification": {"code": 1}, "formal_verification_exempt": "x"}"#, "has both formal_verification and formal_verification_exempt"),
        (r#"{"formal_verification_exempt": "  "}"#, "formal_verification_exempt must give the reason"),
        (r#"{"formal_verification_exempt": 3}"#, "invalid type: integer `3`, expected a string"),
        (r#"{"formal_verification": 25}"#, "invalid type: integer `25`, expected struct FormalVerification"),
        (r#"{"formal_verification": {}}"#, "names neither code nor ir"),
        (r#"{"formal_verification": {"code": 1, "proof": 2}}"#, "unknown field `proof`, expected one of `code`, `ir`, `ir_proved`"),
        (r#"{"formal_verification": {"code": "20"}}"#, "invalid type: string \"20\", expected f64"),
        (r#"{"formal_verification": {"code": 100.001}}"#, "two decimals"),
    ] {
        let message = refused(&node(body));
        assert!(message.contains("t.json") && message.contains(why), "{body}: {message}");
    }
    for (file, why) in [
        (
            r#"{"projects": {"rust": 3}}"#,
            "invalid type: integer `3`, expected a map",
        ),
        (
            r#"{"projects": {"c_runtime": {"nope": {"formal_verification": {"code": 0}}}}}"#,
            "projects.c_runtime.nope: no nope.c, .m or .h in rt",
        ),
        (
            r#"{"projects": {"emitted_ir": {"p": {"formal_verification_exempt": "x"}}}}"#,
            "projects.emitted_ir.p has no formal_verification",
        ),
    ] {
        let message = refused(file);
        assert!(message.contains(why), "{file}: {message}");
    }
    let bare = run(SUM, &dir, &["r", "--projects"]);
    assert_eq!(bare.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bare.stderr)
        .contains("--ratchet THRESHOLDS.json | --projects THRESHOLDS.json"));
}
