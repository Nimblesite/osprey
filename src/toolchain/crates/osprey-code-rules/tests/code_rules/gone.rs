//! [CI-CODE-RULES] A test goes only with the functions it is about, and with no more of what it asks.

use crate::kept::MANIFEST;
use crate::kit::compare;

/// `check` asks `guard`, `lone` is called by tests alone, and `refuses` asks much about `check` and one thing about `guard`.
const GUARDED: &str = "pub fn check(x: u8) -> bool { guard(x) }\npub fn guard(x: u8) -> bool { x < 9 }\npub fn lone(x: u8) -> u8 { x * 2 }\n";
const REFUSES: &str = "#[test]\nfn refuses() { assert_eq!(check(1), Ok(2)); assert_eq!(check(10), Err(3)); assert_eq!(check(9), Ok(10)); let held = guard(3); assert!(held.is_ok()); }\n";
const DOUBLES: &str = "#[test]\nfn doubles() { assert_eq!(lone(3), 6); assert_eq!(lone(0), 0); }\n";

/// The package `c` with one file of code and one of tests.
fn package<'t>(code: &'t str, tests: &'t str) -> [(&'t str, &'t str); 3] {
    [MANIFEST, ("c/src/lib.rs", code), ("c/tests/k.rs", tests)]
}

/// What the report says when a change of `GUARDED` leaves `code` and `tests`.
fn guarded(code: &str, tests: &[&str]) -> (String, bool) {
    let base = [REFUSES, DOUBLES].concat();
    compare(
        &package(GUARDED, &base),
        &package(code, &tests.concat()),
        "",
    )
}

#[test]
fn a_test_keeps_every_question_about_a_function_that_stays() {
    let gone = "pub fn check(x: u8) -> bool { x < 9 }\npub fn lone(x: u8) -> u8 { x * 2 }\n";
    let rest = REFUSES.replace(" let held = guard(3); assert!(held.is_ok());", "");
    let (report, held) = guarded(gone, &[&rest, DOUBLES]);
    assert!(held, "only the question about `guard` went:\n{report}");
    for less in [
        "#[test]\nfn refuses() { assert!(check(1).is_ok()); }\n".to_owned(),
        rest.replace(" assert_eq!(check(9), Ok(10));", ""),
        rest.replace("assert_eq!(check(9), Ok(10))", "assert!(check(9).is_ok())"),
    ] {
        let (report, held) = guarded(gone, &[&less, DOUBLES]);
        let named = report.contains("refuses: this test asked 3 things");
        assert!(!held && named, "{less}\n{report}");
    }
}

/// `GUARDED` with `twice` where `lone` was, and new tests about it: one that asks little, and one that asks as much.
const TWICE: &str = "pub fn check(x: u8) -> bool { guard(x) }\npub fn guard(x: u8) -> bool { x < 9 }\npub fn twice(x: u8) -> u8 { x + x + 1 }\n";
const WEAK: &str = "#[test]\nfn adds() { assert!(twice(3) > 6); }\n";
const ADDS: &str = "#[test]\nfn adds() { assert_eq!(twice(3), 7); assert_eq!(twice(0), 1); }\n";
const BESIDE: &str = "#[test]\nfn again() { assert_eq!(check(3), 7); assert_eq!(check(0), 1); }\n";

#[test]
fn a_function_beside_a_new_one_has_only_another_name() {
    let same = DOUBLES.replace("lone", "twice");
    let cases = [
        ("", false),
        (WEAK, false),
        (BESIDE, false),
        (ADDS, true),
        (&same, true),
    ];
    for (tests, right) in cases {
        let (report, held) = guarded(TWICE, &[REFUSES, tests]);
        let said = report.contains("doubles: this test is gone");
        assert!(held == right && said != right, "{tests}\n{report}");
    }
}

/// A function of the tests that asks two things about `check` and one about `guard`, and tests that ask through it.
const HOLDS: &str = "fn holds(x: u8, want: bool) { assert_eq!(check(x), want); assert_eq!(!check(x), !want); assert!(guard(x)); }\n#[test]\nfn refuses() { holds(1, true); holds(10, false); holds(200, false); assert_eq!(check(9), false); }\n#[test]\nfn guards() { assert!(guard(1)); holds(2, true); }\n";

/// What goes from `HOLDS`, of what it asks about `check` too, and what the report says.
const LESS: [(&str, &str); 5] = [
    ("", ""),
    (
        " holds(1, true); holds(10, false); holds(200, false);",
        "refuses: this test asked",
    ),
    (" holds(200, false);", "refuses: this test asked"),
    (" assert_eq!(!check(x), !want);", "holds: this test asked"),
    (
        "#[test]\nfn guards() { holds(2, true); }\n",
        "guards: this test is gone",
    ),
];

#[test]
fn a_function_of_the_tests_keeps_its_questions_about_what_stays() {
    let gone = GUARDED.replace("guard(x) }\npub fn guard(x: u8) -> bool { ", "");
    let rest = HOLDS
        .replace(" assert!(guard(x));", "")
        .replace("assert!(guard(1)); ", "");
    for (less, wrong) in LESS {
        let tests = rest.replace(less, "");
        assert!(
            less.is_empty() || tests != rest,
            "nothing to change: {less}"
        );
        let (report, held) = compare(&package(GUARDED, HOLDS), &package(&gone, &tests), "");
        let right = held == wrong.is_empty() && report.contains(wrong);
        assert!(right, "{tests}\n{report}");
    }
}

/// Another package, without and with a function that is `lone` with a touched body, or nothing like it.
const OTHER: &str = "pub fn other() -> u8 { 7 }\n";
const TOUCHED: &str = "pub fn other() -> u8 { 7 }\npub fn twice(n: u8) -> u8 { n + n + 1 }\n";
const UNLIKE: &str =
    "pub fn other() -> u8 { 7 }\npub fn title(of: &Song) -> String { of.name.trim().to_owned() }\n";

/// The other package and its tests once `lone` has left, and whether that is right.
const MOVES: [(&str, &str, bool); 5] = [
    (TOUCHED, "", false),
    (TOUCHED, WEAK, false),
    (TOUCHED, ADDS, true),
    (UNLIKE, "", true),
    (OTHER, "", true),
];

type Files<'f> = Vec<(&'f str, &'f str)>;

/// The package `c` with its tests, and beside it `d`.
fn two<'f>(code: &'f str, tests: &'f str, other: &'f str, others: &'f str) -> Files<'f> {
    vec![
        MANIFEST,
        ("c/src/lib.rs", code),
        ("c/tests/k.rs", tests),
        ("d/Cargo.toml", "[package]\nname = \"d\"\n"),
        ("d/src/lib.rs", other),
        ("d/tests/k.rs", others),
    ]
}

#[test]
fn a_function_that_moves_to_another_package_under_another_name_keeps_its_tests() {
    let left = GUARDED.replace("pub fn lone(x: u8) -> u8 { x * 2 }\n", "");
    let all = [REFUSES, DOUBLES].concat();
    for (other, others, right) in MOVES {
        let base = two(GUARDED, &all, OTHER, "");
        let (report, held) = compare(&base, &two(&left, REFUSES, other, others), "");
        let said = report.contains("doubles: this test is gone");
        assert!(held == right && said != right, "{other}{others}\n{report}");
    }
}
