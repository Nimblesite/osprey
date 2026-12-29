//! Tests whose questions stand where nothing makes sure that they are asked.

use crate::gutted::{
    all, Edit, MANIFEST, NINE, RUST, RUST_TESTS, SCRIPT, SCRIPT_NINE, SCRIPT_TESTS, SURE,
};
use crate::kit::compare;

const RUST_FILE: &str = "c/tests/k.rs";
const SCRIPT_FILE: &str = "p/test/own.test.ts";
const FEWER: &str = "this test asked";
const HEAD: &str = "const OFF: f64 = 1e-9;";
const ITSELF: &str = "which may be right where the answer is wrong";

/// Somebody else has to await, drive or call what asks, or the build leaves it out.
const RUST_UNRUN: &[Edit] = &[
    (NINE, "    let _ = async { assert_eq!(check(9), Ok(10)); };", SURE),
    (NINE, "    drop(async { assert_eq!(check(9), Ok(10)); });", SURE),
    (NINE, "    let _ = async || { assert_eq!(check(9), Ok(10)); };", SURE),
    (NINE, "    let _ = [1].iter().map(|_| { assert_eq!(check(9), Ok(10)); });", SURE),
    (NINE, "    let _ = (0..1).map(|_| { assert_eq!(check(9), Ok(10)); });", SURE),
    (NINE, "    let _ = [1].iter().inspect(|_| { assert_eq!(check(9), Ok(10)); });", SURE),
    (NINE, "    let _: Option<()> = (|| { check(9).ok()?; assert_eq!(check(9), Ok(10)); Some(()) })();", SURE),
    (NINE, "    #[cfg(not(test))]\n    assert_eq!(check(9), Ok(10));", FEWER),
    (NINE, "    #[cfg(feature = \"full\")]\n    { assert_eq!(check(9), Ok(10)); }", FEWER),
    (NINE, "    #[cfg(target_os = \"windows\")]\n    assert_eq!(check(9), Ok(10));", SURE),
    (NINE, "    debug_assert_eq!(check(9), Ok(10));", SURE),
    (NINE, "    #[cfg(any())]\n    let _ = assert_eq!(check(9), Ok(10));", FEWER),
];

const SCRIPT_UNRUN: &[Edit] = &[
    (
        SCRIPT_NINE,
        "  (function* () { assert.equal(check(9), 10); })();",
        SURE,
    ),
    (
        SCRIPT_NINE,
        "  void Promise.reject(1).then(() => { assert.equal(check(9), 10); }, () => undefined);",
        SURE,
    ),
    (
        SCRIPT_NINE,
        "  void new Promise(() => undefined).then(() => { assert.equal(check(9), 10); });",
        SURE,
    ),
    (
        SCRIPT_NINE,
        "  function* later() { assert.equal(check(9), 10); }\n  later();",
        "",
    ),
];

#[test]
fn a_question_that_nobody_runs_is_refused() {
    all(RUST, RUST_FILE, RUST_TESTS, RUST_UNRUN, true);
    all(SCRIPT, SCRIPT_FILE, SCRIPT_TESTS, SCRIPT_UNRUN, true);
}

/// The same question where the test does run it.
const RUST_RUN: &[Edit] = &[
    (NINE, "    let _: Vec<()> = [1].iter().map(|_| { assert_eq!(check(9), Ok(10)); }).collect();", ""),
    (NINE, "    let n = [1].iter().map(|_| { assert_eq!(check(9), Ok(10)); }).enumerate().count(); assert_eq!(n, 1);", ""),
    (NINE, "    for _x in [1].iter().inspect(|_| { assert_eq!(check(9), Ok(10)); }) {}", ""),
    (NINE, "    let _ = [1].map(|_| { assert_eq!(check(9), Ok(10)); });", ""),
    (NINE, "    block_on(async { assert_eq!(check(9), Ok(10)); });", ""),
    (NINE, "    #[cfg(test)]\n    assert_eq!(check(9), Ok(10));", ""),
];

const SCRIPT_RUN: &[Edit] = &[(
    SCRIPT_NINE,
    "  return ready().then(() => { assert.equal(check(9), 10); });",
    "",
)];

#[test]
fn a_question_that_the_test_runs_itself_passes() {
    all(RUST, RUST_FILE, RUST_TESTS, RUST_RUN, false);
    let tests = SCRIPT_TESTS.replacen("  assert.equal(check(10), 11);\n", "", 1);
    all(SCRIPT, SCRIPT_FILE, &tests, SCRIPT_RUN, false);
    let waits: Edit = (
        SCRIPT_NINE,
        "  await ready().then(() => { assert.equal(check(9), 10); });",
        "",
    );
    let tests = SCRIPT_TESTS.replacen("'edge', () =>", "'edge', async () =>", 1);
    all(SCRIPT, SCRIPT_FILE, &tests, &[waits], false);
}

/// `later` asks once somebody awaits it, and only then.
#[test]
fn a_helper_that_is_not_awaited_asks_nothing() {
    let later = "async fn later() { assert_eq!(check(9), Ok(10)); }";
    let base = RUST_TESTS.replacen(HEAD, &format!("{HEAD}\n{later}"), 1);
    let base = base.replacen("#[test]\nfn edge", "#[tokio::test]\nasync fn edge", 1);
    let base = base.replacen(NINE, "    later().await;", 1);
    for (call, held) in [
        ("later().await;", true),
        ("let _ = later();", false),
        ("drop(later());", false),
    ] {
        let now = base.replacen("later().await;", call, 1);
        let files = |tests| [MANIFEST, RUST, (RUST_FILE, tests)];
        let (report, right) = compare(&files(&base), &files(&now), "");
        assert_eq!(right, held, "{call}: {report}");
        assert_eq!(report.contains(SURE), !held, "{call}: {report}");
    }
}

/// The answer is compared with one that the same function gives.
const RUST_ITSELF: &[Edit] = &[
    (
        NINE,
        "    let want = check(8 + 1); assert_eq!(check(9), want);",
        ITSELF,
    ),
    (
        NINE,
        "    assert_eq!(check(9), check(8).map(|x| x + 1));",
        ITSELF,
    ),
    (NINE, "    assert!(check(9) == nine());", ITSELF),
    (NINE, "    assert_eq!(check(9), nine());", ITSELF),
    (
        "near(half(7.0), 3.5, 1e-9);",
        "near(half(7.0), half(7.0) + 0.0, 1e-9);",
        ITSELF,
    ),
    (
        "(half(3.0) - 1.5).abs() < 1e-9",
        "(half(3.0) - 1.5 * half(2.0)).abs() < 1e-9",
        ITSELF,
    ),
];

const SCRIPT_ITSELF: &[Edit] = &[
    (SCRIPT_NINE, "  assert.equal(check(9), nine());", ITSELF),
    (SCRIPT_NINE, "  expect(check(9)).toBe(nine());", ITSELF),
];

#[test]
fn an_answer_compared_with_itself_is_refused() {
    let nine = "fn nine() -> Result<u8, String> { check(9) }";
    let tests = RUST_TESTS.replacen(HEAD, &format!("{HEAD}\n{nine}"), 1);
    all(RUST, RUST_FILE, &tests, RUST_ITSELF, true);
    let nine = "const nine = () => check(9);\nit('edge'";
    let tests = SCRIPT_TESTS.replacen("it('edge'", nine, 1);
    all(SCRIPT, SCRIPT_FILE, &tests, SCRIPT_ITSELF, true);
}

/// A property that the base asked about already stays one.
#[test]
fn a_test_that_always_compared_two_answers_passes() {
    let tests = RUST_TESTS.replacen(
        NINE,
        "    assert_eq!(check(9), check(8).map(|x| x + 1));",
        1,
    );
    let more: Edit = (
        "    assert_eq!(check(10),",
        "    assert_eq!(check(7), Ok(8));\n    assert_eq!(check(10),",
        "",
    );
    all(RUST, RUST_FILE, &tests, &[more], false);
}
