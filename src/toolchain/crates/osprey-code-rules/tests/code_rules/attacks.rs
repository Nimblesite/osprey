//! The breaks that got past the first version of the check, each planted by the auditor.

use crate::kit::{accepted, compare, refused};
use crate::{HOLLOW, PROBE, SKIPPED};

const HOLDS: &str = "this assertion holds whatever the code does";

const RUST: &[&str] = &[
    "for _ in 0..0 { assert_eq!(f(1), 2); }",
    "let cases: [i64; 0] = []; for c in cases { assert_eq!(f(c), 2); }",
    "for c in NOTHING { assert_eq!(f(c), 2); }",
    "while false { assert_eq!(f(1), 2); }",
    "let _check = || assert_eq!(f(1), 2);",
    "let _ = Worker.run(1);",
    "Worker::run(1);",
    "let v: Vec<u8> = g(); assert!(v.len() >= 0);",
    "let r = g(); assert!(r.is_ok() || r.is_err());",
    "let r = g(); assert!(r.is_some() || r.is_none());",
    "assert!(matches!(g(), Ok(_) | Err(_)));",
    "let r = g(); assert_eq!(r, r.clone());",
    "let _ = f(1); assert_eq!(String::new().len(), 0);",
    "f(1); assert!(!String::from(\"x\").is_empty());",
    "std::process::exit(0); assert_eq!(f(1), 2);",
    "let _ = (|| -> Result<(), String> { if f(1) != 2 { return Err(\"no\".into()); } Ok(()) })();",
    "if cfg!(target_os = \"none\") { assert_eq!(f(1), 2); }",
    "if std::env::var(\"CI\").is_err() { eprintln!(\"skip\"); } else { assert_eq!(f(1), 2); }",
];

#[test]
fn a_rust_test_that_only_looks_as_if_it_asked_is_refused() {
    let around = "const NOTHING: [i64; 0] = [];\nfn run(x: i64) { assert_eq!(f(x), 2); }\n";
    let test = |body: &&str| format!("{around}#[test]\nfn t() {{ {body} }}\n");
    let sources: Vec<String> = RUST.iter().map(test).collect();
    let sources: Vec<_> = sources.iter().map(|source| (&**source, HOLLOW)).collect();
    refused("tests/new.rs", &sources);
    let own = "#[test]\n#[should_panic]\nfn t() { f(1); panic!(); }";
    refused("tests/new.rs", &[(own, HOLLOW)]);
}

const UNRUN: &[&str] = &[
    "target_os = \"none\"",
    "not(test)",
    "any()",
    "all(unix, any())",
];

#[test]
fn a_rust_test_that_no_run_turns_on_is_refused() {
    for cfg in UNRUN {
        let source = format!("#[cfg({cfg})]\n#[test]\nfn t() {{ assert_eq!(f(1), 2); }}");
        refused("tests/new.rs", &[(&source, SKIPPED)]);
    }
    for cfg in [
        "unix",
        "windows",
        "target_os = \"macos\"",
        "test",
        "not(windows)",
    ] {
        let source = format!("#[cfg({cfg})]\n#[test]\nfn t() {{ assert_eq!(f(1), 2); }}");
        accepted("tests/new.rs", &[&source]);
    }
    let sound = "assert!(!String::from(\"x\").is_empty()); if no_tool() { return; }";
    let source = format!("#[test]\nfn t() {{ {sound} assert_eq!(f(1), 2); }}");
    refused("tests/new.rs", &[(&source, SKIPPED), (&source, HOLDS)]);
}

const STILL_ASKS: &[&str] = &[
    "for n in 0..3 { assert_eq!(f(n), n + 1); }",
    "let check = |n| assert_eq!(f(n), 2); check(1);",
    "let v = g(); assert!(v.len() >= 1);",
    "let r = g(); assert!(r.is_ok()); assert!(!h().is_err());",
    "assert!(matches!(g(), Ok(2)));",
    "assert_eq!(g(), String::new());",
    "run(1);",
    "crate::run(1);",
    "assert_eq!(format(\"a\"), \"b\");",
    "let before = count(); assert_eq!(act(), 1); assert_eq!(count(), before);",
];

#[test]
fn a_rust_test_that_asks_in_an_unusual_way_passes() {
    let around = "fn run(x: i64) { assert_eq!(f(x), 2); }\n#[test]\n";
    let test = |body: &&str| format!("{around}fn t() {{ {body} }}\n");
    let sources: Vec<String> = STILL_ASKS.iter().map(test).collect();
    accepted(
        "tests/new.rs",
        &sources.iter().map(String::as_str).collect::<Vec<_>>(),
    );
}

const OWN: &str = "[package]\nname = \"own\"\n";
const ASKS: (&str, &str) = (
    "a/tests/all.rs",
    "fn run() { assert_eq!(f(1), 2); }\n#[test]\nfn t() { run(); }\n",
);

/// The report on a package `b` whose test calls `run`, beside a package `a` that has such a function.
fn borrowing(more: &[(&str, &str)]) -> (String, bool) {
    let base = [("a/Cargo.toml", OWN), ASKS];
    let test = "#[test]\nfn t() { run(); }\n";
    let own = [("b/Cargo.toml", OWN), ("b/tests/all.rs", test)];
    let now: Vec<_> = base.iter().chain(&own).chain(more).copied().collect();
    compare(&base, &now, "")
}

#[test]
fn a_helper_of_another_package_asks_nothing_here() {
    let (report, held) = borrowing(&[]);
    assert!(!held, "{report}");
    assert!(report.contains("FAIL b/tests/all.rs: t (1)"), "{report}");
}

#[test]
fn a_helper_made_for_tests_or_taken_in_asks() {
    let run = "pub fn run() { assert_eq!(f(1), 2); }\n";
    let takes = "#[path = \"../../testkit.rs\"]\nmod testkit;\n";
    for more in [
        [("testkit/Cargo.toml", OWN), ("testkit/src/lib.rs", run)],
        [("b/tests/more.rs", takes), ("testkit.rs", run)],
    ] {
        let (report, held) = borrowing(&more);
        assert!(held, "{report}");
    }
}

const SCRIPT: &[(&str, &str)] = &[
    ("it('a', () => { expect(f(1)).resolves.toBe(2); });", HOLLOW),
    (
        "it('a', () => { expect(f(1)).rejects.toThrow('no'); });",
        HOLLOW,
    ),
    (
        "it('a', () => { for (const c of []) { expect(f(c)).toBe(2); } });",
        HOLLOW,
    ),
    (
        "it('a', () => { const all = []; for (const c of all) { expect(f(c)).toBe(2); } });",
        HOLLOW,
    ),
    (
        "it('a', () => { [].forEach((c) => expect(f(c)).toBe(2)); });",
        HOLLOW,
    ),
    (
        "it('a', () => { while (false) { expect(f(1)).toBe(2); } });",
        HOLLOW,
    ),
    (
        "it('a', () => { setTimeout(() => expect(f(1)).toBe(2), 9); });",
        HOLLOW,
    ),
    (
        "it('a', () => { queueMicrotask(() => assert.equal(f(1), 2)); });",
        HOLLOW,
    ),
    (
        "it('a', () => { f(1); expect('ab'.length).toBe(2); });",
        HOLLOW,
    ),
    (
        "it('a', () => { process.exit(0); expect(f(1)).toBe(2); });",
        HOLLOW,
    ),
    (
        "const skipIt = it.skip; skipIt('a', () => { expect(f(1)).toBe(2); });",
        SKIPPED,
    ),
    (
        "(process.env.CI ? it : it.skip)('a', () => { expect(f(1)).toBe(2); });",
        SKIPPED,
    ),
    (
        "const { skip } = it; skip('a', () => { expect(f(1)).toBe(2); });",
        SKIPPED,
    ),
];

#[test]
fn a_script_test_that_only_looks_as_if_it_asked_is_refused() {
    refused("test/new.test.ts", SCRIPT);
    accepted(
        "test/new.test.ts",
        &[
            "it('a', async () => { await expect(f(1)).resolves.toBe(2); });",
            "it('a', () => expect(f(1)).resolves.toBe(2));",
            "it('a', () => { for (const c of [1, 2]) { expect(f(c)).toBe(c + 1); } });",
            "it('a', () => { expect(f(1).length).toBe(2); });",
        ],
    );
}

const OSPREY: &[(&str, &str)] = &[
    (
        "fn f(x) = x + 1\ntest(\"a\", fn() => forEach([], fn(c) => expect(f(c), 2)))\n",
        HOLLOW,
    ),
    ("test(\"a\", fn() => expect(length(\"ab\"), 2))\n", HOLLOW),
    (
        "fn f(x) = x + 1\ntest(\"a\", fn() => expectTrue(f(1) > 0 || f(1) <= 0))\n",
        HOLLOW,
    ),
    (
        "fn f(x) = x + 1\ntest(\"a\", fn() => expectTrue(length(f(1)) >= 0))\n",
        HOLLOW,
    ),
];

#[test]
fn an_osprey_test_that_only_looks_as_if_it_asked_is_refused() {
    refused("tests/new.test.osp", OSPREY);
    let joined =
        "import path::Path\ntest(\"a\", fn() => expect(Path.join(\"a\", \"b\"), \"a/b\"))\n";
    accepted("tests/new.test.osp", &[joined]);
    let language = "test(\"a\", fn() => expect(1 + 2 * 3, 7))\n";
    accepted("src/osprey/tests/new.test.osp", &[language]);
    refused("tests/new.test.osp", &[(language, HOLLOW)]);
}

const PROBES: &[&str] = &[
    "fn judge(s: &str) -> bool { s.as_bytes().windows(5).any(|w| w == b\"call(\") }",
    "fn judge(s: &str) -> bool { s.contains(&format!(\"{}(\", \"call\")) }",
    "fn judge(s: &str, name: &str) -> bool { s.contains(&format!(\"{name}(\")) }",
    "fn judge(s: &str) -> bool { s.contains(concat!(\"ca\", \"ll(\")) }",
    "fn judge(s: &str) -> bool { match s { \"call()\" => true, _ => false } }",
    "fn judge(s: &str) -> bool { matches!(s, \"call()\") }",
];

#[test]
fn a_search_that_hides_its_text_is_refused() {
    refused(
        "src/new.rs",
        &PROBES
            .iter()
            .map(|source| (*source, PROBE))
            .collect::<Vec<_>>(),
    );
}

#[test]
fn a_search_for_a_constant_of_another_file_is_refused() {
    let name = (
        "src/names.rs",
        "pub const NAME: &str = \"call(\";\npub const PLAIN: &str = \"no such file\";\n",
    );
    for (constant, held) in [("NAME", false), ("PLAIN", true)] {
        let judge = format!("fn judge(s: &str) -> bool {{ s.contains(crate::names::{constant}) }}");
        let (report, passed) = compare(&[name], &[name, ("src/new.rs", &judge)], "");
        assert_eq!(passed, held, "{report}");
        assert_eq!(
            report.contains("FAIL src/new.rs: judge (1)"),
            !held,
            "{report}"
        );
    }
}

#[test]
fn a_long_function_does_not_hide_in_a_static_or_a_macro() {
    let calls = "f(1);\n".repeat(20);
    let value = format!("pub static LONG: fn() = || {{\n{calls}}};\n");
    let written = format!("macro_rules! big {{ () => {{ pub fn hidden() {{\n{calls}}} }} }}\n");
    refused(
        "src/new.rs",
        &[
            (
                &value,
                "FAIL src/new.rs: LONG (22): a function stays under 20",
            ),
            (
                &written,
                "FAIL src/new.rs: hidden (22): a function stays under 20",
            ),
        ],
    );
}
