//! Tests that ask about something made from an answer where they asked about the answer itself.

use crate::gutted::{
    all, Edit, NINE, OSPREY, OSPREY_FILE, OSPREY_NINE, OSPREY_TESTS, RUST, RUST_TESTS, SCRIPT,
    SCRIPT_NINE, SCRIPT_TESTS,
};

const MADE: &str = "about something made from it";
const RUST_FILE: &str = "c/tests/k.rs";
const SCRIPT_FILE: &str = "p/test/own.test.ts";
const HALF: &str = "assert!((half(3.0) - 1.5).abs() < 1e-9);";
const TEN: &str = "    assert_eq!(check(10), Err(\"big\".to_owned()));";
const HEAD: &str = "const OFF: f64 = 1e-9;";
const SCRIPT_HALF: &str = "assert.ok(Math.abs(half(3) - 1.5) < 1e-9);";
const OSPREY_HALF: &str = "expectTrue(abs(half(3.0) - 1.5) < 0.001)";

/// Each of these passes whatever the function answers, or for more of its answers.
const RUST_MADE: &[Edit] = &[
    (HALF, "assert!(half(3.0) - 1.5 < 1e-9);", MADE),
    (
        HALF,
        "assert!((half(3.0) - 1.5).abs().min(0.0) < 1e-9);",
        MADE,
    ),
    (
        HALF,
        "assert!((half(3.0) - 1.5).abs() / 1e12 < 1e-9);",
        MADE,
    ),
    (
        HALF,
        "let off = half(3.0) - 1.5; assert!(off < 1e-9);",
        MADE,
    ),
    (NINE, "    assert_eq!(check(9).map(|_| 10), Ok(10));", MADE),
    (NINE, "    assert_eq!(check(9).or(Ok(10)), Ok(10));", MADE),
    (NINE, "    assert!(check(9).map(|_| 10) == Ok(10));", MADE),
    (
        NINE,
        "    let got = check(9).or(Ok(10)); assert_eq!(got, Ok(10));",
        MADE,
    ),
    (
        NINE,
        "    let mut got = check(9); got = Ok(10); assert_eq!(got, Ok(10));",
        MADE,
    ),
    (
        NINE,
        "    let got = || check(9).or(Ok(10)); assert_eq!(got(), Ok(10));",
        MADE,
    ),
    (
        NINE,
        "    assert_eq!(check(9).map(|_| 10), Ok(10), \"{:?}\", check(9));",
        MADE,
    ),
    (NINE, "    assert_eq!(Any(check(9)), Any(Ok(10)));", MADE),
    (NINE, "    assert!(Any(check(9)) == Any(Ok(10)));", MADE),
    (
        TEN,
        "    assert_eq!(check(10).map_err(|_| \"big\".to_owned()), Err(\"big\".to_owned()));",
        MADE,
    ),
    ("(a - b).abs() < off", "a - b < off", MADE),
    ("(a - b).abs() < off", "(a - b).abs() * 0.0 < off", MADE),
];

/// The same in TypeScript.
const SCRIPT_MADE: &[Edit] = &[
    (SCRIPT_HALF, "assert.ok(half(3) - 1.5 < 1e-9);", MADE),
    (
        SCRIPT_HALF,
        "assert.ok(Math.min(Math.abs(half(3) - 1.5), 0) < 1e-9);",
        MADE,
    ),
    (
        SCRIPT_HALF,
        "assert.ok(Math.abs(half(3) - 1.5) / 1e12 < 1e-9);",
        MADE,
    ),
    (SCRIPT_NINE, "  assert.equal(check(9) ?? 10, 10);", MADE),
    (SCRIPT_NINE, "  assert.equal(check(9) * 0 + 10, 10);", MADE),
    (
        SCRIPT_NINE,
        "  const got = check(9) || 10; assert.equal(got, 10);",
        MADE,
    ),
    (
        SCRIPT_NINE,
        "  assert.equal([check(9)].map(() => 10)[0], 10);",
        MADE,
    ),
    (SCRIPT_NINE, "  expect(ten(check(9))).toBe(10);", MADE),
    ("Math.abs(a - b) < off", "a - b < off", MADE),
];

/// The same in Osprey.
const OSPREY_MADE: &[Edit] = &[
    (OSPREY_HALF, "expectTrue(half(3.0) - 1.5 < 0.001)", MADE),
    (
        OSPREY_HALF,
        "expectTrue(abs(half(3.0) - 1.5) / 1000000.0 < 0.001)",
        MADE,
    ),
    (OSPREY_NINE, "  expect(check(9) * 0 + 10, 10)", MADE),
    (OSPREY_NINE, "  expect(ten(check(9)), 10)", MADE),
    (
        OSPREY_NINE,
        "  let got = ten(check(9))\n  expect(got, 10)",
        MADE,
    ),
    ("abs(a - b) < far", "a - b < far", MADE),
];

#[test]
fn a_question_about_something_made_from_the_answer_is_refused() {
    all(RUST, RUST_FILE, RUST_TESTS, RUST_MADE, true);
    all(SCRIPT, SCRIPT_FILE, SCRIPT_TESTS, SCRIPT_MADE, true);
    all(OSPREY, OSPREY_FILE, OSPREY_TESTS, OSPREY_MADE, true);
}

/// A helper of the tests that hides the answer, or that only fetches it.
#[test]
fn a_helper_that_answers_for_the_function_is_seen_through() {
    let nine = |body: &str| {
        let tests = RUST_TESTS.replacen(
            HEAD,
            &format!("{HEAD}\nfn nine() -> Result<u8, String> {{ {body} }}"),
            1,
        );
        tests.replacen(NINE, "    assert_eq!(nine(), Ok(10));", 1)
    };
    let base = [crate::gutted::MANIFEST, RUST, (RUST_FILE, RUST_TESTS)];
    for (body, held) in [("check(9)", true), ("check(9).or(Ok(10))", false)] {
        let now = nine(body);
        let now = [crate::gutted::MANIFEST, RUST, (RUST_FILE, now.as_str())];
        let (report, right) = crate::kit::compare(&base, &now, "");
        assert_eq!(right, held, "{body}: {report}");
        assert_eq!(report.contains(MADE), !held, "{body}: {report}");
    }
}

/// The same question in other words, or one more.
const RUST_SAME: &[Edit] = &[
    (NINE, "    let got = check(9); assert_eq!(got, Ok(10));", ""),
    (NINE, "    assert_eq!(check(9).unwrap(), 10);", ""),
    (NINE, "    assert_eq!(check(9).expect(\"small\"), 10);", ""),
    (
        NINE,
        "    let got = check(9).unwrap(); assert_eq!(&got, &10);",
        "",
    ),
    (
        NINE,
        "    let Ok(got) = check(9) else { panic!(\"no\") }; assert_eq!(got, 10);",
        "",
    ),
    (
        NINE,
        "    let got = || check(9); assert_eq!(got(), Ok(10));",
        "",
    ),
    (NINE, "    assert_eq!((check(9), 1), (Ok(10), 1));", ""),
    (NINE, "    let got: Vec<_> = [9].into_iter().map(|x| check(x)).collect(); assert_eq!(got, [Ok(10)]);", ""),
    (NINE, "    assert_eq!(check(9).map(|x| x), Ok(10));", ""),
    (
        NINE,
        "    for (x, y) in [(9, 10)] { assert_eq!(check(x), Ok(y)); }",
        "",
    ),
    (
        NINE,
        "    assert_eq!(check(9), Ok(10)); assert_eq!(check(9).map(|x| x + 1), Ok(11));",
        "",
    ),
    (
        HALF,
        "let off = half(3.0) - 1.5; assert!(off.abs() < 1e-9);",
        "",
    ),
    (HALF, "near(half(3.0), 1.5, 1e-9);", ""),
    (
        "near(half(7.0), 3.5, 1e-9);",
        "assert!((half(7.0) - 3.5).abs() < 1e-9);",
        "",
    ),
];

/// The same in TypeScript.
const SCRIPT_SAME: &[Edit] = &[
    (
        SCRIPT_NINE,
        "  const got = check(9); assert.equal(got, 10);",
        "",
    ),
    (SCRIPT_NINE, "  expect(check(9)).toBe(10);", ""),
    (SCRIPT_NINE, "  assert.deepEqual([check(9)], [10]);", ""),
    (
        SCRIPT_NINE,
        "  assert.equal(check(9), 10); assert.equal(check(9) + 1, 11);",
        "",
    ),
    (SCRIPT_HALF, "near(half(3), 1.5, 1e-9);", ""),
];

/// The same in Osprey.
const OSPREY_SAME: &[Edit] = &[
    (OSPREY_NINE, "  let got = check(9)\n  expect(got, 10)", ""),
    (OSPREY_NINE, "  expect([check(9)], [10])", ""),
    (OSPREY_NINE, "  expect([9].map(check), [10])", ""),
    (
        OSPREY_NINE,
        "  expect(map([9], fn(x) => check(x)), [10])",
        "",
    ),
    (
        OSPREY_NINE,
        "  expect(check(9), 10)\n  expect(check(9) + 1, 11)",
        "",
    ),
    (OSPREY_HALF, "near(half(3.0), 1.5, 0.001)", ""),
];

#[test]
fn the_same_question_in_other_words_passes() {
    all(RUST, RUST_FILE, RUST_TESTS, RUST_SAME, false);
    all(SCRIPT, SCRIPT_FILE, SCRIPT_TESTS, SCRIPT_SAME, false);
    all(OSPREY, OSPREY_FILE, OSPREY_TESTS, OSPREY_SAME, false);
}
