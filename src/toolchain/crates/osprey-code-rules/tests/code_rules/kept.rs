//! Tests of the base that are gone, ask less, or stand where no compiler sees them.

use crate::kit::{check, check_one, compare, BASE};

const GONE: &str = "this test is gone. Never delete a test";
const LESS: &str = "Never weaken a test";

/// Each file of the base with a test that goes with it.
const TESTS: [(&str, &str); 3] = [
    ("tests/old.rs", "sound"),
    ("test/old.test.ts", "it: takes"),
    ("tests/old.test.osp", "test: adds"),
];

#[test]
fn a_deleted_test_is_refused_by_its_name() {
    for (file, name) in TESTS {
        let (report, held) = check(&[], &[file], "");
        assert!(!held, "{file}\n{report}");
        let said = format!("FAIL {file}: {name}: {GONE}");
        assert!(report.contains(&said), "{said}\n{report}");
    }
}

const STRONG: &str = "#[test]\nfn strong() { assert_eq!(f(1), 2); assert_eq!(f(2), 3); assert!(f(9) > 9); }\n#[test]\nfn other() { assert_eq!(f(5), 6); }\n";
const MANIFEST: (&str, &str) = ("c/Cargo.toml", "[package]\nname = \"c\"\n");

/// What becomes of the two tests of [`STRONG`], and what the report says.
fn becomes(now: &[(&str, &str)], moved: &str) -> (String, bool) {
    let base = [MANIFEST, ("c/tests/kept.rs", STRONG)];
    compare(&base, now, moved)
}

const WEAKER: &[(&str, &str)] = &[
    (
        "#[test]\nfn strong() { assert!(f(9) > 9); }\n#[test]\nfn other() { assert_eq!(f(5), 6); }\n",
        "strong: this test asked 3 things and pinned 2 values down, now 1 and 0",
    ),
    (
        "#[test]\nfn strong() { assert!(f(1) > 1); assert!(f(2) > 2); assert!(f(9) > 9); }\n#[test]\nfn other() { assert_eq!(f(5), 6); }\n",
        LESS,
    ),
    (
        "#[test]\nfn strong() { assert!(f(9) > 9); assert!(f(9) > 9); assert!(f(9) > 9); }\n#[test]\nfn other() { assert_eq!(f(5), 6); }\n",
        LESS,
    ),
    (
        "#[test]\nfn strong() { assert_eq!(f(1), 2); assert_eq!(f(2), 3); assert!(f(9) > 9); }\n#[test]\nfn filler() { assert_eq!(f(7), 8); }\n",
        "other: this test is gone",
    ),
    (
        "#[test]\nfn strong() { assert_eq!(f(1), 2); assert_eq!(f(2), 3); assert!(f(9) > 9); }\n",
        "other: this test is gone",
    ),
];

#[test]
fn a_test_that_asks_less_or_was_swapped_is_refused() {
    for (source, said) in WEAKER {
        let (report, held) = becomes(&[MANIFEST, ("c/tests/kept.rs", source)], "");
        assert!(!held && report.contains(said), "{source}\n{said}\n{report}");
        assert!(report.contains("FAIL c/tests/kept.rs"), "{report}");
    }
    let weak = "it('adds', () => { expect(add(1, 1)).toBeDefined(); });\nit('takes', () => { expect(take(2, 1)).toBe(1); });\n";
    let (report, held) = check_one("test/old.test.ts", weak);
    assert!(!held && report.contains(LESS), "{report}");
}

#[test]
fn a_test_may_grow_move_split_or_get_another_name() {
    let grown = STRONG.replace("assert!(f(9)", "assert_eq!(f(3), 4); assert!(f(9)");
    let named = STRONG.replace("fn other", "fn five_gives_six");
    let split = "#[test]\nfn one() { assert_eq!(f(1), 2); assert_eq!(f(2), 3); }\n#[test]\nfn nine() { assert!(f(9) > 9); }\n#[test]\nfn other() { assert_eq!(f(5), 6); }\n";
    for source in [grown.as_str(), &named, split] {
        let (report, held) = becomes(&[MANIFEST, ("c/tests/kept.rs", source)], "");
        assert!(held, "{source}\n{report}");
    }
    let elsewhere = [MANIFEST, ("c/tests/new.rs", STRONG)];
    for moved in ["", "R100\tc/tests/kept.rs\tc/tests/new.rs\n"] {
        let (report, held) = becomes(&elsewhere, moved);
        assert!(held, "{report}");
        assert!(report.contains("Rust: 2"), "{report}");
    }
}

const LIB: (&str, &str) = ("c/src/lib.rs", "pub fn f(x: i64) -> i64 { x + 1 }\n");
const REST: (&str, &str) = ("d/src/lib.rs", "pub fn g() {}\n");

#[test]
fn a_package_goes_with_its_tests_but_does_not_lose_them_by_a_new_name() {
    let base = [MANIFEST, LIB, ("c/tests/kept.rs", STRONG), REST];
    let (report, held) = compare(&base, &[REST], "");
    assert!(held, "the package and all it had is gone:\n{report}");
    let (report, held) = compare(&base, &[MANIFEST, LIB, REST], "");
    assert!(
        !held && report.contains(GONE),
        "only the tests went:\n{report}"
    );
    let named = [("e/Cargo.toml", MANIFEST.1), ("e/src/lib.rs", LIB.1), REST];
    let (report, held) = compare(&base, &named, "R100\tc/src/lib.rs\te/src/lib.rs\n");
    assert!(
        !held && report.contains("strong: this test is gone"),
        "{report}"
    );
    assert!(report.contains("other: this test is gone"), "{report}");
}

/// A shipped function `old` with its test beside a kept one, in each language: the code, the test's file, both tests.
const ABOUT: &[(&str, &str, &str, &str)] = &[
    (
        "src/own.ts",
        "export function old(n: number) { return n + 1; }\nexport const kept = (n: number) => n;\n",
        "test/own.test.ts",
        "it('old', () => { assert.equal(old(1), 2); });\nit('kept', () => { assert.equal(kept(1), 1); });\n",
    ),
    (
        "src/own.rs",
        "pub fn old(n: i64) -> i64 { n + 1 }\npub fn kept(n: i64) -> i64 { n }\n",
        "tests/own.rs",
        "#[test] fn t() { assert_eq!(old(1), 2); }\n#[test] fn k() { assert_eq!(kept(1), 1); }\n",
    ),
    (
        "src/own.osp",
        "fn old(n) = n + 1\nfn kept(n) = n\n",
        "tests/own.test.osp",
        "test(\"old\", fn() => expect(old(1), 2))\ntest(\"kept\", fn() => expect(kept(1), 1))\n",
    ),
];

/// The text without the lines that hold `name`.
fn without(text: &str, name: &str) -> String {
    let left = text.lines().filter(|line| !line.contains(name));
    left.flat_map(|line| [line, "\n"]).collect()
}

#[test]
fn a_test_goes_only_with_the_function_it_is_about() {
    for (code, source, file, tests) in ABOUT {
        let base = [(*code, *source), (*file, *tests)];
        let holds = |now: &str, tests: &str| compare(&base, &[(code, now), (file, tests)], "").1;
        let (less, fewer) = (without(source, "old"), without(tests, "old(1)"));
        let renamed = source.replace("old", "renamed");
        assert!(
            holds(&less, &fewer),
            "{code}: the function went, and its test"
        );
        assert!(
            !holds(source, &fewer),
            "{code}: the function is still there"
        );
        assert!(!holds(&renamed, &fewer), "{code}: it has another name");
        assert!(!holds(&less, ""), "{code}: the other test was not about it");
    }
}

/// A package whose shipped `top` calls `old` and `kept`, and tests that call one of them or both.
const CALLS: &str =
    "pub fn old(n: i64) -> i64 { n + 1 }\npub fn kept(n: i64) -> i64 { n }\npub fn top(n: i64) -> i64 { old(kept(n)) }\n";
const CALLERS: &str = "#[test]\nfn one() { assert_eq!(old(1), 2); }\n#[test]\nfn both() { assert_eq!(old(1), 2); assert_eq!(kept(1), 1); }\n";

/// What the report says when the package has the code `code` and the tests `tests`.
fn after(code: &str, tests: &str) -> (String, bool) {
    let files = |code, tests| [MANIFEST, ("c/src/lib.rs", code), ("c/tests/own.rs", tests)];
    compare(&files(CALLS, CALLERS), &files(code, tests), "")
}

#[test]
fn a_function_with_a_new_name_and_a_new_body_keeps_its_tests() {
    let renamed = CALLS.replace(
        "old(n: i64) -> i64 { n",
        "fresh(n: i64) -> i64 { let n = n; n",
    );
    let renamed = renamed.replace("old(kept", "fresh(kept");
    let (report, held) = after(&renamed, "");
    assert!(
        !held && report.contains("one: this test is gone"),
        "{report}"
    );
    assert!(report.contains("both: this test is gone"), "{report}");
    assert!(after(&renamed, &CALLERS.replace("old", "fresh")).1);
}

/// The shipped functions once `old` has gone.
fn without_old() -> String {
    let less = CALLS.replace("old(kept(n))", "kept(n)");
    less.replace("pub fn old(n: i64) -> i64 { n + 1 }\n", "")
}

#[test]
fn a_test_goes_only_when_every_function_it_calls_is_gone() {
    let less = without_old();
    let (report, held) = after(&less, "");
    assert!(
        !held && report.contains("both: this test is gone"),
        "{report}"
    );
    assert!(!report.contains("one: this test is gone"), "{report}");
    let half = "#[test]\nfn both() { assert_eq!(kept(1), 1); }\n";
    for name in ["both", "the_rest"] {
        let (report, held) = after(&less, &half.replace("both", name));
        assert!(held, "{name}: what is left stays\n{report}");
    }
    let (report, held) = after(&less, "#[test]\nfn both() { panic!(); }\n");
    assert!(
        !held && report.contains("both: this test is gone"),
        "{report}"
    );
}

/// `check` asks `guard`, `lone` is called by tests alone, and `refuses` asks much about `check` and one thing about `guard`.
const GUARDED: &str = "pub fn check(x: u8) -> bool { guard(x) }\npub fn guard(x: u8) -> bool { x < 9 }\npub fn lone(x: u8) -> u8 { x * 2 }\n";
const REFUSES: &str = "#[test]\nfn refuses() { assert_eq!(check(1), Ok(2)); assert_eq!(check(10), Err(3)); assert_eq!(check(9), Ok(10)); let held = guard(3); assert!(held.is_ok()); }\n";
const DOUBLES: &str = "#[test]\nfn doubles() { assert_eq!(lone(3), 6); assert_eq!(lone(0), 0); }\n";

/// What the report says when a change of `GUARDED` leaves `code` and `tests`.
fn guarded(code: &str, tests: &[&str]) -> (String, bool) {
    let files = |code, tests| [MANIFEST, ("c/src/lib.rs", code), ("c/tests/k.rs", tests)];
    let base = [REFUSES, DOUBLES].concat();
    compare(&files(GUARDED, &base), &files(code, &tests.concat()), "")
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

/// A script test that asks about two files, itself and through a function, and one of the files.
const READS: &str = "const text = read('scripts/gone.sh');\nfunction graph(made) { assert.match(made, /bash scripts\\/gone\\.sh --all/); assert.match(made, /kept\\.sh/); }\nit('reads', () => { assert.equal(text, 'a'); assert.equal(read('scripts/kept.sh'), 'b'); graph(1); });\nit('only', () => { assert.equal(read('scripts/gone.sh'), 'c'); });\n";
const LEFT: &str = "function graph(made) { assert.match(made, /kept\\.sh/); }\nit('reads', () => { assert.equal(read('scripts/kept.sh'), 'b'); graph(1); });\n";

/// What the report says when the test file becomes `tests`, and `scripts/gone.sh` goes or doesn't.
fn reading(tests: &str, goes: bool, moved: &str) -> (String, bool) {
    let base = [
        ("scripts/gone.sh", "1"),
        ("scripts/kept.sh", "2"),
        ("test/a.test.mjs", READS),
    ];
    let now = [
        ("test/a.test.mjs", tests),
        ("scripts/kept.sh", "2"),
        ("scripts/gone.sh", "1"),
    ];
    let left = if goes { now.len() - 1 } else { now.len() };
    compare(&base, now.get(..left).expect("the files"), moved)
}

#[test]
fn the_questions_about_a_file_go_with_the_file() {
    let (report, held) = reading(LEFT, true, "");
    assert!(held, "what asks about the other file stays:\n{report}");
    assert!(!reading(LEFT, false, "").1, "the file is still there");
    let moved = "R090\tscripts/gone.sh\tscripts/new.sh\n";
    assert!(!reading(LEFT, true, moved).1, "it has another name");
    for less in [
        LEFT.replace("assert.match(made, /kept\\.sh/);", ""),
        LEFT.replace("assert.equal(read('scripts/kept.sh'), 'b');", ""),
    ] {
        assert!(!reading(&less, true, "").1, "{less}");
    }
}

#[test]
fn a_test_with_another_name_is_known_by_what_it_says() {
    let old = "#[test]\nfn a() { assert_eq!(f(1), 2); }\n#[test]\nfn b() { assert_eq!(f(2), 3); assert_eq!(f(3), 4); }\n";
    let new = old.replace("fn a()", "fn y()").replace("fn b()", "fn x()");
    assert!(holds(old, &new));
    assert!(!holds(old, &new.replace(" assert_eq!(f(3), 4);", "")));
}

/// A test that asks through functions, with what it asks and with less.
const THROUGH: &str = "#[test]\nfn t() { asks(1); }\nfn asks(x: i64) { assert_eq!(f(x), 2); assert_eq!(f(x + 1), 3); }\n";

/// The same questions, asked by the test itself.
const DIRECT: &str = "#[test]\nfn t() { assert_eq!(f(1), 2); assert_eq!(f(1 + 1), 3); }\n";

/// The same questions, the second one asked by a function that `asks` calls.
fn nested() -> String {
    let all = format!("{THROUGH}fn deep(x: i64) {{ assert_eq!(f(x + 1), 3); }}\n");
    all.replacen("assert_eq!(f(x + 1), 3);", "deep(x);", 1)
}

/// Is `new` as good a test file as `old`?
fn holds(old: &str, new: &str) -> bool {
    let files = |tests| [MANIFEST, ("c/tests/own.rs", tests)];
    compare(&files(old), &files(new), "").1
}

#[test]
fn a_question_may_move_into_a_function_and_back() {
    for new in [THROUGH, DIRECT, &nested()] {
        assert!(holds(THROUGH, new) && holds(DIRECT, new), "{new}");
    }
}

#[test]
fn a_function_that_tests_ask_through_keeps_its_questions() {
    let cut = [
        THROUGH.replace(" assert_eq!(f(x + 1), 3);", ""),
        THROUGH.replace("f(x + 1), 3", "f(x + 1) > 2, true"),
        nested().replace("assert_eq!(f(x + 1), 3)", "drop(f(x + 1))"),
    ];
    for new in &cut {
        assert!(!holds(THROUGH, new), "{new}");
    }
    assert!(!holds(
        DIRECT,
        "#[test]\nfn t() { let e = f(1); assert_eq!(e.is_empty(), false); assert_eq!(f(2), 3); }\n"
    ));
}

/// Files that Cargo never compiles, or whose tests it never runs.
const UNSEEN: &[(&str, &str, &str)] = &[
    (
        "[package]\nname = \"c\"\nautotests = false\n",
        "c/tests/kept.rs",
        "",
    ),
    (
        "[package]\nname = \"c\"\n[[test]]\nname = \"kept\"\ntest = false\n",
        "c/tests/kept.rs",
        "",
    ),
    (
        "[package]\nname = \"c\"\n[[test]]\nname = \"kept\"\nharness = false\n",
        "c/tests/kept.rs",
        "",
    ),
    (
        "[package]\nname = \"c\"\n",
        "c/tests/kept/tests.rs",
        "// mod tests;\n",
    ),
    (
        "[package]\nname = \"c\"\n",
        "c/src/kept.rs",
        "// mod kept;\n",
    ),
    (
        "[package]\nname = \"c\"\n[lib]\ntest = false\n",
        "c/src/lib.rs",
        "",
    ),
    (
        "[package]\nname = \"c\"\n",
        "c/src/kept.rs",
        "#[cfg(any())]\nmod kept;\n",
    ),
    ("[package\n", "c/src/kept.rs", ""),
];

/// The report on [`STRONG`] at `file`, beside a root that only talks about it.
fn unseen(manifest: &str, file: &str, root: &str) -> (String, bool) {
    let main = if file.contains("tests/") {
        "c/tests/kept/main.rs"
    } else {
        "c/src/lib.rs"
    };
    let now = [("c/Cargo.toml", manifest), (file, STRONG), (main, root)];
    let now = now.iter().filter(|(_, text)| !text.is_empty());
    let moved = format!("R100\tc/tests/kept.rs\t{file}\n");
    becomes(&now.copied().collect::<Vec<_>>(), &moved)
}

#[test]
fn a_test_that_no_crate_compiles_is_gone() {
    for (manifest, file, root) in UNSEEN {
        let (report, held) = unseen(manifest, file, root);
        assert!(!held, "{manifest}{file}\n{root}\n{report}");
        for name in ["strong", "other"] {
            let said = format!("FAIL {file}: {name}: {GONE}");
            assert!(report.contains(&said), "{said}\n{report}");
        }
    }
}

/// A root, what it says, and where the tests stand that it reaches.
const SEEN: &[(&str, &str, &str)] = &[
    ("c/src/lib.rs", "mod kept;", "c/src/kept.rs"),
    ("c/src/lib.rs", "mod kept;", "c/src/kept/mod.rs"),
    ("c/src/lib.rs", "mod a { mod kept; }", "c/src/a/kept.rs"),
    (
        "c/src/main.rs",
        "#[path = \"../far/kept.rs\"]\nmod kept;",
        "c/far/kept.rs",
    ),
    (
        "c/tests/all.rs",
        "#[path = \"all/kept.rs\"]\nmod kept;",
        "c/tests/all/kept.rs",
    ),
    ("c/tests/all/main.rs", "mod kept;", "c/tests/all/kept.rs"),
    (
        "c/tests/all.rs",
        "include!(\"kept.inc.rs\");",
        "c/tests/kept.inc.rs",
    ),
];

#[test]
fn a_test_that_a_root_reaches_counts() {
    for (root, says, file) in SEEN {
        let now = [MANIFEST, (*root, *says), (*file, STRONG)];
        let (report, held) = becomes(&now, "");
        assert!(held, "{root}: {says}\n{report}");
        assert!(report.contains("Rust: 2"), "{report}");
    }
    let [_, (_, tests), ..] = BASE;
    let named =
        "[package]\nname = \"c\"\nautotests = false\n[[test]]\nname = \"far\"\npath = \"far.rs\"\n";
    let (report, held) = becomes(&[("c/Cargo.toml", named), ("c/far.rs", STRONG)], "");
    assert!(held, "{tests}\n{report}");
}
