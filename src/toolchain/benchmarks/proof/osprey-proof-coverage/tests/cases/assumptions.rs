//! [PROOF-GUARD-ASSUMES] A theorem that assumes what the shipped code is not shown
//! to check counts for nothing, however many have signed it. Each case here is one
//! way in which such a theorem could still have been counted.

use super::common::fixture;
use super::signatures::{assert_void, edit, state};
use osprey_proof_coverage::assumptions::given;
use osprey_proof_coverage::named_check::defined;
use std::path::Path;

const ANSWER: &str = "target/proof/answers/RuntimeProofs.answer";
const OTHER: &str = "target/proof/answers/DemoProofs.answer";
const PROOFS: &str = "src/toolchain/benchmarks/proof/tools/RuntimeProofs.lean";
const CORE: &str = "src/toolchain/compiler/runtime/core.c";
const LACKS: &str =
    "nothing in the shipped code is shown to make its assumption true: `fits : n < 100`:";

fn add(repo: &Path, file: &str, line: &str) {
    edit(repo, file, |text| format!("{text}{line}\n"));
}

/// The guard's answer about `add_ok`, which assumes `n < 100` and names `backing` for it.
fn assuming(backing: &str) -> impl Fn(&Path) + '_ {
    move |repo: &Path| {
        let line = format!("assumes\tadd_ok\tfits\tn < 100\t{backing}");
        add(repo, ANSWER, &line);
    }
}

#[test]
fn an_assumption_that_nothing_checks_voids_every_signature() {
    assert_void(assuming(""), &format!("{LACKS} its comment names no check"));
    // What is named has to be a function that the shipped file defines.
    for gone in [
        "src/toolchain/compiler/runtime/gone.c#add",
        "src/toolchain/compiler/runtime/core.c#ad",
        "src/toolchain/compiler/runtime/core.c#return",
        "src/toolchain/compiler/runtime/core.c#",
        "programs/demo.osp#add",
        "programs/../programs/demo.osp#main",
        "src/toolchain/vscode-extension/client/src/deep/panel.ts#a",
    ] {
        let why = format!("{LACKS} its comment names {gone}, which is no function of shipped code");
        assert_void(assuming(gone), &why);
    }
    // Or a theorem about shipped code: no word of an explanation, and nothing near one.
    for gone in ["always", "add_o", "dd_ok", "."] {
        let why =
            format!("{LACKS} its comment names {gone}, which is no theorem about shipped code");
        assert_void(assuming(gone), &why);
    }
    // One that holds does not make up for one that nothing makes true.
    assert_void(
        |repo| {
            assuming("alpha_ok")(repo);
            add(repo, ANSWER, "assumes\tadd_ok\tsome\t0 < n\t");
        },
        "to make its assumption true: `some : 0 < n`: its comment names no check",
    );
}

#[test]
fn theorems_that_only_lean_on_each_other_make_nothing_true() {
    assert_void(
        assuming("add_ok"),
        &format!("{LACKS} its comment names add_ok, which stands on this very theorem"),
    );
    // Neither of the two counts, whether the other one leans back or on nothing.
    for (backing, why) in [
        ("add_ok", "names add_ok, which stands on this very theorem"),
        ("", "names no check"),
    ] {
        let (right, text) = state(|repo| {
            assuming("alpha_ok")(repo);
            let line = format!("assumes\talpha_ok\tless\tn < 9\t{backing}");
            add(repo, OTHER, &line);
        });
        assert!(!right, "{text}");
        let of = |name: &str| {
            let start = format!("{name}: explanatory: ");
            text.lines()
                .find(|l| l.contains(&start))
                .unwrap_or_default()
        };
        let there = format!("{LACKS} its comment names alpha_ok, and there nothing in the shipped code is shown to make its assumption true: `less : n < 9`: its comment {why}");
        assert!(of("add_ok").contains(&there), "{there} in {text}");
        assert!(
            of("alpha_ok").contains("`less : n < 9`: its comment names"),
            "{text}"
        );
        assert!(text.contains("and 0 of those count"), "{text}");
    }
}

#[test]
fn a_check_that_nobody_saw_when_they_signed_voids_the_signature() {
    let named = |repo: &Path| {
        assuming(&format!("{CORE}#add"))(repo);
        edit(repo, PROOFS, |lean| {
            format!("/-- Given fits: {CORE}#add -/\n{lean}")
        });
    };
    assert_void(
        named,
        "its comment names another check for an assumption than when it was signed",
    );
}

#[test]
fn an_assumption_with_a_check_that_is_there_voids_nothing() {
    for there in [
        format!("{CORE}#add"),
        format!("{CORE}#add (it asks before the call)"),
        "EmittedRuntime.add".to_owned(),
        "alpha_ok".to_owned(),
    ] {
        let (right, text) = state(assuming(&there));
        assert!(right, "{there}: {text}");
        assert!(
            text.contains("add_ok: counts: real code"),
            "{there}: {text}"
        );
    }
    // Another theorem's assumption is not this one's.
    let (right, text) = state(|repo| add(repo, ANSWER, "assumes\tadd_okay\th\tn < 1\t"));
    assert!(right, "{text}");
    assert!(text.contains("add_ok: counts: real code"), "{text}");
}

#[test]
fn a_named_check_is_a_function_of_shipped_code_in_any_language() {
    let c = "// helper(n) checks\nint check(int n) { return other(n); }\n";
    let rust = "struct S;\nimpl S { fn check(&self) {} }\nfn plain() { other(); }\n#[cfg(test)]\nmod tests { fn only_here() {} }\n";
    let osprey = "module Rules\n    // helper checks\n    export check n = other n\n";
    let repo = fixture(&[
        ("src/a.c", c),
        ("src/a_tests.c", c),
        ("src/tests/a.c", c),
        ("examples/a.c", c),
        ("src/a.rs", rust),
        ("src/a.ospml", osprey),
        ("src/a.md", "check\n"),
    ]);
    let is = |path: &str, name: &str| defined(&repo, path, name).expect("the file is read");
    for (path, name) in [
        ("src/a.c", "check"),
        ("src/a.rs", "check"),
        ("src/a.rs", "plain"),
        ("src/a.ospml", "check"),
    ] {
        assert!(is(path, name), "{path}#{name}");
    }
    for (path, name) in [
        ("src/a.c", "helper"),
        ("src/a.c", "other"),
        ("src/a.rs", "only_here"),
        ("src/a.rs", "other"),
        ("src/a.ospml", "helper"),
        ("src/a.ospml", "other"),
        ("src/a_tests.c", "check"),
        ("src/tests/a.c", "check"),
        ("examples/a.c", "check"),
        ("src/a.md", "check"),
        ("src/gone.c", "check"),
    ] {
        assert!(!is(path, name), "{path}#{name}");
    }
}

#[test]
fn a_comment_speaks_only_for_the_theorem_under_it() {
    let lean = "/-- Given low: a.c#f (because) -/\ntheorem first (low : p) : q := r\n/-- Says it.\n\n  Given low: a.c#g\nGiven high: other -/\ntheorem first_again (low : p) : q := r\n";
    let of = |name: &str| -> Vec<(String, String)> { given(lean, name).into_iter().collect() };
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(of("ns.first"), [pair("low", "a.c#f")]);
    assert_eq!(
        of("first_again"),
        [pair("high", "other"), pair("low", "a.c#g")]
    );
    assert_eq!(of("firs"), []);
}
