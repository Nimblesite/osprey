//! [PROOF-COVERAGE-SUM] `proof-coverage-sum` end to end: totals across units,
//! the floor, recomputed totals and refused input.

use super::common::{field, fixture, json, run, SUM};

/// A report claiming far more than its functions show; the sum must not trust it.
const TAMPERED: &str = r#"{"unit": "alpha", "kind": "rust", "total_lines": 999, "verified_lines": 999, "basis_points": 10000,
  "functions": [{"name": "a", "file": "a.rs", "lines": 30, "proofs": []}]}"#;
const PROVED: &str = r#"{"unit": "beta", "kind": "c", "total_lines": 20, "verified_lines": 10, "basis_points": 5000,
  "functions": [{"name": "g", "file": "g.c", "lines": 10, "proofs": ["arc-ir-lean"]}, {"name": "h", "file": "g.c", "lines": 10, "proofs": []}]}"#;
const EMPTY: &str = r#"{"unit": "gamma (--memory=arc)", "kind": "ir", "total_lines": 0, "verified_lines": 0, "basis_points": 0, "functions": []}"#;

fn reports() -> std::path::PathBuf {
    fixture(&[
        ("r/alpha.json", TAMPERED),
        ("r/beta.json", PROVED),
        ("r/gamma.json", EMPTY),
        ("r/notes.txt", "not a report"),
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
        8,
        "header, three units, three kind subtotals, total:\n{table}"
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
    assert!(
        rows.get(7).is_some_and(|r| r.starts_with("TOTAL ")
            && r.contains("10/50")
            && r.ends_with("20.00%")),
        "{table}"
    );
    let total = json(&run(SUM, &dir, &["--json", "r/beta.json", "r/alpha.json"]));
    assert_eq!(
        (
            field(&total, "verified_lines").as_u64(),
            field(&total, "total_lines").as_u64()
        ),
        (Some(10), Some(50))
    );
    assert_eq!(field(&total, "basis_points"), 2000);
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
fn the_floor_passes_at_the_total_and_fails_one_hundredth_above() {
    let dir = reports();
    for (floor, code) in [
        ("0", 0),
        ("19.99", 0),
        ("20", 0),
        ("20.0", 0),
        ("20.00", 0),
        ("20.01", 1),
        ("20.1", 1),
        ("100", 1),
    ] {
        let output = run(SUM, &dir, &["--min", floor, "r"]);
        assert_eq!(output.status.code(), Some(code), "--min {floor}");
        let failed = String::from_utf8_lossy(&output.stdout).contains("is below the floor");
        assert_eq!(failed, code == 1, "--min {floor}");
    }
    let below = run(SUM, &dir, &["r", "--min", "33"]);
    assert!(String::from_utf8_lossy(&below.stdout)
        .contains("proof coverage (all) 20.00% is below the floor of 33.00%"));
    let json_below = run(SUM, &dir, &["--json", "--min", "21", "r"]);
    assert_eq!(
        json_below.status.code(),
        Some(1),
        "--json still enforces the floor"
    );
}

#[test]
fn refuses_bad_floors_duplicates_and_missing_reports() {
    let dir = reports();
    for floor in [
        "abc", "-1", "100.01", "101", "20.123", "1.", ".5", "", "1e2",
    ] {
        let output = run(SUM, &dir, &["--min", floor, "r"]);
        assert_eq!(output.status.code(), Some(2), "--min {floor:?}");
    }
    let missing_value = run(SUM, &dir, &["r", "--min"]);
    assert_eq!(missing_value.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing_value.stderr).contains("usage: proof-coverage-sum"));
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

#[test]
fn the_ratchet_holds_each_scope_to_exactly_its_committed_floor() {
    let dir = reports();
    let write = |floor: &str| std::fs::write(dir.join("floor.json"), floor).expect("write floor");
    let gate = |args: &[&str]| run(SUM, &dir, &[&["--ratchet", "floor.json"], args].concat());
    // alpha (rust) 0/30, beta (c) 10/20, gamma (ir) 0/0: all 20.00%, rust 0.00%, c 50.00%, ir 0.00%.
    write(r#"{"all": 20}"#);
    let table = String::from_utf8_lossy(&gate(&["r"]).stdout).into_owned();
    for subtotal in ["TOTAL Rust source", "TOTAL C source", "TOTAL EMITTED IR"] {
        assert!(
            table.lines().any(|l| l.starts_with(subtotal)),
            "{subtotal} row in:\n{table}"
        );
    }
    assert!(
        table.lines().any(|l| l.starts_with("TOTAL C source")
            && l.contains("10/20")
            && l.ends_with("50.00%")),
        "{table}"
    );
    for exact in [
        r#"{"all": 20}"#,
        r#"{"all": 20.0, "c": 50}"#,
        r#"{"all": 20.00, "rust": 0, "c": 50.00, "ir": 0}"#,
    ] {
        write(exact);
        let output = gate(&["r"]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "every scope equals its floor in {exact}"
        );
        assert!(
            !String::from_utf8_lossy(&output.stdout).contains("floor"),
            "{exact}"
        );
    }
    for (below, scope, shown) in [
        (r#"{"all": 20.01}"#, "all", "20.01"),
        (r#"{"all": 20, "c": 51}"#, "c", "51.00"),
        (r#"{"ir": 0.01}"#, "ir", "0.01"),
    ] {
        write(below);
        let output = gate(&["r"]);
        assert_eq!(output.status.code(), Some(1), "{scope} fell under {below}");
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            text.contains(&format!("proof coverage ({scope})"))
                && text.contains(&format!("is below the floor of {shown}%")),
            "{text}"
        );
        assert!(text.contains("never lower the floor"), "{text}");
    }
    for (above, scope, now) in [
        (r#"{"all": 19.99}"#, "all", "20.00"),
        (r#"{"all": 20, "c": 5.5}"#, "c", "50.00"),
    ] {
        write(above);
        let output = gate(&["r"]);
        assert_eq!(
            output.status.code(),
            Some(1),
            "a gain in {scope} over {above} must be locked in"
        );
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            text.contains(&format!("proof coverage ({scope}) rose to {now}%")),
            "{text}"
        );
        assert!(
            text.contains(&format!("by setting \"{scope}\" to {now} in floor.json")),
            "{text}"
        );
    }
    write(r#"{"all": 21, "c": 49}"#);
    let both = String::from_utf8_lossy(&gate(&["r"]).stdout).into_owned();
    assert!(
        both.contains("(all) 20.00% is below") && both.contains("(c) rose to 50.00%"),
        "every failing scope is reported:\n{both}"
    );
    write(r#"{"all": 20}"#);
    let as_json = gate(&["--json", "r/beta.json"]);
    assert_eq!(
        as_json.status.code(),
        Some(1),
        "beta alone is 50.00%, above the floor"
    );
    let text = String::from_utf8_lossy(&as_json.stdout);
    assert!(
        text.contains("rose to 50.00%") && text.contains("\"kinds\""),
        "{text}"
    );
}

#[test]
fn malformed_or_unmeasurable_floor_files_are_refused() {
    let dir = reports();
    let write = |floor: &str| std::fs::write(dir.join("floor.json"), floor).expect("write floor");
    let gate = |args: &[&str]| run(SUM, &dir, &[&["--ratchet", "floor.json"], args].concat());
    for (bad, why) in [
        ("abc", "expected value"),
        ("{}", "names no floor"),
        (r#"{"rest": 2}"#, "unknown scope"),
        (r#"{"all": "20"}"#, "is not a number"),
        (r#"{"all": 20.123}"#, "two decimals"),
        (r#"{"all": -1}"#, "two decimals"),
        (r#"{"all": 101}"#, "two decimals"),
        ("[20]", "invalid type"),
    ] {
        write(bad);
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
    write(r#"{"ir": 0}"#);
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
    assert!(String::from_utf8_lossy(&no_file.stderr).contains("--ratchet FLOOR.json"));
}
