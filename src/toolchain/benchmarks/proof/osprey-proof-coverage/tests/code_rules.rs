//! [CI-CODE-RULES] Plants a break of each rule in a small repository and runs the built `code-rules` on it: a planted
//! one is refused by name, and what looks like one but isn't passes. The base tree owes one of each already.
#![expect(
    clippy::expect_used,
    reason = "a fixture that can't be written must fail the test at once"
)]

use std::path::Path;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// What the base owes: a long function, a skipped test and a hollow one, which may stay but not spread.
const BASE: [(&str, &str); 4] = [
    ("src/old.rs", "fn long() {\n1;\n2;\n3;\n4;\n5;\n6;\n7;\n8;\n9;\n10;\n11;\n12;\n13;\n14;\n15;\n16;\n17;\n18;\n19;\n}\n"),
    ("tests/old.rs", "#[test]\n#[ignore = \"slow\"]\nfn skipped() { assert_eq!(f(1), 2); }\n#[test]\nfn hollow() { f(1); }\n#[test]\nfn sound() { assert_eq!(f(1), 2); }\n"),
    ("test/old.test.ts", "it('adds', () => { assert.equal(add(1, 1), 2); });\nit('takes', () => { expect(take(2, 1)).toBe(1); });\n"),
    ("tests/old.test.osp", "test(\"adds\", fn() => expect(1 + 1, 2))\n"),
];

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("make the folder");
        std::fs::write(file, text).expect("write the file");
    }
}

fn listed(files: &[(&str, &str)]) -> String {
    let paths: Vec<&str> = files.iter().map(|(path, _)| *path).collect();
    paths.join("\n")
}

/// The report on `changed`, laid over the base, and whether it held. `moved` is what git says about moved files.
fn check(changed: &[(&str, &str)], gone: &[&str], moved: &str) -> (String, bool) {
    let kept = BASE
        .iter()
        .filter(|(path, _)| !gone.contains(path) && changed.iter().all(|(new, _)| new != path));
    let now: Vec<(&str, &str)> = kept.chain(changed).copied().collect();
    let at = NEXT.fetch_add(1, Ordering::SeqCst);
    let name = format!("code-rules-{}-{at}", std::process::id());
    let root = std::env::temp_dir().join(name);
    write(&root.join("base"), &BASE);
    write(&root.join("now"), &now);
    write(&root, &[("base.files", &listed(&BASE)), ("moved", moved)]);
    write(&root, &[("now.files", &listed(&now))]);
    let output = code_rules(&root, &["base", "base.files", "now", "now.files", "moved"]);
    std::fs::remove_dir_all(&root).expect("take the fixture away");
    let report = String::from_utf8_lossy(&output.stdout).into_owned();
    (report, output.status.success())
}

fn code_rules(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_code-rules"));
    command
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run code-rules")
}

/// Each source is refused, and the report has every one of its texts.
fn refused(file: &str, sources: &[(&str, &str)]) {
    for (source, wanted) in sources {
        let (report, held) = check(&[(file, source)], &[], "");
        assert!(!held, "{source}\npassed:\n{report}");
        assert!(
            report.contains(wanted),
            "{source}\nshould say `{wanted}`:\n{report}"
        );
        assert!(!report.contains(", 0 failed"), "{source}\n{report}");
    }
}

fn accepted(file: &str, sources: &[&str]) {
    for source in sources {
        let (report, held) = check(&[(file, source)], &[], "");
        assert!(held, "{source}\nwas refused:\n{report}");
        assert!(
            report.ends_with("code rules: 0 broken, 0 failed\n"),
            "{report}"
        );
    }
}

const PROBE: &str = "ask the syntax tree, never the text of the source";
const HOLLOW: &str = "nothing in this test can fail";
const SKIPPED: &str = "a test always runs";

const HOLLOW_RUST: &[(&str, &str)] = &[
    (
        "#[test]\nfn t() { f(1); }",
        "FAIL tests/new.rs: t (1): nothing in this test can fail",
    ),
    ("#[test]\nfn t() { assert_eq!(f(1), f(1)); }", HOLLOW),
    (
        "#[test]\nfn t() { let a = f(1); let b = f(1); assert_eq!(a, b); }",
        HOLLOW,
    ),
    (
        "#[test]\nfn t() { let r = f(1); assert!(r == r || g()); }",
        HOLLOW,
    ),
    ("#[test]\nfn t() { assert!(true); }", HOLLOW),
    ("#[test]\nfn t() { let ok = true; assert!(ok); }", HOLLOW),
    ("#[test]\nfn t() { assert_eq!(1, 1); }", HOLLOW),
    (
        "#[test]\nfn t() { assert!(f(1).is_ok() || !f(1).is_ok()); }",
        HOLLOW,
    ),
    (
        "#[test]\nfn t() { if let Ok(v) = f(1) { assert_eq!(v, 2); } }",
        HOLLOW,
    ),
    (
        "#[test]\nfn t() { match f(1) { Ok(v) => assert_eq!(v, 2), Err(_) => {} } }",
        HOLLOW,
    ),
    (
        "#[test]\nfn t() { let _ = std::panic::catch_unwind(|| assert_eq!(f(1), 2)); }",
        HOLLOW,
    ),
    ("#[test]\nfn t() { return; assert_eq!(f(1), 2); }", HOLLOW),
    ("#[test]\nfn t() { if false { panic!() } }", HOLLOW),
    (
        "#[test]\nfn t() { helper(); }\nfn helper() { f(1); }",
        HOLLOW,
    ),
    ("#[tokio::test]\nasync fn t() { f(1).await; }", HOLLOW),
    (
        "#[test]\nfn t() { assert!(true); assert_eq!(f(1), 2); }",
        "t (1): this assertion holds whatever the code does",
    ),
];

#[test]
fn a_rust_test_that_cannot_fail_is_refused() {
    refused("tests/new.rs", HOLLOW_RUST);
}

const ASKING_RUST: &[&str] = &[
            "#[test]\nfn t() { assert_eq!(f(1), 2); }",
            "#[test]\nfn t() { let before = read(); act(); assert_eq!(before, read()); }",
            "#[test]\nfn t() { let before = read(); let done = act(); assert_ne!(before, read()); }",
            "#[test]\nfn t() { let Ok(v) = f(1) else { panic!(\"no value\") }; assert_eq!(v, 2); }",
            "#[test]\nfn t() { if f(1).is_err() { panic!(\"refused\"); } }",
            "#[test]\nfn t() { match f(1) { Ok(v) => assert_eq!(v, 2), Err(e) => panic!(\"{e}\") } }",
            "#[test]\nfn t() { for case in CASES { asks(case); } }\nfn asks(case: u8) { assert!(f(case)); }",
            "#[test]\nfn t() { holds!(f(1)); }\nmacro_rules! holds { ($e:expr) => { assert!($e) } }",
            "#[test]\n#[should_panic(expected = \"no\")]\nfn t() { f(1); }",
];

#[test]
fn a_rust_test_that_asks_something_passes() {
    accepted("tests/new.rs", ASKING_RUST);
}

const SKIPPED_RUST: &[(&str, &str)] = &[
    (
        "#[test]\n#[ignore]\nfn t() { assert_eq!(f(1), 2); }",
        SKIPPED,
    ),
    (
        "#[test]\n#[ignore = \"slow\"]\nfn t() { assert_eq!(f(1), 2); }",
        SKIPPED,
    ),
    (
        "#[test]\n#[cfg_attr(unix, ignore)]\nfn t() { assert_eq!(f(1), 2); }",
        SKIPPED,
    ),
    (
        "#[cfg(any())]\nmod m { #[test]\nfn t() { assert_eq!(f(1), 2); } }",
        "m::t (1): a test always runs",
    ),
    (
        "#[cfg(feature = \"slow\")]\n#[test]\nfn t() { assert_eq!(f(1), 2); }",
        SKIPPED,
    ),
    (
        "#[test]\nfn t() { if !tool() { return; } assert_eq!(f(1), 2); }",
        SKIPPED,
    ),
    (
        "#[test]\nfn t() { let Some(x) = tool() else { return }; assert_eq!(f(x), 2); }",
        SKIPPED,
    ),
];

#[test]
fn a_rust_test_that_does_not_run_is_refused() {
    refused("tests/new.rs", SKIPPED_RUST);
}

const HOLLOW_SCRIPT: &[(&str, &str)] = &[
    (
        "it('a', () => { run(); });",
        "FAIL test/new.test.ts: it: a (1): nothing in this test can fail",
    ),
    ("it('a', () => { assert.ok(true); });", HOLLOW),
    ("it('a', () => { assert.ok('yes'); });", HOLLOW),
    ("it('a', () => { expect(true).toBe(true); });", HOLLOW),
    (
        "it('a', () => { assert.strictEqual(f(1), f(1)); });",
        HOLLOW,
    ),
    (
        "it('a', () => { const a = f(1); const b = f(1); expect(a).toEqual(b); });",
        HOLLOW,
    ),
    ("it('a', () => { expect(f(1)); });", HOLLOW),
    (
        "it('a', () => { try { assert.equal(f(1), 2); } catch (e) { console.log(e); } });",
        HOLLOW,
    ),
    (
        "it('a', async () => { await run().then((v) => assert.equal(v, 2)).catch(() => {}); });",
        HOLLOW,
    ),
    (
        "it('a', () => { if (f(1)) { assert.equal(f(1), 2); } });",
        HOLLOW,
    ),
    ("it('a', () => { return; assert.equal(f(1), 2); });", HOLLOW),
    (
        "it('a', () => { const never = () => { assert.equal(f(1), 2); }; });",
        HOLLOW,
    ),
];

#[test]
fn a_script_test_that_cannot_fail_is_refused() {
    refused("test/new.test.ts", HOLLOW_SCRIPT);
}

const SKIPPED_SCRIPT: &[(&str, &str)] = &[
    ("it.skip('a', () => { assert.equal(f(1), 2); });", SKIPPED),
    ("it.only('a', () => { assert.equal(f(1), 2); });", SKIPPED),
    ("xit('a', () => { assert.equal(f(1), 2); });", SKIPPED),
    ("it('a');", SKIPPED),
    (
        "test('a', { skip: true }, () => { assert.equal(f(1), 2); });",
        SKIPPED,
    ),
    (
        "test('a', { todo: 'later' }, () => { assert.equal(f(1), 2); });",
        SKIPPED,
    ),
    (
        "describe.skip('all', () => { it('a', () => { assert.equal(f(1), 2); }); });",
        SKIPPED,
    ),
    (
        "it('a', function () { this.skip(); assert.equal(f(1), 2); });",
        SKIPPED,
    ),
    (
        "it('a', () => { if (!tool) { return; } assert.equal(f(1), 2); });",
        SKIPPED,
    ),
];

const ASKING_SCRIPT: &[&str] = &[
            "describe('all', () => { it('a', () => { assert.equal(f(1), 2); }); });",
            "it('a', () => { asks(1); });\nfunction asks(n) { assert.equal(f(n), 2); }",
            "it('a', () => { try { f(1); assert.fail('no error'); } catch (e) { assert.match(e.message, /no/); } });",
            "it('a', async () => { await expect(f(1)).rejects.toThrow('no'); });",
            "it('a', () => { const before = read(); act(); assert.notEqual(before, read()); assert.equal(read(), 2); });",
            "test('a', { skip: false }, () => { assert.equal(f(1), 2); });",
];

#[test]
fn a_script_test_that_does_not_run_is_refused() {
    refused("test/new.test.ts", SKIPPED_SCRIPT);
    accepted("test/new.test.ts", ASKING_SCRIPT);
}

const HOLLOW_OSPREY: &[(&str, &str)] = &[
            ("test(\"a\", fn() => expect(true, true))\n", "FAIL tests/new.test.osp: test: a (1): nothing in this test can fail"),
            ("fn f(x) = x + 1\ntest(\"a\", fn() => expect(f(1), f(1)))\n", HOLLOW),
            ("fn f(x) = x + 1\ntest(\"a\", fn() => {\n  let a = f(1)\n  let b = f(1)\n  expect(a, b)\n})\n", HOLLOW),
            ("test(\"a\", fn() => print(\"done\"))\n", HOLLOW),
            ("test(\"a\", fn() => expectTrue(true))\n", HOLLOW),
            ("test(\"a\", fn() => {\n  expect(true, true)\n  expect(1 + 1, 2)\n})\n", "test: a (1): this assertion holds whatever the code does"),
            ("type Verdict = Pass | Fail { reason: string } | Skip { why: string }\ntest(\"a\", fn() => Skip { why: \"later\" })\n", SKIPPED),
];

const ASKING_OSPREY: &[&str] = &[
    "fn f(x) = x + 1\ntest(\"a\", fn() => expect(f(1), 2))\n",
    "fn asks(x) = expect(x + 1, 2)\ntest(\"a\", fn() => asks(1))\n",
    "fn asks(x) = fn() => expect(x + 1, 2)\ntest(\"a\", asks(1))\n",
];

#[test]
fn an_osprey_test_that_cannot_fail_or_does_not_run_is_refused() {
    refused("tests/new.test.osp", HOLLOW_OSPREY);
    accepted("tests/new.test.osp", ASKING_OSPREY);
}

#[test]
fn a_ported_check_that_asks_nothing_is_refused() {
    let head = "# osprey: flavor=python\nfrom testing import Check\n\ndef cases():\n    return ";
    let suite = |check: &str| format!("{head}[{check}]\n");
    for (check, held) in [
        ("Check.truth(\"a\", True, \"\")", false),
        ("Check.equal(\"a\", f(1), f(1))", false),
        ("Check.equal(\"a\", f(1), 2)", true),
        ("Check.truth(\"a\", f(1) == 2, \"\")", true),
    ] {
        let (report, passed) = check_one("tests/new.py", &suite(check));
        assert_eq!(passed, held, "{check}\n{report}");
        assert_eq!(
            report.contains("cases (1): this assertion holds"),
            !held,
            "{check}\n{report}"
        );
    }
}

fn check_one(file: &str, source: &str) -> (String, bool) {
    check(&[(file, source)], &[], "")
}

const TEXT_PROBES: &[(&str, &str)] = &[
            ("fn judge(s: &str) -> bool { s.contains(\"call(\") }", "FAIL src/new.rs: judge (1): ask the syntax tree"),
            ("fn judge(s: &str) -> bool { s.contains(\"call(\") || s.starts_with(\"fn \") }", "judge (2)"),
            ("fn judge(s: &str) -> bool { s.contains(\"is_ascii_uppercase\") }", PROBE),
            ("fn judge(s: &str) -> bool { [\"call(\", \"todo!(\"].iter().any(|n| s.contains(n)) }", "judge (2)"),
            ("const NAMES: [&str; 2] = [\"call(\", \"todo!(\"];\nfn judge(s: &str) -> bool { NAMES.iter().any(|n| s.contains(n)) }", "judge (2)"),
            ("fn judge(s: &str) -> bool { let name = \"call(\"; s.contains(name) }", PROBE),
            ("fn judge(s: &str) -> bool { s == \"call()\" }", PROBE),
            ("fn judge(s: &str) -> bool { Regex::new(\"call\\\\(\").is_ok_and(|r| r.is_match(s)) }", PROBE),
];

const NO_PROBES: &[&str] = &[
            "const KNOWN: [&str; 2] = [\"is_empty\", \"to_owned\"];\nfn known(name: &str) -> bool { KNOWN.contains(&name) || name == \"catch_unwind\" }",
            "fn message(s: &str) -> bool { s.contains(\"no such file\") || s.contains(\"(1)\") }",
    "fn emit(out: &mut String) { out.push_str(\"call(\"); }",
    "fn flag(s: &str) -> bool { s.starts_with(\"--verbose\") || s.ends_with(\".rs\") }",
    "#[cfg(test)]\nmod tests { #[test]\nfn t() { assert!(emit().contains(\"call(\")); } }",
];

const OTHER_PROBES: [(&str, &str); 3] = [
    (
        "src/new.c",
        "int judge(const char *s) {\n  return strstr(s, \"call(\") != 0;\n}\n",
    ),
    (
        "src/new.ts",
        "export const judge = (s: string) => s.includes('call(') || /call\\(/.test(s);",
    ),
    ("src/new.osp", "fn judge(s) = contains(s, \"call(\")\n"),
];

#[test]
fn code_that_judges_source_by_its_text_is_refused() {
    refused("src/new.rs", TEXT_PROBES);
    for (file, source) in OTHER_PROBES {
        refused(file, &[(source, PROBE)]);
    }
    accepted("src/new.rs", NO_PROBES);
}

/// A function that is one line over the limit, in each language: what opens it, what stands `{n}` lines in it, how many of those,
/// and what follows.
const LONG: &[(&str, &str, &str, usize, &str)] = &[
    ("src/new.rs", "fn long() {\n", "  a(0);\n", 18, "}\n"),
    (
        "src/new.rs",
        "impl T {\nfn long(&self) {\n",
        "  a(0);\n",
        18,
        "}\n}\n",
    ),
    (
        "src/new.c",
        "int long_one(int a)\n{\n",
        "  a(0);\n",
        17,
        "}\n",
    ),
    ("src/new.ts", "function long() {\n", "  a(0);\n", 18, "}\n"),
    (
        "src/new.ts",
        "export const long = () => {\n",
        "  a(0);\n",
        18,
        "};\n",
    ),
    (
        "src/new.osp",
        "fn long() = {\n",
        "  let a = 0\n",
        18,
        "}\nfn after() = 1\n",
    ),
    (
        "src/new.ospml",
        "long () =\n",
        "  a = 0\n",
        19,
        "\nafter () = 1\n",
    ),
];

#[test]
fn a_function_of_twenty_lines_is_refused_in_every_language() {
    for (file, head, line, count, tail) in LONG {
        let body = |count: usize| line.repeat(count);
        let (report, held) = check_one(file, &format!("{head}{}{tail}", body(*count)));
        assert!(!held, "{file}\n{report}");
        assert!(
            report.contains("(20): a function stays under 20 lines of code"),
            "{file}\n{report}"
        );
        let shorter = body(count.saturating_sub(1));
        let (report, held) = check_one(file, &format!("{head}{shorter}\n// a remark\n{tail}"));
        assert!(held, "{file} has 19 lines and a remark:\n{report}");
    }
}

#[test]
fn old_debt_may_stay_and_move_but_not_be_copied() {
    let [(_, long), ..] = BASE;
    let moved = "R100\tsrc/old.rs\tsrc/new.rs\n";
    let (report, held) = check(&[("src/new.rs", long)], &["src/old.rs"], moved);
    assert!(held, "a moved file keeps its debt:\n{report}");
    let (report, held) = check_one("src/new.rs", long);
    assert!(
        !held && report.contains("FAIL src/new.rs: long (21)"),
        "a copy is new debt:\n{report}"
    );
}

#[test]
fn old_debt_may_not_grow() {
    let [(_, long), (_, tests), ..] = BASE;
    let (report, held) = check_one("src/old.rs", &long.replace("1;\n2;", "1;\n0;\n2;"));
    assert!(
        !held && report.contains("FAIL src/old.rs: long (22)"),
        "{report}"
    );
    let emptied = tests.replace("fn sound() { assert_eq!(f(1), 2); }", "fn sound() {}");
    let (report, held) = check_one("tests/old.rs", &emptied);
    assert!(
        !held && report.contains("sound (1): nothing in this test"),
        "{report}"
    );
}

/// Each file of the base with the tests that go with it.
const TESTS: [(&str, &str); 3] = [
    ("tests/old.rs", "Rust: 3 tests"),
    ("test/old.test.ts", "Script: 2 tests"),
    ("tests/old.test.osp", "Osprey: 1 tests"),
];

#[test]
fn a_deleted_test_is_refused() {
    for (file, lost) in TESTS {
        let (report, held) = check(&[], &[file], "");
        assert!(!held, "{file}\n{report}");
        let said = format!("FAIL {lost} on the base, now 0. Never delete a test");
        assert!(report.contains(&said), "{report}");
    }
}

const BROKEN_RUST: &[(&str, &str)] = &[
    ("fn broken( {", "FAIL src/new.rs"),
    ("fn broken( {", "its parser can't read it"),
];

#[test]
fn a_file_that_its_parser_refuses_is_refused() {
    refused("src/new.rs", BROKEN_RUST);
    refused("src/new.ts", &[("function {", "its parser can't read it")]);
    refused("src/new.osp", &[("fn = = (", "its parser can't read it")]);
}

#[test]
fn a_list_that_is_missing_stops_the_check() {
    for (args, said) in [
        (&["a", "b", "c", "d", "e"][..], "d: "),
        (&[], "code-rules <base tree>"),
    ] {
        let output = code_rules(&std::env::temp_dir(), args);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).starts_with(said));
    }
}
