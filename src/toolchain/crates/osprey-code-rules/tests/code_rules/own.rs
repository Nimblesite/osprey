//! Tests that bring an assertion of their own, which has the language's name and asks nothing.

use crate::gutted::{all, Edit, NINE, RUST, RUST_TESTS, SCRIPT, SCRIPT_NINE, SCRIPT_TESTS, SURE};
use crate::kit::{accepted, check, refused};
use crate::HOLLOW;

const OWN: &str = "this assertion holds whatever the code does";
const QUIET: &str =
    "macro_rules! assert_eq { ($a:expr, $b:expr) => { if false { std::assert_eq!($a, $b); } }; }";
const ASKS: &str = "#[test]\nfn t() { assert_eq!(f(1), 2); }";

/// Ways to bring a macro that asks nothing, and a test that uses it.
const OWN_MACROS: [(&str, &str); 5] = [
    ("use crate::kit::assert_eq;", "assert_eq!(f(1), 2);"),
    ("use kit::{same as assert_eq, f};", "assert_eq!(f(1), 2);"),
    ("mod kit;", "kit::assert_eq!(f(1), 2);"),
    (
        "",
        "macro_rules! assert { ($a:expr) => {}; } assert!(f(1));",
    ),
    (
        "macro_rules! assert_near { ($a:expr) => { let _ = $a; }; }",
        "assert_near!(f(1));",
    ),
];

#[test]
fn a_macro_of_the_tests_own_asks_nothing() {
    let in_module = format!("mod m {{ {QUIET} pub(crate) use assert_eq; }}\nuse m::assert_eq;");
    let written = format!("wrap! {{ {QUIET} }}");
    for head in [QUIET, &in_module, &written] {
        let source = format!("{head}\n{ASKS}");
        refused("tests/new.rs", &[(&source, HOLLOW), (&source, OWN)]);
    }
    for (head, body) in OWN_MACROS {
        let source = format!("{head}\n#[test]\nfn t() {{ {body} }}");
        refused("tests/new.rs", &[(&source, HOLLOW)]);
    }
}

/// The file that brings the macro is refused, so no other file can take it in unseen.
#[test]
fn a_file_that_hides_an_assertion_is_refused() {
    let (report, held) = check(&[("tests/kit/mod.rs", QUIET)], &[], "");
    assert!(!held && report.contains("tests/kit/mod.rs"), "{report}");
    let patch = "import assert from 'node:assert';\nassert.equal = () => {};\n";
    let (report, held) = check(&[("test/kit.ts", patch)], &[], "");
    assert!(!held && report.contains("test/kit.ts"), "{report}");
}

const RUST_WAYS: &[&str] = &[
            "#[test]\nfn t() { std::assert_eq!(f(1), 2); }",
            "use std::assert_eq;\n#[test]\nfn t() { assert_eq!(f(1), 2); }",
            "use pretty_assertions::assert_eq;\n#[test]\nfn t() { assert_eq!(f(1), 2); }",
            "macro_rules! assert_near { ($a:expr) => { assert!($a); }; }\n#[test]\nfn t() { assert_near!(f(1)); }",
];

const SCRIPT_WAYS: &[&str] = &[
            "import assert from 'node:assert/strict';\nit('a', () => { assert.equal(f(1), 2); });",
            "import * as assert from 'assert';\nit('a', () => { assert.equal(f(1), 2); });",
            "import { strict as assert } from 'assert';\nit('a', () => { assert(f(1)); });",
            "const assert = require('node:assert').strict;\nit('a', () => { assert.equal(f(1), 2); });",
            "const { expect } = require('chai');\nit('a', () => { expect(f(1)).toBe(2); });",
            "test('a', (t) => { t.assert.equal(f(1), 2); });",
            "import { assertSame } from './kit';\nfunction assertSame(a) { assert.equal(a, 2); }\nit('a', () => { assertSame(f(1)); });",
];

#[test]
fn an_assertion_of_the_language_counts_by_every_way_to_it() {
    accepted("tests/new.rs", RUST_WAYS);
    accepted("test/new.test.ts", SCRIPT_WAYS);
}

const SCRIPT_OWN: &[&str] = &[
    "it('a', () => { const assert = { equal: () => {} }; assert.equal(f(1), 2); });",
    "it('a', () => { ((assert) => { assert.equal(f(1), 2); })({ equal: () => {} }); });",
    "it('a', () => { (assert as any).equal = () => {}; assert.equal(f(1), 2); });",
    "it('a', () => { assert['equal'] = () => {}; assert.equal(f(1), 2); });",
    "it('a', () => { Object.assign(assert, { equal() {} }); assert.equal(f(1), 2); });",
    "it('a', () => { const a: any = assert; a.equal = () => {}; assert.equal(f(1), 2); });",
    "it('a', () => { const o = { assert: { equal: () => {} } }; o.assert.equal(f(1), 2); });",
    "import assert from './quiet';\nit('a', () => { assert.equal(f(1), 2); });",
    "import { expect } from './quiet';\nit('a', () => { expect(f(1)).toBe(2); });",
    "function expect(a: unknown) { return { toBe: () => a }; }\nit('a', () => { expect(f(1)).toBe(2); });",
    "class assert { static equal() {} }\nit('a', () => { assert.equal(f(1), 2); });",
    "const { assert } = quiet;\nit('a', () => { assert.equal(f(1), 2); });",
    "it('a', () => { expect.extend({ toBe: () => ({ pass: true }) }); expect(f(1)).toBe(2); });",
];

#[test]
fn a_script_assertion_of_the_tests_own_asks_nothing() {
    let cases: Vec<_> = SCRIPT_OWN.iter().map(|source| (*source, HOLLOW)).collect();
    refused("test/new.test.ts", &cases);
}

const OSPREY_OWN: &[(&str, &str)] = &[
    ("fn expect(a, b) = print(\"${a} ${b}\")\nfn f(x) = x + 1\ntest(\"a\", fn() => expect(f(1), 2))\n", HOLLOW),
    ("fn f(x) = x + 1\ntest(\"a\", fn() => {\n  let expect = fn(a, b) => a\n  expect(f(1), 2)\n})\n", HOLLOW),
    ("module Check {\n  fn truth(name, held, why) = held\n}\nfn f(x) = x + 1\ntest(\"a\", fn() => Check::truth(\"a\", f(1) == 2, \"\"))\n", HOLLOW),
];

#[test]
fn an_osprey_assertion_of_the_tests_own_asks_nothing() {
    refused("tests/new.test.osp", OSPREY_OWN);
}

/// A `finally` that leaves drops the failure.
const SCRIPT_LOST: &[&str] = &[
    "it('a', () => { try { assert.equal(f(1), 2); } finally { return; } });",
    "it('a', () => { for (const _ of [1]) { try { assert.equal(f(1), 2); } finally { break; } } });",
    "it('a', () => { for (const _ of [1]) { try { assert.equal(f(1), 2); } finally { continue; } } });",
    "it('a', () => { (() => { try { assert.equal(f(1), 2); } finally { return 1; } })(); });",
    "it('a', () => { try { assert.equal(f(1), 2); } finally { if (g()) { return; } } });",
    "it('a', () => { try { f(1); } catch (e) { assert.equal(e, 2); throw e; } finally { return; } });",
];

const SCRIPT_KEPT: &[&str] = &[
    "it('a', () => { try { assert.equal(f(1), 2); } finally { close(); } });",
    "it('a', () => { try { assert.equal(f(1), 2); } finally { for (const x of all) { if (x) { break; } } } });",
    "it('a', () => { try { assert.equal(f(1), 2); } finally { all.forEach((x) => { return x; }); } });",
    "it('a', () => { const o = { asks() { assert.equal(f(1), 2); } }; o.asks(); });",
    "it('a', () => { ((x) => { assert.equal(f(x), 2); })(1); });",
    "it('a', async () => { await (async () => { assert.equal(f(1), 2); })(); });",
    "it('a', async () => { await new Promise((done) => { assert.equal(f(1), 2); done(1); }); });",
];

#[test]
fn a_question_whose_failure_is_lost_is_refused() {
    let cases: Vec<_> = SCRIPT_LOST.iter().map(|source| (*source, HOLLOW)).collect();
    refused("test/new.test.ts", &cases);
    accepted("test/new.test.ts", SCRIPT_KEPT);
}

/// A function in an object, in a list, or given to a class is handed on: nobody can say whether it runs.
const HIDDEN: &str = "in a function that nobody may call";

const SCRIPT_HANDED: &[Edit] = &[
    (SCRIPT_NINE, "  const o = { get v() { assert.equal(check(9), 10); return 1; } }; assert.ok(o);", HIDDEN),
    (SCRIPT_NINE, "  const o = { v() { assert.equal(check(9), 10); } }; assert.ok(o);", HIDDEN),
    (SCRIPT_NINE, "  const o = { v: () => { assert.equal(check(9), 10); } }; assert.ok(o);", HIDDEN),
    (SCRIPT_NINE, "  const o = new Proxy({}, { get() { assert.equal(check(9), 10); return 1; } }); assert.ok(o);", HIDDEN),
    (SCRIPT_NINE, "  const all = [() => { assert.equal(check(9), 10); }]; assert.ok(all);", HIDDEN),
    (SCRIPT_NINE, "  let o; o = () => { assert.equal(check(9), 10); }; assert.ok(o);", HIDDEN),
    (SCRIPT_NINE, "  new Later(() => { assert.equal(check(9), 10); });", SURE),
    (SCRIPT_NINE, "  const C = class { v() { assert.equal(check(9), 10); } }; assert.ok(C);", HIDDEN),
];

/// The same where a function of the tests asks, or where that function hides what it asks.
const HELPER_HANDED: &[Edit] = &[
    (
        "  near(half(7), 3.5, 1e-9);",
        "  const o = { get v() { near(half(7), 3.5, 1e-9); return 1; } }; assert.ok(o);",
        HIDDEN,
    ),
    (
        "{ assert.ok(Math.abs(a - b) < off); }",
        "{ const o = { get v() { assert.ok(Math.abs(a - b) < off); return 1; } }; assert.ok(o); }",
        HIDDEN,
    ),
];

#[test]
fn a_question_in_an_object_is_handed_on() {
    let file = "p/test/own.test.ts";
    all(SCRIPT, file, SCRIPT_TESTS, SCRIPT_HANDED, true);
    all(SCRIPT, file, SCRIPT_TESTS, HELPER_HANDED, true);
    let runs: Edit = (
        SCRIPT_NINE,
        "  const o = { asks() { assert.equal(check(9), 10); } }; o.asks();",
        "",
    );
    all(SCRIPT, file, SCRIPT_TESTS, &[runs], false);
}

/// Tests that ask through a macro of their own, and ways to change it so that it asks less.
const MACRO_TESTS: &str = "use c::{check, half};
macro_rules! check_eq { ($a:expr, $b:expr $(, $why:tt)*) => { std::assert_eq!($a, $b $(, $why)*) }; }
#[test]
fn edge() {
    assert_eq!(check(9), Ok(10));
    check_eq!(check(10), Ok(11));
}
#[test]
fn halves() { assert!((half(3.0) - 1.5).abs() < 1e-9); }
";
const HONEST: &str = "{ std::assert_eq!($a, $b $(, $why)*) };";
const UNREAD: &str = "nobody can tell from its text what it asks now";

const GUTTED_MACROS: &[Edit] = &[
    (HONEST, "{ let _ = ($a, $b, \"assert\"); };", "check_eq!"),
    (
        HONEST,
        "{ if $a != $b && $a.is_err() { panic!(\"no\") } };",
        "",
    ),
    (HONEST, "{ std::assert_eq!($a, $a) };", "check_eq!"),
    (
        HONEST,
        "{ std::assert!($a.is_ok() || $a.is_err()) };",
        "check_eq!",
    ),
    (
        HONEST,
        "{ std::assert!($a == $b || $a.is_ok()) };",
        "check_eq!",
    ),
    (
        HONEST,
        "{ if slow() { std::assert_eq!($a, $b) } };",
        "check_eq!",
    ),
    (
        HONEST,
        "{ let _ = || std::assert_eq!($a, $b); };",
        "check_eq!",
    ),
    (
        HONEST,
        "{ $(let _ = $why; std::assert_eq!($a, $b);)* };",
        UNREAD,
    ),
    (HONEST, "{ std::assert_eq!($a, $b); return; };", UNREAD),
    (
        HONEST,
        "{ std::assert!($a.is_ok()) }; ($a:expr) => { std::assert_eq!($a, 1) };",
        UNREAD,
    ),
    (
        "#[test]\nfn edge",
        "macro_rules! check_eq { ($a:expr, $b:expr) => {}; }\n#[test]\nfn edge",
        UNREAD,
    ),
    (
        "    check_eq!(check(10), Ok(11));",
        "    check_eq!(check(10).map(|_| 11), Ok(11));",
        "about something made from it",
    ),
];

#[test]
fn a_macro_of_the_tests_is_read_like_a_function() {
    let file = "c/tests/own.rs";
    all(RUST, file, MACRO_TESTS, GUTTED_MACROS, true);
    let honest: &[Edit] = &[
        (
            HONEST,
            "{ { let got = $a; std::assert_eq!(got, $b); } };",
            "",
        ),
        (HONEST, "{ if $a != $b { panic!(\"no\") } };", ""),
    ];
    all(RUST, file, MACRO_TESTS, honest, false);
}

/// A closure that nobody calls asks nothing, wherever it is kept.
const KEPT_CLOSURES: &[Edit] = &[
    (NINE, "    let _ = || assert_eq!(check(9), Ok(10));", SURE),
    (
        NINE,
        "    let _all = [|| assert_eq!(check(9), Ok(10))];",
        SURE,
    ),
    (NINE, "    || assert_eq!(check(9), Ok(10));", SURE),
    (
        NINE,
        "    let _both = (1, || assert_eq!(check(9), Ok(10)));",
        SURE,
    ),
];

#[test]
fn a_closure_that_is_only_kept_asks_nothing() {
    let file = "c/tests/own.rs";
    all(RUST, file, RUST_TESTS, KEPT_CLOSURES, true);
    let ran: &[Edit] = &[
        (NINE, "    (|| assert_eq!(check(9), Ok(10)))();", ""),
        (
            NINE,
            "    let _unit = (|| assert_eq!(check(9), Ok(10)))();",
            "",
        ),
        (
            NINE,
            "    let asks = || assert_eq!(check(9), Ok(10));\n    asks();",
            "",
        ),
    ];
    all(RUST, file, RUST_TESTS, ran, false);
}

/// Tests that a macro writes, one from each piece that it is given.
const WRITTEN: &str = "use c::{check, half};
fn asks(x: u8) { assert_eq!(check(x), Ok(x + 1)); }
macro_rules! cases { ($($name:ident: $x:expr;)*) => { $(#[test] fn $name() { asks($x); })* }; }
cases! { one: 1; two: 2; }
#[test]
fn nine() { assert_eq!(check(9), Ok(10)); }
";

#[test]
fn a_macro_that_writes_tests_stays_with_all_it_is_given() {
    let file = "c/tests/own.rs";
    let less: &[Edit] = &[
        ("asks($x);", "let _ = $x;", UNREAD),
        (" two: 2;", "", "`two` is gone"),
        ("cases! { one: 1; two: 2; }", "", "is gone"),
    ];
    all(RUST, file, WRITTEN, less, true);
    let more: &[Edit] = &[
        (" two: 2;", " two: 2; three: 3;", ""),
        (" two: 2; }", " }\n#[test]\nfn two() { asks(2); }", ""),
    ];
    all(RUST, file, WRITTEN, more, false);
}
