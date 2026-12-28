// 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
// THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
// AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
// NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE.
//! [PROOF-GUARD-KIND] The type of every theorem is worked out from the run, and
//! nobody types it in: a theorem that no run promotes stands in a file that
//! opens with the note that it only explains, or the build fails.
#![expect(
    clippy::expect_used,
    reason = "fixture setup failures must fail the test immediately"
)]

use super::common::{run, sign, MEASURE, RUN};
use super::repo::whole_repo_fixture;
use std::fs;
use std::path::Path;

const MANIFEST: &str = "scripts/proof/proof-guard/manifest.txt";
const TOOLS: &str = "src/toolchain/benchmarks/proof/tools";

const CHOSEN: &str = "  real code for chosen inputs only";
const NOTE: &str = "/- FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION -/\n";

fn put(repo: &Path, file: &str, text: &str) {
    fs::create_dir_all(repo.join(file).parent().expect("a folder")).expect("create a folder");
    fs::write(repo.join(file), text).expect("write a file");
}

fn edit(repo: &Path, file: &str, from: &str, to: &str) {
    let text = fs::read_to_string(repo.join(file)).expect("read a file");
    assert!(text.contains(from), "{file} holds {from}");
    put(repo, file, &text.replace(from, to));
}

/// Another file for the manifest, of this kind.
fn add(repo: &Path, name: &str, kind: &str, lean: &str) {
    let manifest = fs::read_to_string(repo.join(MANIFEST)).expect("read the manifest");
    put(
        repo,
        MANIFEST,
        &format!("{manifest}{TOOLS}/{name}.lean | {kind} | {name} |\n"),
    );
    put(repo, &format!("{TOOLS}/{name}.lean"), lean);
}

/// Whether every theorem stands where it may after `change`, and what the tool prints.
fn types(change: impl Fn(&Path)) -> (bool, String) {
    let repo = whole_repo_fixture();
    change(&repo);
    sign(&repo, RUN);
    let output = run(MEASURE, &repo, &["kinds"]);
    let all = [output.stdout, output.stderr].concat();
    (
        output.status.success(),
        String::from_utf8_lossy(&all).into_owned(),
    )
}

fn assert_wrong(change: impl Fn(&Path), sentence: &str) {
    let (right, text) = types(change);
    assert!(!right, "{sentence} has to fail: {text}");
    assert!(text.contains(sentence), "{sentence} in {text}");
    assert!(
        text.contains("ProofGuard.md#-invariant-what-makes-a-proof-real-"),
        "the rule in {text}"
    );
}

fn runtime(what: &str) -> String {
    format!("{TOOLS}/RuntimeProofs.lean: add_ok: it is explanatory: {what}")
}

#[test]
fn a_theorem_that_every_check_backs_is_about_real_code() {
    let (right, text) = types(|_| ());
    assert!(right, "{text}");
    assert!(
        text.contains("0 theorems stand where they may not"),
        "{text}"
    );
    assert!(
        text.contains("2 of 2 theorems pass the tool, and 2 of those count"),
        "{text}"
    );
    assert!(!text.contains(CHOSEN), "{text}");
}

#[test]
fn a_theorem_about_a_build_that_does_not_ship_is_explanatory() {
    let release = "target/proof/release/core.ll";
    assert_wrong(
        |repo| edit(repo, release, "i32 @add(", "i32 @its_caller("),
        &runtime("add is inlined away in the release build"),
    );
    assert_wrong(
        |repo| edit(repo, release, "add i32 %0, 1", "add nsw i32 %0, 1"),
        &runtime("the release build compiles add to other code"),
    );
    assert_wrong(
        |repo| edit(repo, "scripts/proof/release-builds.txt", "win32-x64 | x86_64-pc-linux-gnu | Demo clang version 21.1.0", "win32-x64 | x86_64-pc-linux-gnu | GCC 16"),
        &runtime("add is proven as Demo clang version 21.1.0 compiles it, and another compiler builds win32-x64 (GCC 16)"),
    );
    assert_wrong(
        |repo| {
            edit(repo, "scripts/proof/compiled-proofs.txt", "bin/core.o", "bin/core.o windows");
            edit(repo, "scripts/proof/release-builds.txt", "win32-x64 | x86_64-pc-linux-gnu | Demo clang version 21.1.0", "win32-x64 | x86_64-pc-linux-gnu | GCC 16");
        },
        &runtime("add is proven as Demo clang version 21.1.0 compiles it, and another compiler builds win32-x64 (GCC 16)"),
    );
    assert_wrong(
        |repo| {
            put(
                repo,
                "target/proof/answers/RuntimeProofs.answer",
                "failed\tnone of its functions is in the release build\n",
            );
        },
        &runtime("none of its functions is in the release build"),
    );
}

/// A theorem that runs shipped code on inputs somebody picked is true of that
/// code, says nothing about any other input, and has a type of its own.
#[test]
fn a_theorem_about_chosen_inputs_is_not_about_every_input() {
    let proofs = format!("{TOOLS}/RuntimeProofs.lean");
    let chosen = |repo: &Path| {
        edit(repo, &proofs, "[.int n] = .ok (n + 1)", "[.int 7] = .ok 8");
        edit(
            repo,
            "target/proof/breaks/runtime-gate.txt",
            "at-23456\tfalse",
            "at-23456\ttrue",
        );
    };
    let sentence = "add_ok: it is real code for chosen inputs only: it only runs inputs";
    assert_wrong(chosen, sentence);
    let (_, text) = types(chosen);
    assert!(text.contains(&format!("{CHOSEN}: 1")), "{text}");
}

#[test]
fn a_theorem_that_describes_a_call_or_survives_a_break_is_explanatory() {
    assert_wrong(
        |repo| {
            for file in [
                "target/proof/compiled/runtime-gate/shipped.ll",
                "target/proof/release/core.ll",
            ] {
                edit(repo, file, "add i32 %0, 1", "call i32 @osp_retain(i32 %0)");
            }
        },
        &runtime("it runs osp_retain, which the theorem only describes"),
    );
    assert_wrong(
        |repo| {
            edit(
                repo,
                "target/proof/breaks/runtime-gate.txt",
                "\tfalse\t",
                "\ttrue\t",
            );
        },
        &runtime("no break of the compiled code has shown it to be false"),
    );
}

#[test]
fn no_word_in_the_manifest_hides_a_theorem() {
    let hidden = "theorem hidden (n : Nat) : n = n := rfl\n";
    let other = |kind: &'static str, lean: String| {
        move |repo: &Path| {
            add(repo, "Other", kind, &lean);
            put(
                repo,
                "target/proof/answers/Other.answer",
                "failed\tit is about no code\n",
            );
        }
    };
    for kind in ["lemmas", "proof", "replays"] {
        assert_wrong(
            other(kind, hidden.to_owned()),
            &format!("{TOOLS}/Other.lean: hidden: it is explanatory"),
        );
        let (right, text) = types(other(kind, format!("{NOTE}{hidden}")));
        assert!(right, "{kind} with the note: {text}");
        assert!(
            text.contains("2 of 3 theorems pass the tool, and 2 of those count"),
            "{text}"
        );
        assert!(text.contains("  explanatory: 1"), "{text}");
    }
    // Shipped code and tools hold none, with the note or without it.
    for kind in ["tool", "source"] {
        for lean in [hidden.to_owned(), format!("{NOTE}{hidden}")] {
            assert_wrong(
                other(kind, lean),
                &format!("hidden: no theorem may stand in a file listed as `{kind}`"),
            );
        }
    }
    let (right, text) = types(other("fixture", hidden.to_owned()));
    assert!(
        right && text.contains("2 of 2 theorems pass"),
        "other people's theorems are none of ours: {text}"
    );
    // The note has to be where a reader sees it.
    assert_wrong(
        other(
            "proof",
            format!("{}{NOTE}{hidden}", "-- a line\n".repeat(10)),
        ),
        "Other.lean: hidden: it is explanatory",
    );
    // A theorem in a namespace, under an attribute, private or inside a section.
    let spelled = "namespace A\nsection\n@[simp] theorem one : 1 = 1 := rfl\nend\nend A\nprivate theorem two : 2 = 2 := rfl\nlemma three : 3 = 3 := rfl\n";
    let (_, text) = types(|repo| add(repo, "Other", "tool", spelled));
    assert!(
        text.contains("3 theorems stand where they may not"),
        "{text}"
    );
}

#[test]
fn beside_a_theorem_that_counts_every_other_gets_the_label_and_the_file_has_no_note() {
    let file = format!("{TOOLS}/RuntimeProofs.lean");
    let mixed = |repo: &Path| {
        edit(
            repo,
            &file,
            "theorem add_ok",
            "theorem of_a_model : 1 = 1 := rfl\n\ntheorem add_ok",
        );
    };
    let (right, text) = types(mixed);
    assert!(right, "{text}");
    let label = format!("{file}: of_a_model: FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION: explanatory, does not pass the tool");
    assert!(text.contains(&label), "{label} in {text}");
    assert!(text.contains("and 2 of those count"), "{text}");
    let noted = |repo: &Path| {
        mixed(repo);
        let lean = fs::read_to_string(repo.join(&file)).expect("read the proofs");
        put(repo, &file, &format!("{NOTE}{lean}"));
    };
    assert_wrong(noted, &format!("{file}: add_ok: it is proved of code that ships, and its file says that it only explains"));
}

#[test]
fn a_helper_is_one_only_while_a_theorem_about_real_code_stands_on_it() {
    let helped = |repo: &Path| {
        add(repo, "Helpers", "lemmas", "theorem step : 1 = 1 := rfl\n");
        edit(
            repo,
            "target/proof/answers/RuntimeProofs.answer",
            "about\t",
            "needs\tadd_ok\tstep\nabout\t",
        );
    };
    let (right, text) = types(helped);
    assert!(right, "{text}");
    assert!(text.contains("  helper: 1"), "{text}");
    assert_wrong(
        |repo| {
            helped(repo);
            edit(
                repo,
                "target/proof/release/core.ll",
                "i32 @add(",
                "i32 @its_caller(",
            );
        },
        "Helpers.lean: step: it is explanatory: no theorem about code that ships stands on it",
    );
}
