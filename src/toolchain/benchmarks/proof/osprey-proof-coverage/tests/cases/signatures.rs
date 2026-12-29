// 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
// THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
// AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
// NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE.
//! [PROOF-GUARD-SIGNED] A theorem that passes counts only under two signatures
//! that this run finds good. Each forgery here is one that an agent could write.
#![expect(
    clippy::expect_used,
    reason = "fixture setup failures must fail the test immediately"
)]

use super::common::{found_out, git, run, sign, APPLIED, MEASURE, RUN, SIGNATURES};
use super::repo::whole_repo_fixture;
use osprey_proof_coverage::signatures::is_ordinary;
use std::fs;
use std::path::{Path, PathBuf};

const PROOFS: &str = "src/toolchain/benchmarks/proof/tools/RuntimeProofs.lean";
const NOTE: &str = "/- FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION -/\n";

pub(super) fn signed_fixture() -> PathBuf {
    let repo = whole_repo_fixture();
    sign(&repo, RUN);
    repo
}

pub(super) fn edit(repo: &Path, file: &str, change: impl Fn(&str) -> String) {
    let text = fs::read_to_string(repo.join(file)).expect("read a file");
    let changed = change(&text);
    assert_ne!(changed, text, "{file} changes");
    fs::write(repo.join(file), changed).expect("write a file");
}

/// Changes the signatures and commits them as `session`.
pub(super) fn commit(repo: &Path, session: &str, change: impl Fn(&str) -> String) {
    edit(repo, SIGNATURES, change);
    git(repo, &["add", SIGNATURES]);
    git(
        repo,
        &[
            "commit",
            "-qm",
            &format!("Sign\n\nClaude-Session: https://claude.ai/code/{session}"),
        ],
    );
}

/// The line about `add_ok` after `change`, and whether everything stands where it may.
pub(super) fn state(change: impl Fn(&Path)) -> (bool, String) {
    state_from(|_| (), change)
}

/// The same when `first` happened before the signers signed.
pub(super) fn state_from(first: impl Fn(&Path), change: impl Fn(&Path)) -> (bool, String) {
    let repo = whole_repo_fixture();
    first(&repo);
    sign(&repo, RUN);
    change(&repo);
    found_out(&repo, RUN);
    let output = run(MEASURE, &repo, &["kinds"]);
    let all = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
    (output.status.success(), all)
}

/// `add_ok` does not count after `change`, for this reason: its signatures don't hold.
pub(super) fn assert_void(change: impl Fn(&Path), why: &str) {
    assert_explains(change, "passes the tool", why);
}

/// `add_ok` itself is refused after `change`, for this reason, whoever signed it.
pub(super) fn assert_refused(change: impl Fn(&Path), why: &str) {
    assert_explains(change, "does not pass the tool", why);
}

/// `add_ok` stands so after `change`, for this reason, and its file has to say so.
fn assert_explains(change: impl Fn(&Path), stands: &str, why: &str) {
    let (right, text) = state(&change);
    assert!(!right, "{why}: {text}");
    let line = text
        .lines()
        .find(|l| l.contains(&format!("add_ok: FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION: real code, {stands}")));
    assert!(line.is_some_and(|l| l.contains(why)), "{why} in {text}");
    assert!(text.contains("and 1 of those count"), "{text}");
    // With the note on its file, a theorem that nobody vouches for is no error.
    let (right, text) = state(|repo| {
        change(repo);
        edit(repo, PROOFS, |lean| format!("{NOTE}{lean}"));
    });
    assert!(right, "{why}, with the note: {text}");
}

fn only_add(line: &str, change: impl Fn(&str) -> String) -> String {
    if line.contains("#add_ok") {
        change(line)
    } else {
        line.to_owned()
    }
}

pub(super) fn each(text: &str, change: impl Fn(&str) -> String) -> String {
    text.lines().map(|l| only_add(l, &change) + "\n").collect()
}

#[test]
fn a_theorem_counts_under_two_good_signatures_and_no_fewer() {
    let (right, text) = state(|_| ());
    assert!(right, "{text}");
    assert!(
        text.contains("add_ok: counts: real code, passes the tool, signed by session_a, session_b"),
        "{text}"
    );
    assert!(
        text.contains("A signer's session id is only a claim"),
        "{text}"
    );
    let without = |gone: &'static str| {
        move |repo: &Path| {
            edit(repo, SIGNATURES, |t| {
                t.lines()
                    .filter(|l| !(l.contains("#add_ok") && l.contains(gone)))
                    .flat_map(|l| [l, "\n"])
                    .collect()
            });
        }
    };
    assert_void(without("session_"), "nobody signed it");
    assert_void(without("session_b"), "1 of 2 agents have signed it");
    // The same agent twice is one agent.
    assert_void(
        |repo| {
            commit(repo, "session_a", |t| {
                each(t, |l| {
                    l.replace("session_b |", "session_a |")
                        .replace("session_b.", "other.")
                })
            });
            edit(repo, APPLIED, |t| {
                each(t, |l| l.replace("\tsession_b\t", "\tsession_a\t"))
            });
        },
        "1 of 2 agents have signed it",
    );
}

#[test]
fn a_forged_signature_is_void() {
    assert_void(
        |repo| {
            commit(repo, "session_author", |t| {
                each(t, |l| l.replace("session_b", "session_author"))
            });
            edit(repo, APPLIED, |t| {
                each(t, |l| l.replace("session_b", "session_author"))
            });
        },
        "the signature of session_author is void: the signer wrote on the proof or on the code",
    );
    assert_void(
        |repo| {
            commit(repo, "session_a", |t| {
                each(t, |l| l.replace("session_b", "session_c"))
            });
            edit(repo, APPLIED, |t| {
                each(t, |l| l.replace("session_b", "session_c"))
            });
        },
        "the signature of session_c is void: another session committed it, or nobody did",
    );
    assert_void(
        |repo| {
            edit(repo, SIGNATURES, |t| {
                each(t, |l| l.replace("session_b", "session_c"))
            });
            edit(repo, APPLIED, |t| {
                each(t, |l| l.replace("session_b", "session_c"))
            });
        },
        "another session committed it, or nobody did",
    );
}

/// [PROOF-GUARD-COMMENT] Spaces and capitals don't make words somebody's own.
#[test]
fn a_comment_in_another_signers_words_is_void() {
    for (own, copied) in [
        ("proves: session_b read", "proves:  SESSION_A  read"),
        ("valid: session_b broke", "valid: session_a broke"),
    ] {
        assert_void(
            |repo| commit(repo, "session_b", |t| each(t, |l| l.replace(own, copied))),
            "the signature of session_b is void: its comment is another signer's, word for word",
        );
    }
}

#[test]
fn a_signature_is_void_once_the_proof_or_the_code_changes() {
    assert_void(
        |repo| {
            edit(repo, PROOFS, |t| {
                format!("{t}theorem more : 1 = 1 := rfl\n")
            });
        },
        "the proof has changed since",
    );
    assert_void(
        |repo| {
            edit(
                repo,
                "target/proof/compiled/runtime-gate/emitted/EmittedRuntime.lean",
                |t| t.replace("end ", "def more := 1\nend "),
            );
        },
        "the code has changed since",
    );
    // A comment is neither.
    let (right, text) = state(|repo| edit(repo, PROOFS, |t| format!("/- a note -/\n{t}")));
    assert!(right, "{text}");
}

#[test]
fn a_break_has_to_kill_the_theorem_in_this_run() {
    let applied = |from: &'static str, to: &'static str| {
        move |repo: &Path| edit(repo, APPLIED, |t| each(t, |l| l.replace(from, to)))
    };
    assert_void(
        applied("session_b\tfalse", "session_b\tthe theorem stays true"),
        "the signature of session_b is void: the theorem stays true",
    );
    assert_void(
        applied("\tsession_b\t", "\tsession_x\t"),
        "this run did not apply its break",
    );
    assert_void(
        applied("broken by session_b", "broken by session_a"),
        "its break makes the same code as another one",
    );
    // The lazy code is a second break, and neither may be the other.
    for same in ["code broken by session_b", "lazy code by session_a"] {
        assert_void(
            move |repo: &Path| {
                edit(repo, APPLIED, |t| {
                    each(t, |l| l.replace("lazy code by session_b", same))
                });
            },
            "its break makes the same code as another one",
        );
    }
    // Evidence of another run is none.
    let repo = signed_fixture();
    edit(&repo, APPLIED, |t| t.replace("false", "false "));
    let output = run(MEASURE, &repo, &["kinds"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("changed after this run found it out"));
}

#[test]
fn one_break_changes_an_ordinary_answer() {
    let input = |a: &'static str, b: &'static str| {
        move |repo: &Path| {
            commit(repo, "session_a", |t| {
                each(t, |l| {
                    if l.contains("session_a") {
                        l.replace("| 23456", &format!("| {a}"))
                    } else {
                        l.to_owned()
                    }
                })
            });
            commit(repo, "session_b", |t| {
                each(t, |l| {
                    if l.contains("| session_b") {
                        l.replace("| 23456", &format!("| {b}"))
                    } else {
                        l.to_owned()
                    }
                })
            });
        }
    };
    let types = |words: &'static str| {
        move |repo: &Path| {
            edit(repo, APPLIED, |t| {
                each(t, |l| l.replace("\t\t", &format!("\t{words}\t")))
            });
        }
    };
    assert_void(
        input("0", "1"),
        "no break changes the answer for an ordinary input",
    );
    let (right, text) = state(input("0", "77"));
    assert!(right, "{text}");
    // A function that takes nothing works on a state, which has flags beside its numbers.
    let (right, text) = state(input("1 0 0", "1 0 9"));
    assert!(right, "{text}");
    assert_void(
        input("1 0 64", "0 -1 2"),
        "no break changes the answer for an ordinary input",
    );
    // A function of flags alone has none, so the two have to change different answers. What it takes is read from it.
    let flags = |a, b, words| {
        move |repo: &Path| {
            input(a, b)(repo);
            types(words)(repo);
        }
    };
    let (right, text) = state(flags("true false", "true true", "i1 i1"));
    assert!(right, "{text}");
    assert_void(
        flags("true  false", "true false", "Bool Bool"),
        "both breaks change the answer for the same flags",
    );
    assert_void(
        flags("true 0", "false 0", "i1 i64"),
        "no break changes the answer for an ordinary input",
    );
    for ordinary in ["23456", "77 3", "-6 true", "100"] {
        assert!(is_ordinary(ordinary), "{ordinary}");
    }
    for edge in [
        "0",
        "1 77",
        "77 -1",
        "64",
        "-128",
        "2147483647",
        "9223372036854775807",
        "-9223372036854775808",
        "18446744073709551615",
    ] {
        assert!(!is_ordinary(edge), "{edge}");
    }
}

#[test]
fn a_line_that_is_no_signature_stops_everything() {
    for (change, why) in [
        (("session_b |", "Claude |"), "the signer is a session id"),
        (
            ("signed-breaks/session_b", "../../break"),
            "a break is a patch in",
        ),
        (
            ("signed-breaks/session_b", "signed-breaks/../b"),
            "a break is a patch in",
        ),
        ((" | 23456", ""), "not `proof file#theorem"),
        ((" | given: none", ""), "not `proof file#theorem"),
        (("lazy: ", ""), "not `proof file#theorem"),
        ((" | proves: ", " | "), "not `proof file#theorem"),
        ((" | valid: ", " "), "not `proof file#theorem"),
        (
            (
                "proves: session_b read that the shipped code gives the right answer",
                "proves: it is right",
            ),
            "`proves:` explains nothing in fewer than 8 words",
        ),
        (
            ("lazy: scripts/", "lazy: other/scripts/"),
            "a break is a patch in",
        ),
        (("#add_ok", "#gone"), "there is no such theorem"),
    ] {
        let (right, text) = state(|repo| {
            commit(repo, "session_b", |t| {
                each(t, |l| l.replace(change.0, change.1))
            });
        });
        assert!(!right, "{why}: {text}");
        assert!(text.contains(why), "{why} in {text}");
    }
}

#[test]
fn the_width_of_a_word_is_no_operand() {
    use osprey_proof_coverage::signatures::{is_ordinary, operands};
    let of_words = "Nat BitVec BitVec";
    assert!(is_ordinary(operands(of_words, "64 23 7")));
    assert!(!is_ordinary(operands(of_words, "64 23 1")));
    assert!(!is_ordinary(operands(of_words, "23 64 7")));
    assert!(!is_ordinary(operands("Nat Nat", "64 23")));
}
