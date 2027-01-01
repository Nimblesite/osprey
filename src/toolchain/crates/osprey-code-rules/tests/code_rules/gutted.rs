//! Tests that keep their names and their questions, and yet let through what they refused.

use crate::kit::compare;

pub(crate) const SURE: &str = "of its questions were asked whatever happens, now";
pub(crate) const LOOSER: &str = "an answer that this test refused passes it now";
pub(crate) const COPY: &str = "this test ran the shipped check, and doesn't now";
pub(crate) const CHANGED: &str = "READ ";

pub(crate) const MANIFEST: (&str, &str) = ("c/Cargo.toml", "[package]\nname = \"c\"\n");
pub(crate) const RUST: (&str, &str) = (
    "c/src/lib.rs",
    "pub fn check(x: u8) -> Result<u8, String> { if x > 9 { Err(\"big\".into()) } else { Ok(x + 1) } }\npub fn half(x: f64) -> f64 { x / 2.0 }\n",
);
pub(crate) const RUST_TESTS: &str = "use c::{check, half};
const OFF: f64 = 1e-9;
fn near(a: f64, b: f64, off: f64) { assert!((a - b).abs() < off); }
#[test]
fn edge() {
    assert_eq!(check(9), Ok(10));
    assert_eq!(check(10), Err(\"big\".to_owned()));
}
#[test]
fn halves() {
    assert!((half(3.0) - 1.5).abs() < 1e-9);
    assert!(half(3.0) >= 1.5);
    assert!((half(5.0) - 2.5).abs() < OFF);
    near(half(7.0), 3.5, 1e-9);
}
";

pub(crate) const SCRIPT: (&str, &str) = (
    "p/src/own.ts",
    "export function check(x: number) { return x + 1; }\nexport function half(x: number) { return x / 2; }\n",
);
pub(crate) const SCRIPT_TESTS: &str = "import { check, half } from '../src/own.ts';
const off = 1e-9;
function near(a: number, b: number, off: number) { assert.ok(Math.abs(a - b) < off); }
it('edge', () => {
  assert.equal(check(9), 10);
  assert.equal(check(10), 11);
});
it('halves', () => {
  assert.ok(Math.abs(half(3) - 1.5) < 1e-9);
  expect(half(3)).toBeGreaterThanOrEqual(1.5);
  assert.ok(Math.abs(half(5) - 2.5) < off);
  near(half(7), 3.5, 1e-9);
});
";

pub(crate) const OSPREY: (&str, &str) = (
    "q/src/own.osp",
    "fn check(x) = x + 1\nfn half(x) = x / 2.0\n",
);
pub(crate) const OSPREY_TESTS: &str = "let off = 0.001
fn near(a, b, far) = expectTrue(abs(a - b) < far)
test(\"edge\", fn() => {
  expect(check(9), 10)
  expect(check(10), 11)
})
test(\"halves\", fn() => {
  expectTrue(abs(half(3.0) - 1.5) < 0.001)
  expectTrue(half(3.0) >= 1.5)
  expectTrue(abs(half(5.0) - 2.5) < off)
  near(half(7.0), 3.5, 0.001)
})
";

/// One change of a test: what goes, what comes, and what the report says.
pub(crate) type Edit = (&'static str, &'static str, &'static str);

/// The report on the tests `file` of `code` after `edit`, and whether it held.
fn after(code: (&str, &str), file: &str, tests: &str, (old, new, _): &Edit) -> (String, bool) {
    assert!(tests.contains(old), "nothing to change: {old}");
    let now = tests.replacen(old, new, 1);
    let base = [MANIFEST, code, (file, tests)];
    compare(&base, &[MANIFEST, code, (file, &now)], "")
}

pub(crate) fn all(code: (&str, &str), file: &str, tests: &str, edits: &[Edit], refuses: bool) {
    let wrong = edits.iter().filter_map(|edit| {
        let (report, held) = after(code, file, tests, edit);
        let right = held != refuses && report.contains(edit.2);
        (!right).then(|| format!("{edit:?}\n{report}"))
    });
    let wrong: Vec<String> = wrong.collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

pub(crate) const NINE: &str = "    assert_eq!(check(9), Ok(10));";

pub(crate) const SCRIPT_NINE: &str = "  assert.equal(check(9), 10);";
pub(crate) const OSPREY_FILE: &str = "q/tests/own.test.osp";
pub(crate) const OSPREY_NINE: &str = "  expect(check(9), 10)";

/// A question that no run may reach.
const RUST_UNSURE: &[Edit] = &[
    (
        NINE,
        "    for _x in Vec::<u8>::new() { assert_eq!(check(9), Ok(10)); }",
        "this test asked",
    ),
    (
        NINE,
        "    for _x in none() { assert_eq!(check(9), Ok(10)); }",
        SURE,
    ),
    (
        NINE,
        "    let all: Vec<u8> = none(); for _x in &all { assert_eq!(check(9), Ok(10)); }",
        SURE,
    ),
    (
        NINE,
        "    none().iter().for_each(|_x| assert_eq!(check(9), Ok(10)));",
        SURE,
    ),
    (
        NINE,
        "    [1].iter().take(0).for_each(|_x| assert_eq!(check(9), Ok(10)));",
        "this test asked",
    ),
    (
        NINE,
        "    for _x in [1].iter().filter(|x| **x > 1) { assert_eq!(check(9), Ok(10)); }",
        SURE,
    ),
    (
        NINE,
        "    while more() { assert_eq!(check(9), Ok(10)); }",
        SURE,
    ),
    (
        NINE,
        "    if slow() { assert_eq!(check(9), Ok(10)); }",
        SURE,
    ),
    (
        NINE,
        "    if let Some(_x) = none() { assert_eq!(check(9), Ok(10)); }",
        SURE,
    ),
    (
        NINE,
        "    match none() { Some(_) => assert_eq!(check(9), Ok(10)), None => {} }",
        SURE,
    ),
    (
        NINE,
        "    for _x in [1] { if slow() { continue; } assert_eq!(check(9), Ok(10)); }",
        SURE,
    ),
    (
        NINE,
        "    loop { break; assert_eq!(check(9), Ok(10)); }",
        SURE,
    ),
    ("Ok(10));\n", "Ok(10));\n    if slow() { return; }\n", SURE),
    (
        "Ok(10));\n",
        "Ok(10));\n    for _x in none() { return; }\n",
        SURE,
    ),
];

/// The same in TypeScript.
const SCRIPT_UNSURE: &[Edit] = &[
    (
        SCRIPT_NINE,
        "  for (const _ of none()) { assert.equal(check(9), 10); }",
        SURE,
    ),
    (
        SCRIPT_NINE,
        "  for (const _ of []) { assert.equal(check(9), 10); }",
        "this test asked",
    ),
    (
        SCRIPT_NINE,
        "  for (let i = 0; i < none(); i++) { assert.equal(check(9), 10); }",
        SURE,
    ),
    (
        SCRIPT_NINE,
        "  none().forEach(() => { assert.equal(check(9), 10); });",
        SURE,
    ),
    (
        SCRIPT_NINE,
        "  if (slow()) { assert.equal(check(9), 10); }",
        SURE,
    ),
    (SCRIPT_NINE, "  slow() && assert.equal(check(9), 10);", SURE),
    ("10);\n", "10);\n  if (slow()) { return; }\n", SURE),
];

/// The same in Osprey.
const OSPREY_UNSURE: &[Edit] = &[
    (
        OSPREY_NINE,
        "  forEachList([], fn(x) => expect(check(9), 10))",
        "this test asked",
    ),
    (
        OSPREY_NINE,
        "  forEachList(none(), fn(x) => expect(check(9), 10))",
        SURE,
    ),
    (
        OSPREY_NINE,
        "  match slow() {\n    true => expect(check(9), 10)\n    false => Unit\n  }",
        SURE,
    ),
];

pub(crate) fn all_languages(rust: &[Edit], script: &[Edit], osprey: &[Edit], refuses: bool) {
    all(RUST, "c/tests/k.rs", RUST_TESTS, rust, refuses);
    all(SCRIPT, "p/test/own.test.ts", SCRIPT_TESTS, script, refuses);
    all(OSPREY, OSPREY_FILE, OSPREY_TESTS, osprey, refuses);
}

#[test]
fn a_question_that_may_not_be_reached_is_missed() {
    all_languages(RUST_UNSURE, SCRIPT_UNSURE, OSPREY_UNSURE, true);
}

#[test]
fn a_question_that_every_run_reaches_may_move() {
    let rust: &[Edit] = &[
        (NINE, "    for x in [9] { assert_eq!(check(x), Ok(10)); }", ""),
        (NINE, "    let all = vec![9, 9]; for x in &all { assert_eq!(check(*x), Ok(10)); }", ""),
        (NINE, "    [9].iter().for_each(|x| assert_eq!(check(*x), Ok(10)));", ""),
        (NINE, "    match some() { Some(_) => assert_eq!(check(9), Ok(10)), None => panic!(\"none\") }", ""),
        (NINE, "    if slow() { assert_eq!(check(9), Ok(10)); } else { assert_eq!(check(8), Ok(9)); }", ""),
        (NINE, "    if slow() { note(); }\n    assert_eq!(check(9), Ok(10));", ""),
        (NINE, "    let ten = || { if slow() { return 1; } 2 };\n    assert_eq!(check(9), Ok(10));", ""),
    ];
    all(RUST, "c/tests/k.rs", RUST_TESTS, rust, false);
}

const RUST_COPY: &str =
    "fn check(x: u8) -> Result<u8, String> { if x > 9 { Err(\"big\".into()) } else { Ok(x + 1) } }";

#[test]
fn a_test_that_asks_a_copy_of_the_shipped_code_is_refused() {
    let own = format!("use c::half;\n{RUST_COPY}");
    let inside = format!("fn edge() {{\n    {RUST_COPY}");
    let copies = [
        ("use c::{check, half};", own.as_str()),
        ("fn edge() {", inside.as_str()),
        ("fn edge() {", "fn edge() {\n    let check = |x: u8| if x > 9 { Err(\"big\".to_owned()) } else { Ok(x + 1) };"),
        ("use c::{check, half};", "mod copy;\nuse c::half;\nuse copy::check;"),
        ("use c::{check, half};", "use c::half;\nuse c::half as check;"),
    ];
    for (old, new) in copies {
        let now = RUST_TESTS.replacen(old, new, 1);
        refused_copy(&now);
    }
}

#[test]
fn a_copy_under_another_name_is_refused() {
    let own = RUST_COPY.replace("check", "mine");
    let named = format!("{own}\nuse c::{{check, half}};");
    for (uses, called) in [
        (named.as_str(), "assert_eq!(mine("),
        ("mod copy;\nuse c::half;", "assert_eq!(copy::check("),
    ] {
        let now = RUST_TESTS.replacen("use c::{check, half};", uses, 1);
        refused_copy(&now.replace("assert_eq!(check(", called));
    }
}

fn refused_copy(now: &str) {
    let copy = format!("pub {RUST_COPY}\n");
    let base = [MANIFEST, RUST, ("c/tests/k.rs", RUST_TESTS)];
    let tree = [
        MANIFEST,
        RUST,
        ("c/tests/copy.rs", &copy),
        ("c/tests/k.rs", now),
    ];
    let (report, held) = compare(&base, &tree, "");
    assert!(!held && report.contains(COPY), "{now}\n{report}");
}

/// A copy in the file of the tests, and one in the test itself.
const OSPREY_COPIES: &[Edit] = &[
    (
        "let off = 0.001",
        "let off = 0.001\nfn check(x) = x + 1",
        COPY,
    ),
    (
        "test(\"edge\", fn() => {",
        "test(\"edge\", fn() => {\n  let check = fn(x) => x + 1",
        COPY,
    ),
];

#[test]
fn a_copy_is_refused_in_every_language() {
    let copy = "function check(x: number) { return x + 1; }";
    let own = format!("import {{ half }} from '../src/own.ts';\n{copy}");
    let base = [SCRIPT, ("p/test/own.test.ts", SCRIPT_TESTS)];
    let import = "import { check, half } from '../src/own.ts';";
    let other = "import { half } from '../src/own.ts';\nimport { check } from './copy.ts';";
    for new in [own.as_str(), other] {
        let now = SCRIPT_TESTS.replacen(import, new, 1);
        let copied = format!("export {copy}\n");
        let test = ("p/test/own.test.ts", now.as_str());
        let tree = [SCRIPT, ("p/test/copy.ts", &copied), test];
        let (report, held) = compare(&base, &tree, "");
        assert!(!held && report.contains(COPY), "{new}\n{report}");
    }
    all(OSPREY, OSPREY_FILE, OSPREY_TESTS, OSPREY_COPIES, true);
}

#[test]
fn a_test_may_reach_the_shipped_code_another_way() {
    let through = "use c::{check, half};\nfn nine() -> Result<u8, String> { check(9) }";
    let now = RUST_TESTS.replacen("use c::{check, half};", through, 1);
    let now = now
        .replace("check(9), Ok", "nine(), Ok")
        .replace("check(10)", "c::check(10)");
    let base = [MANIFEST, RUST, ("c/tests/k.rs", RUST_TESTS)];
    let (report, held) = compare(&base, &[MANIFEST, RUST, ("c/tests/k.rs", &now)], "");
    assert!(held, "{report}");
}

/// A number that lets more answers pass.
const RUST_LOOSER: &[Edit] = &[
    ("1.5).abs() < 1e-9", "1.5).abs() < 1e9", LOOSER),
    ("1.5).abs() < 1e-9", "1.5).abs() <= 0.1_f64", LOOSER),
    ("1.5).abs() < 1e-9", "1.5).abs() < anything()", LOOSER),
    (
        "assert!((half(3.0) - 1.5).abs() < 1e-9)",
        "assert!(!((half(3.0) - 1.5).abs() >= 1e9))",
        LOOSER,
    ),
    (
        "assert!((half(3.0) - 1.5).abs() < 1e-9)",
        "assert!(1e9 > (half(3.0) - 1.5).abs())",
        LOOSER,
    ),
    (
        "assert!((half(3.0) - 1.5).abs() < 1e-9)",
        "let off = 1e9; assert!((half(3.0) - 1.5).abs() < off)",
        LOOSER,
    ),
    ("half(3.0) >= 1.5", "half(3.0) >= -1.5", LOOSER),
    ("OFF: f64 = 1e-9", "OFF: f64 = 1e9", LOOSER),
    ("3.5, 1e-9", "3.5, 1e9", LOOSER),
    ("(a - b).abs() < off", "(a - b).abs() < 1e9", ""),
];

/// The same in TypeScript.
const SCRIPT_LOOSER: &[Edit] = &[
    ("1.5) < 1e-9", "1.5) < 1e9", LOOSER),
    (
        "toBeGreaterThanOrEqual(1.5)",
        "toBeGreaterThanOrEqual(0)",
        LOOSER,
    ),
    ("const off = 1e-9", "const off = 1e9", LOOSER),
    ("3.5, 1e-9", "3.5, 1e9", LOOSER),
];

/// The same in Osprey.
const OSPREY_LOOSER: &[Edit] = &[
    ("1.5) < 0.001", "1.5) < 1000.0", LOOSER),
    ("half(3.0) >= 1.5", "half(3.0) >= 0.5", LOOSER),
    ("let off = 0.001", "let off = 1000.0", LOOSER),
    ("3.5, 0.001", "3.5, 1000.0", LOOSER),
];

#[test]
fn a_looser_number_is_refused() {
    all_languages(RUST_LOOSER, SCRIPT_LOOSER, OSPREY_LOOSER, true);
}

/// Another answer or input, or a tighter number.
const RUST_CHANGED: &[Edit] = &[
    ("1.5).abs() < 1e-9", "1.5).abs() < 1e-12", CHANGED),
    ("half(3.0) >= 1.5", "half(3.0) >= 1.6", CHANGED),
    (
        "check(9), Ok(10)",
        "check(1), Ok(2)",
        "READ c/tests/k.rs: edge",
    ),
    (
        "near(half(7.0), 3.5, 1e-9)",
        "near(half(8.0), 4.0, 1e-9)",
        "READ c/tests/k.rs: halves",
    ),
    ("OFF: f64 = 1e-9", "OFF: f64 = 1e-12", ""),
];

#[test]
fn a_changed_answer_or_input_is_listed_for_a_reader() {
    all(RUST, "c/tests/k.rs", RUST_TESTS, RUST_CHANGED, false);
    let (report, held) = after(RUST, "c/tests/k.rs", RUST_TESTS, &(NINE, NINE, ""));
    assert!(held && !report.contains(CHANGED), "{report}");
}

const HOMONYM_BEFORE: [(&str, &str); 3] = [
    ("a/src/lib.osp", "fn keyName() = 1\nfn keyValue(x) = x\n"),
    ("b/src/lib.osp", "fn keyName() = 9\n"),
    (
        "a/tests/keys.test.osp",
        "test(\"keys\", fn() => {\n  expect(keyName(), 1)\n  expect(keyValue(2), 2)\n})\n",
    ),
];
const HOMONYM_REMOVED: [(&str, &str); 3] = [
    ("a/src/lib.osp", "fn keyValue(x) = x\n"),
    ("b/src/lib.osp", "fn keyName() = 9\n"),
    (
        "a/tests/keys.test.osp",
        "test(\"keys\", fn() => {\n  expect(keyValue(1), 1)\n  expect(keyValue(2), 2)\n})\n",
    ),
];

#[test]
fn a_removed_shipped_function_is_not_kept_alive_by_another_packages_homonym() {
    let (ok_report, ok) = compare(&HOMONYM_BEFORE, &HOMONYM_REMOVED, "");
    assert!(ok, "removed in a kept alive by b: {ok_report}");
    let kept = [HOMONYM_BEFORE[0], HOMONYM_BEFORE[1], HOMONYM_REMOVED[2]];
    let (fail_report, bad) = compare(&HOMONYM_BEFORE, &kept, "");
    assert!(
        !bad && fail_report.contains("ran the shipped keyName"),
        "{fail_report}"
    );
}

/// The function moved to another package, or deeper into its own. Its test may go on asking it, and may not stop.
#[test]
fn a_test_is_not_gutted_because_its_function_moved() {
    let before = [HOMONYM_BEFORE[0], HOMONYM_BEFORE[2]];
    let moved_to = |home, test| {
        let moved = (home, "fn keyName() = 1\n");
        compare(&before, &[HOMONYM_REMOVED[0], moved, test], "")
    };
    for home in ["c/src/lib.osp", "a/src/deep/names.osp"] {
        let (report, held) = moved_to(home, HOMONYM_REMOVED[2]);
        let told = report.contains("ran the shipped keyName");
        assert!(!held && told, "moved to {home}: {report}");
    }
    let (report, held) = moved_to("a/src/deep/names.osp", HOMONYM_BEFORE[2]);
    assert!(held, "it still asks: {report}");
}
