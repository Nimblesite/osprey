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
        15,
        "header, three units, a blank line, three scores, what they do not cover and six lines on what is in none:\n{table}"
    );
    assert!(
        rows.get(8)
            .is_some_and(|r| r.starts_with("What `correct by construction` does not cover")),
        "{table}"
    );
    assert!(
        rows.get(14)
            .is_some_and(|r| r.trim_start().starts_with("proofs refused") && r.ends_with(": 0")),
        "{table}"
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
                "COMPILER, correct by construction: 0 of 30 lines, 0.00%",
                "C RUNTIME, correct by construction: 0 of 2 functions, 0.00%",
                "C RUNTIME, IR to Lean, for every input: 1 of 2 functions, 50.00%",
                "What `correct by construction` does not cover: the generator that writes the code from the proven \
                 definition, and whether the handwritten code that calls it passes the right values.",
                "In no score:",
                "  example programs: 0 functions proven in 0 programs",
                "  runtime functions proven only for inputs somebody picked: 0",
                "  language features proven only in some of their forms: 0",
                "  generated code that passes every check of the tool and still waits for two signatures: none",
                "  proofs refused, because this run could not show what they say about the code: 0",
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
