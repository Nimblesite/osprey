//! The forms of each language that the rules read: every one in a break that is refused and in a use that passes.

use crate::kit::{accepted, check_one, compare, refused};
use crate::{HOLLOW, PROBE, SKIPPED};

const HOLLOW_RUST: &[&str] = &[
    "for c in [].iter().rev() { assert_eq!(f(c), 2); }",
    "for c in &(vec![]) { assert_eq!(f(c), 2); }",
    "for (a, b) in [].iter().zip(all()) { assert_eq!(f(a), b); }",
    "for c in 3..3 { assert_eq!(f(c), 2); }",
    "f(1); assert_eq!(&(1), &1);",
    "f(1); assert!(1 < 2 && 3 <= 3);",
    "f(1); assert_ne!(-1, 1);",
    "f(1); assert!(1 != 2);",
    "let a = g(); assert!(a < 3 || a >= 3);",
    "let a = g(); assert!(a == 3 || a != 3);",
    "let a = g(); assert!(a.len() >= 0);",
    "assert!(matches!(g(), any));",
    "assert!(matches!(g(), Some(_) | None));",
    "assert!(matches!(g(), _));",
];

const ASKING_RUST: &[&str] = &[
    "for c in cases() { assert_eq!(f(c), 2); }",
    "for c in 0..=0 { assert_eq!(f(c), 2); }",
    "for c in 0..count() { assert_eq!(f(c), 2); }",
    "for c in (vec![1, 2]).into_iter().skip(1) { assert_eq!(f(c), 2); }",
    "for (a, b) in all().zip([1, 2]) { assert_eq!(f(a), b); }",
    "assert!(f(1) == 2 && f(2) != 3);",
    "assert!(*f(1) < -1);",
    "assert!(a() < 3 && a() >= 3);",
    "assert!(false, \"{}\", f(1));",
    "assert_matches!(f(1), Ok(2));",
    "assert!(matches!(g(), Some(n) if n > 1));",
    "assert!(matches!(g(), Some(1) | None));",
    "if f(1) != 2 { if deep() { panic!(\"no\"); } }",
    "if f(1) != 2 { match why() { 1 => panic!(\"no\"), _ => panic!(\"yes\") } }",
    "T::asks(1);",
    "T.asks(1);",
    "Own::given(1);",
];

/// Each body as the body of a test `t`, after what they call.
fn tests(bodies: &[&str]) -> Vec<String> {
    let around = "impl T { fn asks(&self, x: i64) { assert_eq!(f(x), 2); } }\ntrait Own { fn none(); fn given(x: i64) { assert_eq!(f(x), 2); } }\n";
    let test = |body: &&str| format!("{around}#[test]\nfn t() {{ {body} }}\n");
    bodies.iter().map(test).collect()
}

#[test]
fn every_form_of_rust_is_read_for_what_it_asks() {
    let sources = tests(HOLLOW_RUST);
    let sources: Vec<_> = sources.iter().map(|source| (&**source, HOLLOW)).collect();
    refused("tests/new.rs", &sources);
    let sources = tests(ASKING_RUST);
    accepted(
        "tests/new.rs",
        &sources.iter().map(String::as_str).collect::<Vec<_>>(),
    );
}

const HOLLOW_SCRIPT: &[&str] = &[
    "it('a', () => { f(1); assert.equal(`x`, 'x'); });",
    "it('a', () => { switch (f(1)) { case 1: assert.equal(f(1), 2); break; default: } });",
    "it('a', () => { f(1) && assert.equal(f(1), 2); });",
    "it('a', () => { if (false) { throw new Error('no'); } });",
    "it('a', () => { function never() { assert.equal(f(1), 2); } });",
    "it('a', () => { f(1); assert.notEqual(1, 2); });",
    "it('a', nothing);\nfunction nothing() { f(1); }",
];

const ASKING_SCRIPT: &[&str] = &[
    "it('a', () => { if (f(1) !== 2) { throw new Error('no'); } });",
    "it('a', () => { if (f(1)) { assert.equal(f(1), 2); } else { assert.equal(f(2), 3); } });",
    "it('a', () => { const n = 1; assert.match(f(n), /a/); assert.throws(() => f(n)); });",
    "it('a', asks);\nfunction asks() { assert.equal(f(1), 2); }",
    "for (const n of [1, 2]) { it(`takes ${n}`, () => { assert.equal(f(n), 2); }); }",
    "it('a', () => { assert.throws(() => f(1)); }); /* a\n remark */",
];

#[test]
fn every_form_of_script_is_read_for_what_it_asks() {
    refused(
        "test/new.test.ts",
        &HOLLOW_SCRIPT
            .iter()
            .map(|one| (*one, HOLLOW))
            .collect::<Vec<_>>(),
    );
    accepted("test/new.test.ts", ASKING_SCRIPT);
}

const ASKING_OSPREY: &[&str] = &[
    "fn f(x) = x + 1\ntest(\"a\", fn() => match f(1) {\n  2 => expect(f(2), 3)\n  _ => Fail { reason: \"no\" }\n})\n",
    "fn f(x) = x + 1\ntest(\"a\", fn() => expectFalse(f(1) == 3))\n",
    "let asks = fn(x) => expect(x + 1, 2)\ntest(\"a\", fn() => asks(1))\n",
    "fn f(x) = x + 1\ntest(\"a\", fn() => {\n  let list = [1, 2]\n  print(\"on\")\n  expect(f(1), 2)\n})\n",
    "fn f(x) = x + 1\nfor_each_title = 1\nfn suite(title) = test(title, fn() => expect(f(1), 2))\n",
    "module Asks {\n  export fn run(x) = expect(x + 1, 2)\n}\ntest(\"a\", fn() => Asks.run(1))\n",
    "fn f(x) = x + 1\ntest(\"a\", fn() => expectAll([f(1)]))\n",
];

const HOLLOW_OSPREY: &[&str] = &[
    "fn f(x) = x + 1\ntest(\"a\", fn() => match f(1) {\n  2 => expect(f(2), 3)\n  _ => print(\"no\")\n})\n",
    "fn f(x) = x + 1\ntest(\"a\", fn() => match true {\n  true => expect(f(2), 3)\n  _ => expect(f(1), 2)\n})\n",
    "test(\"a\", fn() => expectFalse(false))\n",
    "fn f(x) = x + 1\ntest(\"a\", fn() => {\n  fn inner() = expect(f(1), 2)\n  f(1)\n})\n",
];

#[test]
fn every_form_of_osprey_is_read_for_what_it_asks() {
    accepted("tests/new.test.osp", ASKING_OSPREY);
    refused(
        "tests/new.test.osp",
        &HOLLOW_OSPREY
            .iter()
            .map(|one| (*one, HOLLOW))
            .collect::<Vec<_>>(),
    );
}

const C: &[(&str, &str)] = &[
    ("/* a\n * remark */\n#include <string.h>\nstatic char *judge(const char *s) {\n  return strstr(s, \"call(\");\n}\n", PROBE),
    ("struct pair { int a; };\nint (*pick(int a))(int) {\n  return strcmp(name, \"call(\") ? 0 : 0;\n}\n", PROBE),
];

#[test]
fn every_form_of_c_is_read() {
    refused("src/new.c", C);
    let lines = "  a(0); \\\n".repeat(20);
    let long = format!("#define LONG(a) do {{ \\\n{lines}}} while (0)\n#define SHORT 1\n");
    refused(
        "src/new.c",
        &[(&long, "#define LONG (22): a function stays under 20")],
    );
    accepted(
        "src/new.c",
        &["// strstr(s, \"call(\")\nint one(void) { return '{' == '\\''; }\n"],
    );
}

const PROBES: &[(&str, &str)] = &[
    (
        "fn judge(s: &str) -> bool { s.contains(\"#[test]\") }",
        PROBE,
    ),
    (
        "fn judge(s: &str) -> bool { s.contains(\"_ => 1\") }",
        PROBE,
    ),
    (
        "fn judge(s: &str) -> bool { s.contains(&format!(\"{}call(\", own())) }",
        PROBE,
    ),
    (
        "trait Judge { fn judge(s: &str) -> bool { s.contains(\"call(\") } }",
        "Judge::judge (1)",
    ),
];

#[test]
fn every_form_of_search_is_read() {
    refused("src/new.rs", PROBES);
    accepted(
        "src/new.rs",
        &[
            "fn judge(s: &str) -> bool { s.contains(\"' unfinished\") || s.contains(concat!(\"a\", 1)) }",
            "fn outer() { fn inner() {} struct Own; inner() }",
        ],
    );
}

const PACKAGE: &str = "[package]\nname = \"c\"\n";
const TEST: &str = "#[test]\nfn t() { assert_eq!(f(1), 2); }\n";

/// Whether Cargo runs the test of `file` in a package with this manifest and these roots besides.
fn runs(manifest: &str, file: &str, more: &[(&str, &str)]) -> bool {
    let other = [("c/Cargo.toml", manifest), ("c/tests/seen.rs", TEST)];
    let base: Vec<_> = other.iter().chain(more).copied().collect();
    let now: Vec<_> = base.iter().copied().chain([(file, TEST)]).collect();
    let (report, held) = compare(&base, &now, "");
    assert!(held, "{report}");
    report.contains("Rust: 2")
}

const FOUND: [(&str, &str); 4] = [
    ("autobins", "c/src/bin/own.rs"),
    ("autobins", "c/src/bin/own/main.rs"),
    ("autobenches", "c/benches/own.rs"),
    ("autoexamples", "c/examples/own/main.rs"),
];

#[test]
fn cargo_finds_the_roots_of_every_kind() {
    for (key, file) in FOUND {
        assert!(runs(PACKAGE, file, &[]), "{file}");
        assert!(
            !runs(&format!("{PACKAGE}{key} = false\n"), file, &[]),
            "{file}"
        );
    }
    assert!(!runs(PACKAGE, "c/tests/own/deep.rs", &[]));
    let inner = (
        "c/src/lib.rs",
        "mod a { #[path = \"./own.rs\"]\nmod b; }\n#[path = 3]\nmod c;\ninclude!(own());\n",
    );
    assert!(runs(PACKAGE, "c/src/a/own.rs", &[inner]));
}

const CFG: &[(&str, bool)] = &[
    ("#[cfg_attr(windows, ignore)]", false),
    ("#[cfg_attr(unix, allow(dead_code))]", true),
    ("#[cfg(any(unix, windows))]", true),
    ("#[cfg(target_os = \"linux\")]", true),
    ("#[doc = \"a\"]", true),
];

#[test]
fn an_attribute_that_leaves_the_test_out_is_told_from_one_that_does_not() {
    for (attribute, held) in CFG {
        let (report, passed) = check_one("tests/new.rs", &format!("{attribute}\n{TEST}"));
        assert_eq!(passed, *held, "{attribute}\n{report}");
        assert_eq!(report.contains(SKIPPED), !held, "{attribute}\n{report}");
    }
}

#[test]
fn a_tree_without_source_stops_the_check() {
    let (report, held) = compare(&[("a.txt", "a")], &[("a.txt", "a")], "");
    assert!(!held, "{report}");
    assert_eq!(report, "", "nothing was compared, so there is no report");
}

/// Three functions, the last with `lines` calls, and what stands between them in a script.
fn script(lines: usize) -> String {
    [("first", 10), ("second", 10), ("third", lines)]
        .map(|(name, lines)| {
            let calls = "  wrapAdd(n, 1);\n".repeat(lines);
            format!("function {name}(n) {{\n{calls}  return n;\n}}\nprint(\"{name}\");\n")
        })
        .concat()
}

/// Osprey's TypeScript flavor puts what stands between the functions of a file into a `main` that starts on
/// line 1. The lines of the functions around it are not its own, and each of those is still measured.
#[test]
fn the_main_of_a_script_does_not_own_the_functions_around_it() {
    let (report, held) = check_one("src/osprey/new.ts", &script(16));
    assert!(held, "{report}");
    let (report, held) = check_one("src/osprey/new.ts", &script(17));
    let refused = "FAIL src/osprey/new.ts: third (20): a function stays under 20";
    assert!(!held && report.contains(refused), "{report}");
}

/// What stands between and below the functions is `main`'s, all of it, and none of theirs.
#[test]
fn the_main_of_a_script_owns_every_line_that_stands_outside_a_function() {
    let trailing = |lines: usize| format!("{}{}", script(10), "print(\"last\");\n".repeat(lines));
    let (report, held) = check_one("src/osprey/new.ts", &trailing(16));
    assert!(held, "{report}");
    let two_on_a_line = format!("{}print(1); print(2);\n", trailing(15));
    let (report, held) = check_one("src/osprey/new.ts", &two_on_a_line);
    assert!(held, "{report}");
    let (report, held) = check_one("src/osprey/new.ts", &trailing(17));
    let refused = "FAIL src/osprey/new.ts: main (20): a function stays under 20";
    assert!(!held && report.contains(refused), "{report}");
    assert!(!report.contains("third"), "{report}");
}
