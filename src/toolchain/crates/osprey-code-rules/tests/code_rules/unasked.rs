//! Tests that still say what they said, where nobody hears the answer, or about something else than the shipped code.

use crate::gutted::{
    all, Edit, COPY, LOOSER, MANIFEST, NINE, OSPREY, OSPREY_NINE, OSPREY_TESTS, RUST, RUST_TESTS,
    SCRIPT, SCRIPT_NINE, SCRIPT_TESTS, SURE,
};
use crate::kit::compare;
use crate::HOLLOW;

const SHOWN: &str = "this test asked about the shipped check, and only calls it now";
const PANICS: &str = "this test passes now when it panics";
const NOTHING: &str = "this assertion holds whatever the code does";

/// A question in a function that is handed on, which nobody may call, or whose failure nobody may hear.
const RUST_HANDED: &[Edit] = &[
    (
        NINE,
        "    let _ = std::thread::spawn(|| assert_eq!(check(9), Ok(10))).join();",
        SURE,
    ),
    (
        NINE,
        "    let _ = check(0).is_err().then(|| assert_eq!(check(9), Ok(10)));",
        SURE,
    ),
    (
        NINE,
        "    let asks = || assert_eq!(check(9), Ok(10)); let _ = none().map_or_else(asks, drop);",
        SURE,
    ),
    (
        NINE,
        "    let _ = std::thread::spawn(asks).join();\n}\nfn asks() {\n    assert_eq!(check(9), Ok(10));",
        SURE,
    ),
];

const SCRIPT_HANDED: &[Edit] = &[
    (
        SCRIPT_NINE,
        "  later(() => { assert.equal(check(9), 10); });",
        SURE,
    ),
    (
        SCRIPT_NINE,
        "  run().finally(() => assert.equal(check(9), 10));",
        SURE,
    ),
];

const OSPREY_HANDED: &[Edit] = &[
    (OSPREY_NINE, "  later(fn() => expect(check(9), 10))", SURE),
    (
        OSPREY_NINE,
        "  let asks = fn() => expect(check(9), 10)",
        SURE,
    ),
];

#[test]
fn a_question_in_a_function_that_is_handed_on_is_missed() {
    all(RUST, "c/tests/k.rs", RUST_TESTS, RUST_HANDED, true);
    all(
        SCRIPT,
        "p/test/own.test.ts",
        SCRIPT_TESTS,
        SCRIPT_HANDED,
        true,
    );
    all(
        OSPREY,
        "q/tests/own.test.osp",
        OSPREY_TESTS,
        OSPREY_HANDED,
        true,
    );
}

/// A closure that is surely called is no hiding place.
const RUST_CALLED: &[Edit] = &[
    (
        NINE,
        "    let asks = |x| assert_eq!(check(x), Ok(10)); asks(9);",
        "",
    ),
    (NINE, "    (|| assert_eq!(check(9), Ok(10)))();", ""),
    (
        NINE,
        "    let nine = [9].map(|x| check(x)); assert_eq!(nine, [Ok(10)]);",
        "",
    ),
];

/// A test that has to panic, and does so for another reason than its questions.
const RUST_PANICS: &[Edit] = &[
    (
        "#[test]\nfn edge() {",
        "#[test]\n#[should_panic]\nfn edge() {\n    let _ = check(200).unwrap();",
        PANICS,
    ),
    (
        "#[test]\nfn edge() {",
        "#[test]\n#[should_panic(expected = \"big\")]\nfn edge() {\n    let _ = check(200).unwrap();",
        PANICS,
    ),
    (
        "#[test]\nfn edge() {",
        "#[test]\n#[cfg_attr(all(), should_panic)]\nfn edge() {\n    let _ = check(200).unwrap();",
        PANICS,
    ),
];

#[test]
fn a_question_whose_failure_passes_is_refused() {
    all(RUST, "c/tests/k.rs", RUST_TESTS, RUST_PANICS, true);
    all(RUST, "c/tests/k.rs", RUST_TESTS, RUST_CALLED, false);
    let panics = "use c::check;\n#[test]\n#[should_panic(expected = \"big\")]\nfn edge() { let _ = check(200).unwrap(); }\n#[test]\n#[should_panic]\nfn other() { let _ = check(201).unwrap(); }\n";
    let narrower: Edit = (
        "#[should_panic]\n",
        "#[should_panic(expected = \"big\")]\n",
        "",
    );
    all(RUST, "c/tests/k.rs", panics, &[narrower], false);
}

const FAKE: &str = "pub fn check(x: u8) -> Result<u8, String> { if x > 9 { Err(\"big\".into()) } else { Ok(x + 1) } }";

#[test]
fn a_copy_in_a_module_of_the_tests_is_refused() {
    let uses = "use c::{check, half};";
    let inline = format!("use c::half;\nmod fake {{ {FAKE} }}\nuse fake::check;");
    let deep = format!("use c::half;\nmod a {{ pub mod fake {{ {FAKE} }} }}\nuse a::fake::check;");
    for new in [
        inline.as_str(),
        deep.as_str(),
        "mod fake;\nuse c::half;\nuse fake::*;",
        "mod fake;\nuse c::half;\nuse fake::inner::check;",
        "#[path = \"fake.rs\"]\nmod real;\nuse c::half;\nuse real::check;",
    ] {
        copied(&RUST_TESTS.replacen(uses, new, 1));
    }
    let named = format!("use c::half;\nmod fake {{ {FAKE} }}\nuse fake as own;");
    let now = RUST_TESTS.replacen(uses, &named, 1);
    copied(&now.replace("assert_eq!(check(", "assert_eq!(own::check("));
}

fn copied(now: &str) {
    let fake = format!("{FAKE}\npub mod inner {{ {FAKE} }}\n");
    let base = [MANIFEST, RUST, ("c/tests/k.rs", RUST_TESTS)];
    let tree = [
        MANIFEST,
        RUST,
        ("c/tests/fake.rs", &fake),
        ("c/tests/k.rs", now),
    ];
    let (report, held) = compare(&base, &tree, "");
    assert!(!held && report.contains(COPY), "{now}\n{report}");
}

#[test]
fn a_copy_that_a_script_takes_in_whole_is_refused() {
    let copy = "export function check(x: number) { return x + 1; }\n";
    let import = "import { check, half } from '../src/own.ts';";
    let other = "import { half } from '../src/own.ts';\nimport * as own from './copy.ts';";
    let now = SCRIPT_TESTS
        .replacen(import, other, 1)
        .replace("(check(", "(own.check(");
    let base = [SCRIPT, ("p/test/own.test.ts", SCRIPT_TESTS)];
    let tree = [
        SCRIPT,
        ("p/test/copy.ts", copy),
        ("p/test/own.test.ts", &now),
    ];
    let (report, held) = compare(&base, &tree, "");
    assert!(!held && report.contains(COPY), "{report}");
}

#[test]
fn a_copy_that_an_osprey_test_imports_is_refused() {
    let now = format!("import copy\n{OSPREY_TESTS}");
    let base = [OSPREY, ("q/tests/own.test.osp", OSPREY_TESTS)];
    let copy = ("q/tests/copy.osp", "fn check(x) = x + 1\n");
    let tree = [OSPREY, copy, ("q/tests/own.test.osp", &now)];
    let (report, held) = compare(&base, &tree, "");
    assert!(!held && report.contains(COPY), "{report}");
}

/// The shipped function is called, and something else is asked about.
const RUST_SHOWN: &[Edit] = &[
    ("fn edge() {", "fn edge() {\n    let _ = c::check(0);", SHOWN),
    ("fn edge() {", "fn edge() {\n    drop(c::check(0));", SHOWN),
    (
        "fn edge() {",
        "fn edge() {\n    let nine = c::check(0); let _ = nine;",
        SHOWN,
    ),
    (
        "fn edge() {",
        "fn edge() {\n    if c::check(0).is_ok() { println!(); }",
        SHOWN,
    ),
    (
        "fn edge() {",
        "fn edge() {\n    shows();\n}\nfn shows() {\n    let _ = c::check(0);\n}\n#[test]\nfn other() {",
        "",
    ),
];

#[test]
fn a_test_that_calls_the_shipped_code_for_show_is_refused() {
    let copy = FAKE.replace("pub fn check", "fn copy");
    let shown = |tests: &str| {
        let asks = tests.replace("assert_eq!(check(", "assert_eq!(copy(");
        format!("{copy}\n{asks}")
    };
    for (old, new, says) in RUST_SHOWN {
        let now = shown(&RUST_TESTS.replacen(old, new, 1));
        let base = [MANIFEST, RUST, ("c/tests/k.rs", RUST_TESTS)];
        let (report, held) = compare(&base, &[MANIFEST, RUST, ("c/tests/k.rs", &now)], "");
        assert!(!held && report.contains(says), "{new}\n{report}");
    }
}

#[test]
fn a_script_or_osprey_test_that_calls_the_shipped_code_for_show_is_refused() {
    let script: &[Edit] = &[(
        "  assert.equal(check(9), 10);\n  assert.equal(check(10), 11);",
        "  check(0);\n  const copy = (x: number) => x + 1;\n  assert.equal(copy(9), 10);\n  assert.equal(copy(10), 11);",
        SHOWN,
    )];
    all(SCRIPT, "p/test/own.test.ts", SCRIPT_TESTS, script, true);
    let osprey: &[Edit] = &[(
        "  expect(check(9), 10)\n  expect(check(10), 11)",
        "  let shown = check(0)\n  let copy = fn(x) => x + 1\n  expect(copy(9), 10)\n  expect(copy(10), 11)",
        SHOWN,
    )];
    all(OSPREY, "q/tests/own.test.osp", OSPREY_TESTS, osprey, true);
}

/// The answer of the shipped function reaches the question on another way.
const RUST_ROUNDABOUT: &[Edit] = &[
    (NINE, "    let mut nine = Err(String::new()); nine = check(9); assert_eq!(nine, Ok(10));", ""),
    (NINE, "    let mut all = Vec::new(); all.push(check(9)); assert_eq!(all, [Ok(10)]);", ""),
    (NINE, "    let Ok(ten) = check(9) else { panic!(\"no\") }; assert_eq!(ten, 10);", ""),
    (NINE, "    match check(9) { Ok(ten) => assert_eq!(ten, 10), Err(why) => panic!(\"{why}\") }", ""),
    (NINE, "    for ten in [check(9)] { assert_eq!(ten, Ok(10)); }", ""),
    (NINE, "    let nine = || check(9); assert_eq!(nine(), Ok(10));", ""),
    (NINE, "    let mut out = String::new(); write!(out, \"{:?}\", check(9)); assert_eq!(out, \"Ok(10)\");", ""),
];

#[test]
fn an_answer_may_reach_its_question_another_way() {
    let tests = RUST_TESTS.replace("    assert_eq!(check(10), Err(\"big\".to_owned()));\n", "");
    all(RUST, "c/tests/k.rs", &tests, RUST_ROUNDABOUT, false);
    let script: &[Edit] = &[
        (
            SCRIPT_NINE,
            "  let nine = 0; nine = check(9); assert.equal(nine, 10);",
            "",
        ),
        (
            SCRIPT_NINE,
            "  const all: number[] = []; all.push(check(9)); assert.deepEqual(all, [10]);",
            "",
        ),
    ];
    all(SCRIPT, "p/test/own.test.ts", SCRIPT_TESTS, script, false);
    let osprey: &[Edit] = &[(OSPREY_NINE, "  let nine = check(9)\n  expect(nine, 10)", "")];
    all(OSPREY, "q/tests/own.test.osp", OSPREY_TESTS, osprey, false);
}

/// Sums whose answer no code can change, and a limit that something beside it lets off.
const RUST_SUMS: &[Edit] = &[
    (
        "(half(3.0) - 1.5).abs() <",
        "(half(3.0) - half(3.0)).abs() <",
        NOTHING,
    ),
    (
        "(half(3.0) - 1.5).abs() <",
        "((half(3.0) - 1.5) * 0.0).abs() <",
        NOTHING,
    ),
    (
        "(half(3.0) - 1.5).abs() < 1e-9",
        "(half(3.0) - 1.5).abs() < 1e-9 || half(3.0).is_finite()",
        LOOSER,
    ),
    (
        "(half(3.0) - 1.5).abs() < 1e-9",
        "!((half(3.0) - 1.5).abs() >= 1e-9 && half(3.0).is_nan())",
        LOOSER,
    ),
];

#[test]
fn a_sum_that_no_code_can_change_asks_nothing() {
    all(RUST, "c/tests/k.rs", RUST_TESTS, RUST_SUMS, true);
    let script: &[Edit] = &[("half(3) - 1.5)", "half(3) - half(3))", NOTHING)];
    all(SCRIPT, "p/test/own.test.ts", SCRIPT_TESTS, script, true);
    let osprey: &[Edit] = &[("half(3.0) - 1.5)", "half(3.0) - half(3.0))", NOTHING)];
    all(OSPREY, "q/tests/own.test.osp", OSPREY_TESTS, osprey, true);
    let either = RUST_TESTS.replacen("< 1e-9", "< 1e-9 || half(3.0) == 1.5", 1);
    let looser: Edit = ("< 1e-9 ||", "< 1e9 ||", LOOSER);
    all(RUST, "c/tests/k.rs", &either, &[looser], true);
    crate::kit::refused(
        "tests/new.rs",
        &[("#[test]\nfn t() { assert!(f(1) - f(1) < 1); }", HOLLOW)],
    );
}
