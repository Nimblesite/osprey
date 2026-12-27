//! [PROOF-COVERAGE-SUM] `proof-coverage-sum` end to end: every unit, recomputed
//! totals, the ratchet and refused input.

use super::common::{field, fixture, json, run, SUM};

/// A report claiming far more than its functions show; the sum must not trust it.
const TAMPERED: &str = r#"{"unit": "alpha", "kind": "rust", "total_lines": 999, "verified_lines": 999, "basis_points": 10000,
  "functions": [{"name": "a", "file": "a.rs", "lines": 30, "proofs": []}]}"#;
const PROVED: &str = r#"{"unit": "beta", "kind": "c", "total_lines": 20, "verified_lines": 10, "basis_points": 5000,
  "functions": [{"name": "g", "file": "beta/g.c", "lines": 10, "proofs": ["arc-ir-lean"]}, {"name": "h", "file": "beta/g.c", "lines": 10, "proofs": []}]}"#;
const EMPTY: &str = r#"{"unit": "gamma (--memory=arc)", "kind": "ir", "total_lines": 0, "verified_lines": 0, "basis_points": 0, "functions": []}"#;

fn reports() -> std::path::PathBuf {
    fixture(&[
        ("r/alpha.json", TAMPERED),
        ("r/beta.json", PROVED),
        ("r/gamma.json", EMPTY),
        ("r/notes.txt", "not a report"),
        (
            "beta/g.c",
            "int g(void) { return 0; }\nint h(void) { return 1; }\n",
        ),
    ])
}

#[test]
fn sums_units_worst_first_and_recomputes_every_total() {
    let dir = reports();
    let output = run(SUM, &dir, &["r"]);
    assert!(output.status.success());
    let table = String::from_utf8_lossy(&output.stdout).into_owned();
    let rows: Vec<&str> = table.lines().collect();
    assert_eq!(
        rows.len(),
        11,
        "header, three units, a blank line, two scores and four lines on what is in neither:\n{table}"
    );
    assert!(
        rows.first()
            .is_some_and(|r| r.starts_with("unit") && r.contains("proved")),
        "{table}"
    );
    assert!(
        rows.get(1).is_some_and(|r| r.starts_with("alpha")
            && r.contains("0/1")
            && r.contains("0/30")
            && r.ends_with("0.00%")),
        "tampered totals are recomputed:\n{table}"
    );
    assert!(
        rows.get(2)
            .is_some_and(|r| r.starts_with("gamma") && r.contains(" ir ") && r.ends_with("0.00%")),
        "{table}"
    );
    assert!(
        rows.get(3).is_some_and(|r| r.starts_with("beta")
            && r.contains("1/2")
            && r.contains("10/20")
            && r.ends_with("50.00%")),
        "{table}"
    );
    assert_eq!(
        rows.get(5..),
        Some(
            &[
                "COMPILER SCORE: 0.00% (0/30 lines of the compiler's own code)",
                "EMITTED IR SCORE: 50.00% (1/2 runtime functions and language features, for every input)",
                "In neither score:",
                "  example programs: 0 functions proven in 0 programs",
                "  runtime functions proven only for inputs somebody picked: 0",
                "  Osprey package lines generated from proven Lean: 0",
            ][..]
        ),
        "{table}"
    );
    let total = json(&run(SUM, &dir, &["--json", "r/beta.json", "r/alpha.json"]));
    let units: Vec<&str> = field(&total, "units")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|u| field(u, "unit").as_str())
        .collect();
    assert_eq!(units, ["alpha", "beta"]);
    let beta = field(&total, "units").get(1).cloned().unwrap_or_default();
    assert_eq!(field(&beta, "verified_functions"), 1);
    assert_eq!(field(&beta, "kind"), "c");
}

#[test]
fn refuses_unknown_flags_duplicates_and_missing_reports() {
    let dir = reports();
    // One floor over everything would add the two scores together.
    let lumped = run(SUM, &dir, &["r", "--min", "0"]);
    assert_eq!(lumped.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&lumped.stderr).contains("usage: proof-coverage-sum"));
    let unknown = run(SUM, &dir, &["--max", "3", "r"]);
    assert_eq!(unknown.status.code(), Some(2));
    let twice = run(SUM, &dir, &["r", "r/alpha.json"]);
    assert_eq!(twice.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&twice.stderr).contains("unit alpha is already counted"));
    let none = run(SUM, &dir, &[]);
    assert_eq!(none.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&none.stderr).contains("no reports"));
    let absent = run(SUM, &dir, &["r/absent.json"]);
    assert!(String::from_utf8_lossy(&absent.stderr).contains("absent.json"));
    let garbled = fixture(&[("bad.json", "{\"unit\": 3}")]);
    let refused = run(SUM, &garbled, &["bad.json"]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("bad.json"));
}

/// The two scores of `reports()`, each a node of its own.
const SCORES: &str = r#""scores": {"compiler": {"formal_verification": {"code": 0}},
  "emitted_ir": {"formal_verification": {"ir": 50, "ir_proved": ["g in beta/g.c"]}}}"#;

/// Thresholds for the `reports()` fixture: the Rust crate `alpha` (0/30 =
/// 0%), the C library `g` (`beta/g.c`, 10/20 = 50%) and the empty emitted-IR
/// program `gamma` (0%), each figure under its own project node.
fn floors(alpha: &str, g: &str, gamma: &str) -> String {
    format!(
        r#"{{"projects": {{{SCORES}, "rust": {{"alpha": {{"formal_verification": {{"code": {alpha}}}}}}},
  "c_runtime": {{"g": {{"formal_verification": {{"code": {g}}}}}}},
  "emitted_ir": {{"gamma (--memory=arc)": {{"formal_verification": {{"ir": {gamma}, "ir_proved": []}}}}}}}}}}"#
    )
}

const ALPHA: &str = "projects.rust.alpha.formal_verification.code";
const G: &str = "projects.c_runtime.g.formal_verification.code";
const GAMMA: &str = "projects.emitted_ir.gamma (--memory=arc).formal_verification.ir";

#[test]
fn the_ratchet_holds_each_project_figure_to_exactly_its_committed_floor() {
    let dir = reports();
    let write = |floor: String| std::fs::write(dir.join("floor.json"), floor).expect("write floor");
    let gate = |args: &[&str]| run(SUM, &dir, &[&["--ratchet", "floor.json"], args].concat());
    for exact in [
        ("0", "50", "0"),
        ("0.0", "50.0", "0"),
        ("0.00", "50.00", "0.00"),
    ] {
        write(floors(exact.0, exact.1, exact.2));
        let output = gate(&["r"]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "every figure equals its floor in {exact:?}"
        );
        assert!(
            !String::from_utf8_lossy(&output.stdout).contains("floor"),
            "{exact:?}"
        );
    }
    // From 30% up a figure is held exactly; a floor of 30% or more that the
    // measure falls under fails, in every kind of project.
    for ((alpha, g, gamma), at, shown) in [
        (("30.01", "50", "0"), ALPHA, "30.01"),
        (("0", "51", "0"), G, "51.00"),
        (("0", "50", "30"), GAMMA, "30.00"),
    ] {
        write(floors(alpha, g, gamma));
        let output = gate(&["r"]);
        assert_eq!(output.status.code(), Some(1), "{at} fell under {shown}");
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            text.contains(&format!("proof coverage ({at})"))
                && text.contains(&format!("is below the floor of {shown}%")),
            "{text}"
        );
        assert!(text.contains("never lower the floor"), "{text}");
    }
    for (g, now) in [("49.99", "50.00"), ("5.5", "50.00")] {
        write(floors("0", g, "0"));
        let output = gate(&["r"]);
        assert_eq!(
            output.status.code(),
            Some(1),
            "a gain in g over {g} must be locked in"
        );
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            text.contains(&format!("proof coverage ({G}) rose to {now}%")),
            "{text}"
        );
        assert!(
            text.contains(&format!("by setting {G} to {now} in floor.json")),
            "{text}"
        );
    }
    write(floors("31", "49", "0"));
    let both = String::from_utf8_lossy(&gate(&["r"]).stdout).into_owned();
    assert!(
        both.contains(&format!("({ALPHA}) 0.00% is below"))
            && both.contains(&format!("({G}) rose to 50.00%")),
        "every failing figure is reported:\n{both}"
    );
}

#[test]
fn a_figure_below_30_percent_is_reported_and_never_fails() {
    let dir = reports();
    let write = |floor: String| std::fs::write(dir.join("floor.json"), floor).expect("write floor");
    let gate = |args: &[&str]| run(SUM, &dir, &[&["--ratchet", "floor.json"], args].concat());
    // Below 30% a figure is reported, never failed, whichever way it moves.
    for (alpha, gamma) in [("20", "0"), ("29.99", "29.99"), ("0", "12.5")] {
        write(floors(alpha, "50", gamma));
        let output = gate(&["r"]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "alpha {alpha}, gamma {gamma} are reported only"
        );
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            text.contains(&format!(
                "{ALPHA}: 0.00% proved (recorded {}",
                if alpha.contains('.') {
                    alpha.to_owned()
                } else {
                    format!("{alpha}.00")
                }
            )),
            "{text}"
        );
        assert!(
            text.contains(&format!("{GAMMA}: 0.00% proved"))
                && text.contains("held exactly from 30%"),
            "{text}"
        );
    }
    write(r#"{"projects": {"scores": {"compiler": {"formal_verification": {"code": 0}}}, "c_runtime": {"g": {"formal_verification": {"code": 20}}}, "emitted_ir": {"gamma (--memory=arc)": {"formal_verification": {"ir": 0, "ir_proved": []}}}}}"#.to_owned());
    let as_json = gate(&["--json", "r/beta.json", "r/gamma.json"]);
    assert_eq!(
        as_json.status.code(),
        Some(1),
        "beta's library g is 50.00%, above its floor"
    );
    let text = String::from_utf8_lossy(&as_json.stdout);
    assert!(
        text.contains("rose to 50.00%") && text.contains("\"scores\""),
        "{text}"
    );
}

#[test]
fn malformed_or_unmeasurable_floor_files_are_refused() {
    let dir = reports();
    let write = |floor: &str| std::fs::write(dir.join("floor.json"), floor).expect("write floor");
    let gate = |args: &[&str]| run(SUM, &dir, &[&["--ratchet", "floor.json"], args].concat());
    let node = |figures: &str| {
        format!(
            r#"{{"projects": {{"emitted_ir": {{"gamma (--memory=arc)": {{"formal_verification": {figures}}}}}}}}}"#
        )
    };
    for (bad, why) in [
        ("abc".to_owned(), "expected value"),
        ("{}".to_owned(), "missing field `projects`"),
        (node(r#"{"ir": 0}"#), "has ir but no ir_proved"),
        (
            node(r#"{"code": 20, "ir_proved": []}"#),
            "has ir_proved but no ir",
        ),
        (
            node(r#"{"ir": 0, "ir_proved": ["f", "a"]}"#),
            "is not a sorted list",
        ),
        (
            node(r#"{"ir": 0, "ir_proved": ["f", "f"]}"#),
            "is not a sorted list",
        ),
        (
            node(r#"{"ir": 0, "ir_proved": ["gamma :: f"]}"#),
            "is not a sorted list",
        ),
        (
            node(r#"{"ir": 0, "ir_proved": [3]}"#),
            "invalid type: integer `3`, expected a string",
        ),
        (
            node(r#"{"ir": 0, "ir_proved": "f"}"#),
            "invalid type: string \"f\", expected a sequence",
        ),
        (
            node(r#"{"ir": 0, "ir_proved": [], "rest": 2}"#),
            "unknown field `rest`, expected one of `code`, `ir`, `ir_proved`",
        ),
        (
            node(r#"{"ir": "20", "ir_proved": []}"#),
            "invalid type: string \"20\", expected f64",
        ),
        (node(r#"{"ir": 20.123, "ir_proved": []}"#), "two decimals"),
        (node(r#"{"ir": -1, "ir_proved": []}"#), "two decimals"),
        (node(r#"{"ir": 101, "ir_proved": []}"#), "two decimals"),
        (
            "[20]".to_owned(),
            "invalid type: integer `20`, expected a string",
        ),
    ] {
        write(&bad);
        let output = gate(&["r"]);
        assert_eq!(
            output.status.code(),
            Some(2),
            "a floor file of {bad} is refused"
        );
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(
            message.contains("floor.json") && message.contains(why),
            "{bad}: {message}"
        );
    }
    write(&node(r#"{"ir": 0, "ir_proved": []}"#));
    let no_ir = run(SUM, &dir, &["--ratchet", "floor.json", "r/alpha.json"]);
    assert_eq!(
        no_ir.status.code(),
        Some(2),
        "a floor for a kind nothing measured is an error, not a pass"
    );
    assert!(String::from_utf8_lossy(&no_ir.stderr).contains("no ir units were measured"));
    let missing = run(SUM, &dir, &["--ratchet", "absent.json", "r"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("absent.json"));
    let no_file = run(SUM, &dir, &["r", "--ratchet"]);
    assert_eq!(no_file.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&no_file.stderr).contains("--ratchet THRESHOLDS.json"));
}

/// An emitted IR unit proving two functions, one unproved.
const DELTA: &str = r#"{"unit": "delta (--memory=arc)", "kind": "ir", "total_lines": 0, "verified_lines": 0, "basis_points": 0,
  "functions": [{"name": "safeAdd", "file": "d.osp", "lines": 30, "proofs": ["safety-ir-lean"]},
                {"name": "safeSub", "file": "d.osp", "lines": 10, "proofs": ["safety-ir-lean"]},
                {"name": "main", "file": "d.osp", "lines": 60, "proofs": []}]}"#;

#[test]
fn every_proved_emitted_ir_function_is_locked_in_by_name() {
    let dir = fixture(&[
        ("r/delta.json", DELTA),
        ("r/beta.json", PROVED),
        ("beta/g.c", ""),
    ]);
    let write = |ir: &str, proved: &str| {
        let floor = format!(
            r#"{{"projects": {{{SCORES}, "c_runtime": {{"g": {{"formal_verification": {{"code": 50}}}}}},
  "emitted_ir": {{"delta (--memory=arc)": {{"formal_verification": {{"ir": {ir}, "ir_proved": {proved}}}}}}}}}}}"#
        );
        std::fs::write(dir.join("floor.json"), floor).expect("write floor");
    };
    let gate = || run(SUM, &dir, &["--ratchet", "floor.json", "r"]);
    write("40", r#"["safeAdd", "safeSub"]"#);
    let held = gate();
    assert_eq!(
        held.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&held.stdout)
    );
    let text = String::from_utf8_lossy(&held.stdout).into_owned();
    assert!(
        text.contains("example programs: 2 functions proven in 1 programs")
            && text.contains("EMITTED IR SCORE: 50.00% (1/2 "),
        "an example program raises no score:\n{text}"
    );
    // A proof lost where the percentage hides it: the floor names a third proof.
    let three = r#"["main", "safeAdd", "safeSub"]"#;
    write("40", three);
    let lost = gate();
    assert_eq!(lost.status.code(), Some(1));
    let text = String::from_utf8_lossy(&lost.stdout).into_owned();
    assert!(
        text.contains("EMITTED IR PROOF LOST: delta (--memory=arc) :: main is no longer proved"),
        "{text}"
    );
    assert!(text.contains("never drop it from ir_proved"), "{text}");
    // A new proof must be written down, like any gain.
    write("40", r#"["safeAdd"]"#);
    let gained = gate();
    assert_eq!(gained.status.code(), Some(1));
    let text = String::from_utf8_lossy(&gained.stdout).into_owned();
    assert!(text.contains("new emitted IR proof delta (--memory=arc) :: safeSub: lock it in by adding it to ir_proved in floor.json"), "{text}");
    // Losing a proof and the percentage together reports both.
    write("41", three);
    let text = String::from_utf8_lossy(&gate().stdout).into_owned();
    assert!(
        text.contains("formal_verification.ir) 40.00% is below the floor of 41.00%")
            && text.contains("PROOF LOST"),
        "{text}"
    );
}
