//! [COVERAGE-PER-PROJECT] [PROOF-COVERAGE-RATCHET] `coverage-thresholds.json`
//! held to the measurement end to end: `--projects` prints what
//! `scripts/proof/record-proof-floors.py` writes, and `--ratchet` fails on every
//! disagreement.

use super::common::{field, fixture, json, run, SUM};
use serde_json::{json as value, Value};
use std::path::{Path, PathBuf};

fn report(unit: &str, kind: &str, functions: &Value) -> String {
    value!({"unit": unit, "kind": kind, "total_lines": 9, "verified_lines": 9, "basis_points": 9, "functions": functions}).to_string()
}

/// A crate, a C runtime, an example program and two packages.
fn repo() -> PathBuf {
    let f = |name: &str, file: &str, lines: u64, proofs: &[&str]| value!({"name": name, "file": file, "lines": lines, "proofs": proofs});
    let gate = ["x-ir-lean"];
    let package = |name: &str| {
        report(
            &format!("src/osprey/packages/{name}"),
            "osprey",
            &value!([f("a", "a", 9, &[])]),
        )
    };
    fixture(&[
        (
            "r/alpha.json",
            &report(
                "alpha",
                "rust",
                &value!([
                    f("a", "a.rs", 30, &[]),
                    f("b", "a.rs", 10, &["generated from a.lean"])
                ]),
            ),
        ),
        (
            "r/rt.json",
            &report(
                "rt",
                "c",
                &value!([
                    f("f", "rt/lib.c", 9, &gate),
                    f("g", "rt/lib.c", 9, &[]),
                    f("h", "rt/lib.c", 9, &[]),
                    f("i", "rt/lib.c", 9, &[]),
                    f("j", "rt/new.c", 9, &[])
                ]),
            ),
        ),
        (
            "r/delta.json",
            &report(
                "delta",
                "ir",
                &value!([
                    f("safeAdd", "d", 30, &gate),
                    f("safeSub", "d", 20, &gate),
                    f("main", "d", 50, &[])
                ]),
            ),
        ),
        ("r/json.json", &package("json")),
        ("r/fresh.json", &package("fresh")),
        ("rt/lib.c", ""),
        ("rt/new.c", ""),
    ])
}

/// Puts `value` at `path`, and an object at each missing step on the way.
fn set(node: &mut Value, path: &[&str], value: Value) {
    let Some((key, rest)) = path.split_first() else {
        *node = value;
        return;
    };
    if !node.is_object() {
        *node = value!({});
    }
    if let Some(held) = node.as_object_mut() {
        set(held.entry(*key).or_insert(Value::Null), rest, value);
    }
}

/// Writes the file that `--projects` measures, starting from two gated nodes.
fn recorded(dir: &Path) -> Value {
    let mut file = value!({"projects": {"c_runtime": {"lib": {"threshold": 90}}, "packages": {"json": {"threshold": 100}}}});
    write(dir, &file);
    let rows = json(&run(SUM, dir, &["--projects", "t.json", "r"]));
    for row in rows.as_array().into_iter().flatten() {
        let points = field(row, "basis_points").as_f64().unwrap_or_default();
        let mut figure = value!({"proven": field(row, "proven"), "total": field(row, "total"), "percent": points / 100.0, "of": field(row, "of")});
        if field(row, "names")
            .as_array()
            .is_some_and(|names| !names.is_empty())
        {
            set(&mut figure, &["names"], field(row, "names").clone());
        }
        let text = |key: &str| field(row, key).as_str().unwrap_or_default().to_owned();
        let (kind, name, score) = (text("kind"), text("name"), text("score"));
        let at = ["projects", &kind, &name, "formal_verification", &score];
        set(&mut file, &at, figure);
    }
    file
}

fn write(dir: &Path, file: &Value) {
    let written = std::fs::write(dir.join("t.json"), file.to_string());
    assert!(written.is_ok(), "{written:?}");
}

/// `(exit code, everything printed)` of the ratchet on `file`.
fn ratchet(dir: &Path, file: &Value) -> (Option<i32>, String) {
    write(dir, file);
    let out = run(SUM, dir, &["--ratchet", "t.json", "r"]);
    let text = [out.stdout, out.stderr]
        .map(|s| String::from_utf8_lossy(&s).into_owned())
        .concat();
    (out.status.code(), text)
}

#[test]
fn a_recorded_measurement_passes_and_leaves_no_project_out() {
    let dir = repo();
    let file = recorded(&dir);
    let (code, text) = ratchet(&dir, &file);
    assert_eq!(code, Some(0), "{text}");
    let figure = |kind: &str, name: &str, score: &str| {
        let at = format!("/projects/{kind}/{name}/formal_verification/{score}");
        file.pointer(&at).cloned().unwrap_or_default()
    };
    let built = "correct_by_construction";
    for (kind, name, score, expected) in [
        (
            "scores",
            "compiler",
            built,
            value!({"proven": 10, "total": 40, "percent": 25.0, "of": "lines"}),
        ),
        (
            "scores",
            "c_runtime",
            built,
            value!({"proven": 0, "total": 5, "percent": 0.0, "of": "functions"}),
        ),
        (
            "scores",
            "c_runtime",
            "ir_to_lean",
            value!({"proven": 1, "total": 5, "percent": 20.0, "of": "functions"}),
        ),
        (
            "rust",
            "alpha",
            built,
            value!({"proven": 10, "total": 40, "percent": 25.0, "of": "lines"}),
        ),
        (
            "c_runtime",
            "lib",
            "ir_to_lean",
            value!({"proven": 1, "total": 4, "percent": 25.0, "of": "functions", "names": ["f"]}),
        ),
        (
            "c_runtime_ungated",
            "new",
            "ir_to_lean",
            value!({"proven": 0, "total": 1, "percent": 0.0, "of": "functions"}),
        ),
        (
            "packages",
            "json",
            built,
            value!({"proven": 0, "total": 9, "percent": 0.0, "of": "lines"}),
        ),
        (
            "packages_ungated",
            "fresh",
            built,
            value!({"proven": 0, "total": 9, "percent": 0.0, "of": "lines"}),
        ),
        (
            "example_programs",
            "delta",
            "ir_to_lean",
            value!({"proven": 50, "total": 100, "percent": 50.0, "of": "instructions", "names": ["safeAdd", "safeSub"]}),
        ),
    ] {
        assert_eq!(figure(kind, name, score), expected, "{kind}.{name}.{score}");
    }
    assert_eq!(
        field(field(&file, "projects"), "scores")
            .as_object()
            .map(serde_json::Map::len),
        Some(3),
        "{file}"
    );
}

const ALPHA: &str = "/projects/rust/alpha/formal_verification/correct_by_construction";
const LIB: &str = "/projects/c_runtime/lib/formal_verification/ir_to_lean";
const DELTA: &str = "/projects/example_programs/delta/formal_verification/ir_to_lean";
const COMPILER: &str = "/projects/scores/compiler/formal_verification/correct_by_construction";

#[test]
fn every_disagreement_with_the_measurement_fails_and_says_why() {
    let dir = repo();
    let whole = recorded(&dir);
    let counts = |proven: u64, total: u64, percent: f64| value!({"proven": proven, "total": total, "percent": percent, "of": "lines"});
    let named = |names: &[&str]| value!({"proven": 1, "total": 4, "percent": 25.0, "of": "functions", "names": names});
    for (at, figure, says) in [
        (ALPHA, counts(11, 44, 25.0), "alpha.formal_verification.correct_by_construction LOST PROOFS, now 10 of 40 lines, 25.00% (recorded 11 of 44, 25.00%)"),
        (ALPHA, counts(9, 40, 22.5), "is now 10 of 40 lines, 25.00% (recorded 9 of 40, 22.50%): record it"),
        (ALPHA, counts(10, 39, 25.64), "is now 10 of 40 lines"),
        (COMPILER, counts(10, 39, 25.64), "projects.scores.compiler.formal_verification.correct_by_construction fell to 10 of 40 lines, 25.00%"),
        (DELTA, value!({"proven": 50, "total": 99, "percent": 50.5, "of": "instructions", "names": ["safeAdd", "safeSub"]}), "fell to 50 of 100 instructions"),
        (LIB, named(&["f", "gone"]), "PROOF LOST: gone is no longer proven"),
        (LIB, named(&[]), "has a new proof, f: record it"),
    ] {
        let mut file = whole.clone();
        *file.pointer_mut(at).expect("the figure") = figure;
        let (code, text) = ratchet(&dir, &file);
        assert_eq!(code, Some(1), "{says}:\n{text}");
        assert!(text.contains(says), "{says} in:\n{text}");
    }
    let mut same = whole.clone();
    *same.pointer_mut(ALPHA).expect("alpha") = counts(10, 40, 25.0);
    assert_eq!(
        ratchet(&dir, &same).0,
        Some(0),
        "a percentage has one value however it is written"
    );
    let mut hidden = whole.clone();
    let alpha = ["projects", "rust", "alpha"];
    set(&mut hidden, &alpha, value!({"threshold": 95}));
    let (code, text) = ratchet(&dir, &hidden);
    assert_eq!(code, Some(1));
    assert!(text.contains("projects.rust.alpha.formal_verification.correct_by_construction is missing from t.json: it is 10 of 40 lines, 25.00%; record it"), "{text}");
    let mut invented = whole;
    let ghost = [
        "projects",
        "rust",
        "ghost",
        "formal_verification",
        "ir_to_lean",
    ];
    set(&mut invented, &ghost, counts(1, 1, 100.0));
    let (code, text) = ratchet(&dir, &invented);
    assert_eq!(code, Some(1));
    assert!(text.contains("projects.rust.ghost.formal_verification.ir_to_lean is recorded, but no report measures it"), "{text}");
}

#[test]
fn a_file_that_contradicts_itself_is_refused() {
    let dir = repo();
    let node = |figure: Value| value!({"projects": {"rust": {"alpha": {"formal_verification": {"ir_to_lean": figure}}}}});
    let figure = |proven: u64, total: u64, percent: f64| value!({"proven": proven, "total": total, "percent": percent, "of": "lines"});
    let names = |names: Value| {
        let mut one = figure(1, 2, 50.0);
        set(&mut one, &["names"], names);
        node(one)
    };
    for (file, why) in [
        (node(figure(1, 40, 25.0)), "1 of 40 is not 25%"),
        (node(figure(3, 2, 100.0)), "3 of 2 is not 100%"),
        (node(figure(1, 3, 33.333)), "two decimals"),
        (
            node(value!({"proven": 1, "total": 2, "of": "lines"})),
            "missing field `percent`",
        ),
        (node(value!(25)), "expected struct Proven"),
        (names(value!(["f", "a"])), "names is not a sorted list"),
        (names(value!(["f", "f"])), "names is not a sorted list"),
        (names(value!([3])), "expected a string"),
        (
            value!({"projects": {"rust": {"alpha": {"formal_verification": {"code": 1}}}}}),
            "unknown field `code`",
        ),
        (
            value!({"projects": {"rust": {"alpha": {"formal_verification_exempt": "I/O"}}}}),
            "unknown field `formal_verification_exempt`",
        ),
        (value!({"projects": {"rust": 3}}), "expected a map"),
        (
            value!({"projects": {}, "unsigned_example_proofs": {"programs": {}}}),
            "missing field `_doc`",
        ),
        (
            value!({"projects": {}, "unsigned_example_proofs": {"_doc": "old", "programs": {"p": {"proven": 1}}}}),
            "unknown field `proven`",
        ),
        (value!({}), "missing field `projects`"),
    ] {
        let (code, text) = ratchet(&dir, &file);
        assert_eq!(code, Some(2), "{file} is refused: {text}");
        assert!(
            text.contains("t.json") && text.contains(why),
            "{why} in: {text}"
        );
    }
    for flag in ["--ratchet", "--projects"] {
        let bare = run(SUM, &dir, &["r", flag]);
        assert_eq!(bare.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&bare.stderr)
            .contains("--ratchet THRESHOLDS.json | --projects THRESHOLDS.json"));
        let absent = run(SUM, &dir, &[flag, "absent.json", "r"]);
        assert!(String::from_utf8_lossy(&absent.stderr).contains("absent.json"));
    }
}
