// 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
// THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
// AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
// NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE.
//! [PROOF-GUARD-AUTHORS] A squash merge drops every commit of a pull request. The
//! signatures it held count on, and no attack that the commits would have shown gets by.
#![expect(
    clippy::expect_used,
    reason = "fixture setup failures must fail the test immediately"
)]

use super::common::{git, run, APPLIED, MEASURE, SIGNATURES};
use super::signatures::{assert_void, commit, each, edit, state};
use osprey_proof_coverage::history::AUTHORS;
use std::fs;
use std::path::Path;

const PROOFS: &str = "src/toolchain/benchmarks/proof/tools/RuntimeProofs.lean";
const FORGED: &str = "another session committed it, or nobody did";
const WROTE: &str = "the signer wrote on the proof or on the code";
const MAIN: &str = "refs/remotes/origin/main";

/// Records the authors, then puts one commit without any session in the place of all there were, as `main`.
fn squash(repo: &Path) {
    record(repo);
    fs::remove_dir_all(repo.join(".git")).expect("drop the history");
    git(repo, &["init", "-q"]);
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "All of it (#879)"]);
    git(repo, &["update-ref", MAIN, "HEAD"]);
}

fn record(repo: &Path) {
    let output = run(MEASURE, repo, &["authors"]);
    assert!(output.status.success(), "{output:?}");
}

/// What `authors --check` says, and whether it passes.
fn check(repo: &Path) -> (bool, String) {
    let output = run(MEASURE, repo, &["authors", "--check"]);
    let all = [output.stdout, output.stderr].concat();
    (
        output.status.success(),
        String::from_utf8_lossy(&all).into_owned(),
    )
}

/// Commits everything as `session`.
fn commit_all(repo: &Path, session: &str) {
    git(repo, &["add", "-A"]);
    let message = format!("Change\n\nClaude-Session: https://claude.ai/code/{session}");
    git(repo, &["commit", "-qm", &message]);
}

/// Puts `signer` in the place of `session_b`, in a commit of `committer`.
fn sign_as(repo: &Path, signer: &str, committer: &str) {
    let renamed = |text: &str| each(text, |l| l.replace("session_b", signer));
    commit(repo, committer, renamed);
    edit(repo, APPLIED, renamed);
}

/// After `change` no signature in the whole repository holds, for this reason.
fn assert_all_void(change: impl Fn(&Path), why: &str) {
    let (right, text) = state(change);
    assert!(!right, "{why}: {text}");
    assert!(text.contains("and 0 of those count"), "{text}");
    let line = text.lines().find(|l| l.contains(": add_ok: "));
    assert!(line.is_some_and(|l| l.contains(why)), "{why} in {text}");
}

#[test]
fn signatures_count_on_after_a_squash() {
    let counts = "add_ok: counts: real code, passes the tool, signed by session_a, session_b";
    let (right, text) = state(squash);
    assert!(right, "{text}");
    assert!(text.contains(counts), "{text}");
    // And after the next ones, whatever else those change.
    let (right, text) = state(|repo| {
        squash(repo);
        fs::write(repo.join("other.txt"), "other\n").expect("write a file");
        commit_all(repo, "session_z");
        squash(repo);
    });
    assert!(right, "{text}");
    assert!(text.contains(counts), "{text}");
    // An agent signs in a pull request of its own, and the squash of that one keeps it too.
    for squashed in [false, true] {
        let (right, text) = state(|repo| {
            squash(repo);
            sign_as(repo, "session_c", "session_c");
            if squashed {
                squash(repo);
            }
        });
        assert!(right, "{text}");
        assert!(text.contains("signed by session_a, session_c"), "{text}");
    }
}

#[test]
fn a_signature_forged_after_a_squash_is_void() {
    for committer in ["session_a", "session_author", "session_d"] {
        assert_void(
            |repo| {
                squash(repo);
                sign_as(repo, "session_c", committer);
            },
            &format!("the signature of session_c is void: {FORGED}"),
        );
    }
    // Nobody committed it.
    assert_void(
        |repo| {
            squash(repo);
            let renamed = |text: &str| each(text, |l| l.replace("session_b", "session_c"));
            edit(repo, SIGNATURES, renamed);
            edit(repo, APPLIED, renamed);
        },
        FORGED,
    );
    // A line of `main` that somebody else changes is a new line.
    assert_void(
        |repo| {
            squash(repo);
            commit(repo, "session_d", |t| {
                each(t, |l| {
                    l.replace("session_b broke", "session_b really broke")
                })
            });
        },
        &format!("the signature of session_b is void: {FORGED}"),
    );
}

#[test]
fn a_line_copied_from_another_signer_is_void_after_a_squash() {
    assert_void(
        |repo| {
            squash(repo);
            // Its own name and commit, and the words of session_a.
            commit(repo, "session_c", |t| {
                each(t, |l| {
                    l.replace("| session_b |", "| session_c |")
                        .replace("session_b read", "session_a read")
                        .replace("session_b broke", "session_a broke")
                })
            });
        },
        "the signature of session_c is void: its comment is another signer's, word for word",
    );
}

#[test]
fn a_proof_altered_after_signing_is_void_through_a_squash() {
    for squashed in [false, true] {
        assert_void(
            |repo| {
                squash(repo);
                edit(repo, PROOFS, |t| {
                    format!("{t}theorem more : 1 = 1 := rfl\n")
                });
                commit_all(repo, "session_d");
                record(repo);
                if squashed {
                    squash(repo);
                }
            },
            "the proof has changed since",
        );
    }
}

#[test]
fn an_author_never_signs_whatever_the_squash_dropped() {
    let signs = |repo: &Path| {
        squash(repo);
        sign_as(repo, "session_author", "session_author");
    };
    assert_void(signs, WROTE);
    // It takes itself off the record.
    let forget = |repo: &Path| {
        edit(repo, AUTHORS, |t| {
            t.replace("session_author", "session_other")
        });
        commit_all(repo, "session_author");
    };
    assert_all_void(
        |repo| {
            signs(repo);
            forget(repo);
        },
        "does not say that session_author wrote on",
    );
    assert_all_void(
        |repo| {
            signs(repo);
            fs::remove_file(repo.join(AUTHORS)).expect("drop the record");
        },
        "does not say who wrote",
    );
    // Whoever wrote on the proof in this very pull request, recorded or not.
    let late = |repo: &Path| {
        squash(repo);
        edit(repo, PROOFS, |t| format!("/- a note -/\n{t}"));
        commit_all(repo, "session_c");
        sign_as(repo, "session_c", "session_c");
    };
    assert_void(late, "does not say that session_c wrote on");
    assert_void(
        |repo| {
            late(repo);
            record(repo);
        },
        WROTE,
    );
    assert_void(
        |repo| {
            late(repo);
            squash(repo);
        },
        WROTE,
    );
}

/// A commit on `main` that names its session is read, whatever the record says.
#[test]
fn an_author_named_by_a_commit_on_main_never_signs() {
    let named = |repo: &Path| {
        squash(repo);
        edit(repo, PROOFS, |t| format!("/- a note -/\n{t}"));
        commit_all(repo, "session_c");
        git(repo, &["update-ref", MAIN, "HEAD"]);
    };
    let signs = |repo: &Path| {
        named(repo);
        sign_as(repo, "session_c", "session_c");
    };
    assert_void(
        signs,
        &format!("the signature of session_c is void: {WROTE}"),
    );
    // Others may, and the record takes the name up.
    let (right, text) = state(named);
    assert!(right, "{text}");
    let repo = super::signatures::signed_fixture();
    named(&repo);
    record(&repo);
    let text = fs::read_to_string(repo.join(AUTHORS)).expect("read the record");
    let proof = text.lines().find(|l| l.starts_with(PROOFS));
    assert!(proof.is_some_and(|l| l.contains("session_c")), "{text}");
}

/// Nobody can show that a signer did not write a file whose author no commit names.
#[test]
fn a_file_that_nobody_is_known_to_have_written_holds_up_no_signature() {
    let unnamed = |repo: &Path| {
        fs::remove_dir_all(repo.join(".git")).expect("drop the history");
        git(repo, &["init", "-q"]);
        git(repo, &["add", "-A"]);
        git(repo, &["commit", "-qm", "All of it"]);
        git(repo, &["update-ref", MAIN, "HEAD"]);
        record(repo);
        git(repo, &["add", "-A"]);
        git(repo, &["commit", "-qm", "Nobody"]);
        git(repo, &["update-ref", MAIN, "HEAD"]);
    };
    assert_all_void(unnamed, "nobody knows who wrote");
    let repo = super::signatures::signed_fixture();
    unnamed(&repo);
    let (right, text) = check(&repo);
    assert!(right, "{text}");
    assert!(
        text.contains(&format!("nobody knows who wrote {PROOFS}")),
        "{text}"
    );
    // A later author does not make the earlier ones known.
    assert_all_void(
        |repo| {
            unnamed(repo);
            edit(repo, PROOFS, |t| format!("/- a note -/\n{t}"));
            commit_all(repo, "session_d");
            record(repo);
        },
        "nobody knows who wrote",
    );
}

#[test]
fn a_change_that_a_squash_would_lose_an_author_of_fails() {
    let repo = super::signatures::signed_fixture();
    squash(&repo);
    let (right, text) = check(&repo);
    assert!(right, "{text}");
    assert!(text.contains("loses no author"), "{text}");
    edit(&repo, PROOFS, |t| format!("/- a note -/\n{t}"));
    commit_all(&repo, "session_d");
    let (right, text) = check(&repo);
    assert!(!right, "{text}");
    assert!(
        text.contains(&format!("session_d wrote on {PROOFS}")),
        "{text}"
    );
    record(&repo);
    let (right, text) = check(&repo);
    assert!(right, "{text}");
    // The record only grows, also from the record of `main`.
    fs::remove_file(repo.join(AUTHORS)).expect("drop the record");
    let (right, text) = check(&repo);
    assert!(!right, "{text}");
    assert!(text.contains("does not say who wrote"), "{text}");
    record(&repo);
    let text = fs::read_to_string(repo.join(AUTHORS)).expect("read the record");
    let proof = text.lines().find(|l| l.starts_with(PROOFS));
    assert!(
        proof.is_some_and(|l| l.ends_with("| session_author, session_d")),
        "{text}"
    );
    edit(&repo, AUTHORS, |t| t.replace("session_d", "Claude"));
    let (right, text) = check(&repo);
    assert!(!right, "{text}");
    assert!(text.contains("not `file | session, session`"), "{text}");
}

/// Without `main` nothing says which lines were checked before, so none is taken as checked.
#[test]
fn a_squash_that_is_not_known_as_main_holds_up_nothing() {
    assert_all_void(
        |repo| {
            squash(repo);
            git(repo, &["update-ref", "-d", MAIN]);
        },
        FORGED,
    );
}
