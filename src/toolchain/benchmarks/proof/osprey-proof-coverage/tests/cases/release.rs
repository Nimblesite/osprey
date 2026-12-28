//! [PROOF-COVERAGE-RELEASE] A proof of runtime C counts only when what it is
//! about is what ships: the same IR under the release build's own commands, made
//! by the compiler that every release target is built with.
#![expect(
    clippy::expect_used,
    reason = "fixture setup and saved JSON shape failures must fail the test immediately"
)]

use super::common::{field, function, picked, run, SUM};
use super::repo::{saved_report, whole_repo, whole_repo_fixture};
use serde_json::Value;
use std::fs;
use std::path::Path;

/// A change of a repository that a test makes.
type Change<'a> = &'a dyn Fn(&Path);

const BUILDS: &str = "scripts/proof/release-builds.txt";
const SHIPPED: &str = "target/proof/release/core.ll";
const PROVED: &str = "target/proof/compiled/runtime-gate/shipped.ll";

fn edit(repo: &Path, file: &str, from: &str, to: &str) {
    let text = fs::read_to_string(repo.join(file)).expect("read the fixture");
    assert!(text.contains(from), "{file} holds {from}");
    fs::write(repo.join(file), text.replace(from, to)).expect("write the fixture");
}

/// The C report of a repository changed like this, and the printed scores.
fn after(change: impl Fn(&Path)) -> (Value, String) {
    let repo = whole_repo_fixture();
    change(&repo);
    let output = whole_repo(&repo);
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(0), "{errors}");
    let report = saved_report(&repo.join("reports"), "src_toolchain_compiler_runtime");
    let printed = run(SUM, &repo, &["reports"]);
    (
        report,
        String::from_utf8_lossy(&printed.stdout).into_owned(),
    )
}

fn assert_uncounted((report, printed): &(Value, String), why: &str) {
    assert_eq!(function(report, "add"), (3, Vec::new()), "{why}");
    assert_eq!(field(report, "verified_lines"), 0, "{why}");
    assert_eq!(
        field(report, "total_lines"),
        4,
        "it stays in the total: {why}"
    );
    assert_eq!(picked(report).len(), 0, "{why}");
    assert!(
        printed.contains("C RUNTIME, IR to Lean, for every input: 0 of 2 functions, 0.00%"),
        "{why}: {printed}"
    );
}

#[test]
fn a_proof_counts_when_every_release_target_ships_what_it_is_about() {
    let (report, printed) = after(|_| ());
    assert_eq!(
        function(&report, "add"),
        (3, vec!["runtime-gate".to_owned()])
    );
    for line in [
        "C RUNTIME, IR to Lean, for every input: 1 of 2 functions, 50.00%",
        "  on linux-x64: 1",
        "  on win32-x64: 1",
        "  if every target were built with the proven compiler: 1",
    ] {
        assert!(printed.contains(line), "{line} in {printed}");
    }
}

#[test]
fn a_proof_of_code_that_is_not_in_the_release_build_is_refused() {
    // `osp_list_flat_next_cap` as it stood: proved without the release flags,
    // under which its multiplication traps instead of wrapping.
    let trap = |repo: &Path| {
        edit(repo, SHIPPED, "add i32 %0, 1", "call i32 @checked(i32 %0)");
    };
    let inlined = |repo: &Path| edit(repo, SHIPPED, "@add(", "@add_and_more(");
    let flags = |repo: &Path| edit(repo, SHIPPED, "nounwind sspstrong", "nounwind");
    let callee = |repo: &Path| {
        for file in [SHIPPED, PROVED] {
            edit(repo, file, "add i32 %0, 1", "call i32 @unproved()");
        }
        edit(repo, SHIPPED, "ret i32 0", "ret i32 7");
    };
    let one_archive = |repo: &Path| {
        let text = fs::read_to_string(repo.join(SHIPPED)).expect("read the release IR");
        fs::create_dir_all(repo.join("target/proof/release/arc")).expect("create the folder");
        fs::write(
            repo.join("target/proof/release/arc/core.ll"),
            text.replace("add i32 %0, 1", "add i32 %0, 2"),
        )
        .expect("write the other archive's IR");
    };
    let cases: [(Change<'_>, &str); 5] = [
        (&trap, "the release flags change it"),
        (&inlined, "it is inlined away"),
        (&flags, "its attributes differ"),
        (&callee, "what it calls differs"),
        (&one_archive, "one of the archives holds another version"),
    ];
    for (change, why) in cases {
        let measured = after(change);
        assert_uncounted(&measured, why);
        let line = "  if every target were built with the proven compiler: 0";
        assert!(measured.1.contains(line), "{why}: {}", measured.1);
    }
}

#[test]
fn a_proof_about_a_compiler_that_a_target_is_not_built_with_is_refused() {
    let clang = "win32-x64 | x86_64-pc-linux-gnu | Demo clang version 21.1.0";
    for other in [
        "win32-x64 | x86_64-pc-linux-gnu | GCC: (Rev7) 16.2.0",
        "win32-x64 | x86_64-pc-linux-gnu | Demo clang version 21.1.1",
        "win32-x64 | x86_64-w64-windows-gnu | Demo clang version 21.1.0",
        "win32-x64 | x86_64-pc-linux-gnu | unknown: the archive does not say",
    ] {
        let measured = after(|repo| edit(repo, BUILDS, clang, other));
        assert_uncounted(&measured, other);
        for line in [
            "  on linux-x64: 1",
            "  on win32-x64: 0",
            "  if every target were built with the proven compiler: 1",
        ] {
            assert!(
                measured.1.contains(line),
                "{other}: {line} in {}",
                measured.1
            );
        }
    }
}

#[test]
fn a_proof_about_windows_code_adds_nothing_to_the_runtime() {
    // Even when that code is the same as here, letter for letter.
    let table = "scripts/proof/compiled-proofs.txt";
    let measured = after(|repo| edit(repo, table, "bin/core.o", "bin/core.o windows"));
    assert_uncounted(&measured, "it is about the code for Windows");
    let line = "  if every target were built with the proven compiler: 0";
    assert!(measured.1.contains(line), "{}", measured.1);
}

#[test]
fn what_cannot_be_confirmed_is_an_error_and_never_a_count() {
    let without = |file: &str, why: &str| {
        let repo = whole_repo_fixture();
        fs::remove_file(repo.join(file)).expect("remove the evidence");
        let output = whole_repo(&repo);
        assert_eq!(output.status.code(), Some(2), "{file}");
        let message = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(message.contains(why), "{why} in {message}");
    };
    without(
        SHIPPED,
        "no release IR of src/toolchain/compiler/runtime/core.c",
    );
    without(PROVED, PROVED);
    without(BUILDS, BUILDS);
    let repo = whole_repo_fixture();
    fs::write(repo.join(BUILDS), "# nobody\n").expect("write an empty list");
    let output = whole_repo(&repo);
    assert_eq!(
        output.status.code(),
        Some(2),
        "no target is not every target"
    );
}
