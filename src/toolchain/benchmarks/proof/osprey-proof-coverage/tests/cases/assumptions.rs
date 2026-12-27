//! [PROOF-GUARD-ASSUMES] A theorem that assumes what the shipped code is not shown
//! to check counts for nothing, however many have signed it. Each case here is one
//! way in which such a theorem could still have been counted.

use super::common::fixture;
use super::signatures::{assert_void, edit, state, state_from};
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

/// The guard's answer about `add_ok`, which assumes `n < 100`: `how` says whether that is a `rule` of the code itself or
/// only what the comment has `given`, and `backing` is what stands for it.
fn listed(how: &str, backing: &str) -> impl Fn(&Path) {
    let line = format!("assumes\tadd_ok\tfits\tn < 100\t{how}\t{backing}");
    move |repo: &Path| add(repo, ANSWER, &line)
}

fn assuming(backing: &str) -> impl Fn(&Path) {
    listed("given", backing)
}

/// The same, with the line in the comment of `add_ok` that names `backing` when the signers sign.
fn signed_with(how: &str, backing: &str) -> (bool, String) {
    let comment = format!("/-- Given fits: {backing} -/\n");
    state_from(
        |repo| {
            edit(repo, PROOFS, |lean| {
                lean.replace("theorem add_ok", &format!("{comment}theorem add_ok"))
            });
        },
        listed(how, backing),
    )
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
    // A function of the code that the theorem speaks of is neither, unless Lean read the assumption as its answer.
    for gone in ["always", "add_o", "dd_ok", ".", "EmittedRuntime.add"] {
        let why =
            format!("{LACKS} its comment names {gone}, which is no theorem about shipped code");
        assert_void(assuming(gone), &why);
    }
    // One that holds does not make up for one that nothing makes true.
    assert_void(
        |repo| {
            assuming("alpha_ok")(repo);
            add(repo, ANSWER, "assumes\tadd_ok\tsome\t0 < n\tgiven\t");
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
            let line = format!("assumes\talpha_ok\tless\tn < 9\tgiven\t{backing}");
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
        "alpha_ok".to_owned(),
    ] {
        let (right, text) = signed_with("given", &there);
        assert!(right, "{there}: {text}");
        assert!(
            text.contains("add_ok: counts: real code"),
            "{there}: {text}"
        );
    }
    // What Lean itself reads as the answer of a rule needs no comment.
    let (right, text) = state(listed("rule", "EmittedRuntime.add"));
    assert!(right, "{text}");
    assert!(text.contains("add_ok: counts: real code"), "{text}");
    // Another theorem's assumption is not this one's.
    let (right, text) = state(|repo| add(repo, ANSWER, "assumes\tadd_okay\th\tn < 1\tgiven\t"));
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

/// [PROOF-GUARD-ASSUMES] Two assumptions of one name are two: a line for one of them says nothing of the other.
#[test]
fn each_hidden_assumption_needs_a_check_of_its_own() {
    let line = |number: u8, backing: &str| {
        format!("assumes\tadd_ok\tclaim {number}\tn < {number} ∨ add n = n\tgiven\t{backing}")
    };
    let check = format!("{CORE}#add");
    assert_void(
        |repo| {
            add(repo, ANSWER, &line(1, &check));
            add(repo, ANSWER, &line(2, ""));
        },
        "`claim 2 : n < 2 ∨ add n = n`: its comment names no check",
    );
    let both = |comment: &str| {
        let comment = comment.replace("CHECK", &check);
        state_from(
            |repo| {
                edit(repo, PROOFS, |lean| {
                    lean.replace("theorem add_ok", &format!("{comment}theorem add_ok"))
                });
            },
            |repo| {
                add(repo, ANSWER, &line(1, &check));
                add(repo, ANSWER, &line(2, &check));
            },
        )
    };
    let (right, text) = both("/-- Given claim 1: CHECK\nGiven claim 2: CHECK -/\n");
    assert!(
        right && text.contains("add_ok: counts: real code"),
        "{text}"
    );
    // Neither one line for both nor two lines for one stood there for the two of them.
    for comment in [
        "/-- Given claim: CHECK -/\n",
        "/-- Given claim 1: CHECK -/\n",
        "/-- Given claim 1: CHECK\nGiven claim 1: CHECK\nGiven claim 2: CHECK -/\n",
    ] {
        let (right, text) = both(comment);
        assert!(!right, "{comment}: {text}");
        assert!(
            text.contains(
                "its comment names another check for an assumption than when it was signed"
            ),
            "{comment}: {text}"
        );
    }
}

/// What the comment of the theorem `name` in `lean` names, line by line.
fn names(lean: &str, name: &str) -> Vec<(String, String)> {
    given(lean, name)
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.to_owned(), b.to_owned())
}

#[test]
fn a_comment_speaks_only_for_the_theorem_under_it() {
    let lean = "namespace ns\n/-- Given low: a.c#f (because) -/\ntheorem first (low : p) : q := r\nend ns\n/-- Says it.\n\n  Given low: a.c#g\nGiven high: other -/\ntheorem first_again (low : p) : q := r\n";
    assert_eq!(names(lean, "ns.first"), [pair("low", "a.c#f")]);
    assert_eq!(names(lean, "first"), []);
    assert_eq!(
        names(lean, "first_again"),
        [pair("low", "a.c#g"), pair("high", "other")]
    );
    assert_eq!(names(lean, "firs"), []);
}

#[test]
fn a_theorem_that_another_comment_or_text_mentions_is_not_found_there() {
    let real = "/-- Given h: a.c#real -/\ntheorem foo (h : p) : q := r\n";
    for before in [
        "/- Given h: a.c#fake, for theorem foo (h : p) -/\n",
        "/-- Given h: a.c#fake -/\n-- theorem foo (h : p)\n",
        "/-- Given h: a.c#fake\ntheorem foo : q -/\ndef other := 1\n",
        "/- /-- Given h: a.c#fake -/ theorem foo : q -/\n",
        "def text := \"/-- Given h: a.c#fake -/ theorem foo : q\"\n",
        "def text := r#\"/-- Given h: a.c#fake -/ \" theorem foo : q\"#\n",
        "def quote := '\"'\ndef after' := 1\n",
        "namespace inner\n/-- Given h: a.c#fake -/\ntheorem foo : q := r\nend inner\n",
    ] {
        assert_eq!(
            names(&format!("{before}{real}"), "foo"),
            [pair("h", "a.c#real")],
            "{before}"
        );
        // Without a comment of its own it gets none.
        let bare = format!("{before}theorem foo (h : p) : q := r\n");
        let own = !before.ends_with("-/\n") && !before.contains("-/\n--");
        if own {
            assert_eq!(names(&bare, "foo"), [], "{before}");
        }
    }
}

#[test]
fn a_theorem_without_a_comment_gets_no_other_ones() {
    let commented = "/-- Given h: a.c#f -/\n";
    for between in [
        // The theorem above has the comment.
        "theorem above (h : p) : q := r\n",
        "def above := 1\n",
        "@[simp] theorem above : q := r\n/- Given h: a.c#g -/\n",
        "theorem above : q := r\n-- Given h: a.c#g\n",
        "theorem above : q := r\n/-! Given h: a.c#g -/\n",
        "instance : C := ⟨1⟩\n",
    ] {
        let lean = format!("{commented}{between}theorem foo (h : p) : q := r\n");
        assert_eq!(names(&lean, "foo"), [], "{between}");
    }
    // A line after the end of the comment is not in it, and what may stand there takes nothing away.
    for between in [
        "-- Given x: a.c#g\n",
        "/- Given x: a.c#g -/\n",
        "@[simp, grind =]\n",
        "private ",
        "@[simp] protected ",
    ] {
        let lean = format!("{commented}{between}theorem foo (h : p) : q := r\n");
        assert_eq!(names(&lean, "foo"), [pair("h", "a.c#f")], "{between}");
    }
}
