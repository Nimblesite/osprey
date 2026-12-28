// 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
// THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
// AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
// NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE.
//! Fixture repositories and binary runners shared by the proof coverage tests.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "fixture and report shape failures must fail the test immediately"
)]

use osprey_proof_coverage::signatures::Signed;
use osprey_proof_coverage::{answers, assumptions, gates, manifest};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A fresh directory under the system temp dir holding `files`.
pub(crate) fn fixture(files: &[(&str, &str)]) -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("proof-coverage-{}-{n}", std::process::id()));
    let _gone = std::fs::remove_dir_all(&root);
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().expect("fixture file has a parent"))
            .expect("create fixture dir");
        std::fs::write(&file, text).expect("write fixture file");
    }
    root
}

/// Runs one of the crate's binaries in `dir`.
pub(crate) fn run(binary: &str, dir: &Path, args: &[&str]) -> Output {
    Command::new(binary)
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run binary")
}

/// The binary's stdout as JSON, asserting it exited 0.
pub(crate) fn json(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("stdout is JSON")
}

/// `(name, lines, proofs)` for every function of a report.
pub(crate) fn functions(report: &Value) -> Vec<(String, u64, Vec<String>)> {
    field(report, "functions")
        .as_array()
        .expect("functions")
        .iter()
        .map(|f| {
            let proofs = field(f, "proofs")
                .as_array()
                .expect("proofs")
                .iter()
                .map(|p| p.as_str().expect("gate").to_owned())
                .collect();
            (
                field(f, "name").as_str().expect("name").to_owned(),
                field(f, "lines").as_u64().expect("lines"),
                proofs,
            )
        })
        .collect()
}

/// The function called `name` in `report`.
pub(crate) fn function(report: &Value, name: &str) -> (u64, Vec<String>) {
    functions(report)
        .into_iter()
        .find(|(n, _, _)| n == name)
        .map_or_else(
            || panic!("no function {name} in {report}"),
            |(_, lines, proofs)| (lines, proofs),
        )
}

/// `value[key]`, or `null` when it is absent.
pub(crate) fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&Value::Null)
}

/// The `proof-coverage` binary.
pub(crate) const MEASURE: &str = env!("CARGO_BIN_EXE_proof-coverage");
/// The `proof-coverage-sum` binary.
pub(crate) const SUM: &str = env!("CARGO_BIN_EXE_proof-coverage-sum");

/// Every function a gate proved only for inputs somebody picked, with its gates.
pub(crate) fn picked(report: &Value) -> Vec<(String, Vec<String>)> {
    field(report, "functions")
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f.get("picked").is_some())
        .map(|f| {
            let gates = field(f, "picked").as_array().into_iter().flatten();
            (
                field(f, "name").as_str().unwrap_or_default().to_owned(),
                gates
                    .filter_map(|g| g.as_str().map(str::to_owned))
                    .collect(),
            )
        })
        .collect()
}

/// The run that a fixture's evidence is from.
pub(crate) const RUN: &str = "tree 1";

/// Everything this run found out, and two agents' signatures under each theorem
/// that passes the tool.
pub(crate) fn sign(repo: &Path, run: &str) {
    found_out(repo, run);
    countersign(repo, &["session_a", "session_b"]);
    found_out(repo, run);
}

pub(crate) const SIGNATURES: &str = "scripts/proof/proof-guard/signatures.txt";
pub(crate) const APPLIED: &str = "target/proof/breaks/signed.txt";

/// A line for each theorem that the guard answered for, whether it passes or not.
fn to_sign(repo: &Path) -> Result<Vec<String>, String> {
    let gates = if repo.join(gates::TABLE).is_file() {
        gates::load(repo)?
    } else {
        Vec::new()
    };
    let mut lines = Vec::new();
    for entry in manifest::load(repo)? {
        let file = entry.path.rsplit('/').next().unwrap_or_default();
        let module = file.trim_end_matches(".lean");
        let Ok(theorems) = answers::about(repo, module) else {
            continue;
        };
        let Ok(signed) = Signed::of(repo, &entry, &gates) else {
            continue;
        };
        for theorem in theorems {
            let (proof, code) = (&signed.proof_hash, &signed.code_hash);
            let named = assumptions::backings(repo, module, &theorem)?;
            let named: Vec<String> = named.into_iter().collect();
            let given = if named.is_empty() {
                "none".to_owned()
            } else {
                named.join(", ")
            };
            lines.push(format!("{}#{theorem} | f | SIGNER | {proof} | {code} | scripts/proof/proof-guard/signed-breaks/SIGNER.patch | 23456 | lazy: scripts/proof/proof-guard/signed-breaks/SIGNER-lazy.patch 77 | given: {given} | proves: SIGNER read that the shipped code gives the right answer | valid: SIGNER broke that code and this theorem became false", entry.path));
        }
    }
    Ok(lines)
}

pub(crate) fn git(repo: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(repo)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Commits everything as the session `session_author`, then has each of `signers`
/// sign every theorem that passes, with a break of its own that this run applied.
pub(crate) fn countersign(repo: &Path, signers: &[&str]) {
    let file = repo.join(SIGNATURES);
    let _none = std::fs::remove_file(&file);
    let _none = std::fs::remove_file(repo.join(APPLIED));
    let _none = std::fs::remove_dir_all(repo.join(".git"));
    git(repo, &["init", "-q"]);
    git(repo, &["add", "-A"]);
    git(
        repo,
        &[
            "commit",
            "-qm",
            "All\n\nClaude-Session: https://claude.ai/code/session_author",
        ],
    );
    let blank = to_sign(repo).unwrap_or_default();
    if blank.is_empty() {
        return;
    }
    let (mut text, mut applied) = (String::new(), String::new());
    for signer in signers {
        for line in &blank {
            let theorem = line.split(" | ").next().unwrap_or_default();
            text = format!("{text}{}\n", line.replace("SIGNER", signer));
            applied = format!("{applied}{theorem}\t{signer}\tfalse\tcode broken by {signer}\t\tlazy code by {signer}\n");
        }
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("create the folder");
        std::fs::write(&file, &text).expect("write the signatures");
        git(repo, &["add", SIGNATURES]);
        git(
            repo,
            &[
                "commit",
                "-qm",
                &format!("Sign\n\nClaude-Session: https://claude.ai/code/{signer}"),
            ],
        );
    }
    std::fs::create_dir_all(repo.join("target/proof/breaks")).expect("create the folder");
    std::fs::write(repo.join(APPLIED), applied).expect("write what the breaks did");
}

/// Signs every file under `target/proof` as `run` found it out, and nothing else.
pub(crate) fn found_out(repo: &Path, run: &str) {
    let root = repo.join("target/proof");
    let _none = std::fs::remove_dir_all(root.join("signed"));
    std::fs::create_dir_all(root.join("signed")).expect("create the signatures");
    std::fs::write(root.join("run"), format!("{RUN}\n")).expect("name the run");
    let mut open = vec![root.clone()];
    let mut lines = String::new();
    while let Some(dir) = open.pop() {
        for entry in std::fs::read_dir(&dir).expect("list evidence").flatten() {
            let path = entry.path();
            if path.is_dir() {
                open.push(path);
                continue;
            }
            let shown = path
                .strip_prefix(repo)
                .expect("evidence is in the repository");
            let hash = Command::new("git")
                .args(["hash-object", "--no-filters"])
                .arg(&path)
                .output()
                .expect("git hashes a file");
            let hash = String::from_utf8_lossy(&hash.stdout).trim().to_owned();
            lines = format!("{lines}{run}\t{hash}\t{}\n", shown.display());
        }
    }
    std::fs::write(root.join("signed/all.txt"), lines).expect("write the signatures");
}

/// The answers when each break of each definition makes its theorem false.
pub(crate) fn noticed(definitions: &[(&str, &str)]) -> String {
    let breaks = [
        "everywhere",
        "at-5",
        "at-23456",
        "at-1",
        "always-0",
        "always-true",
        "always-false",
        "same-as-a",
        "same-as-0",
        "same-as-2",
        "always-2147483647",
        "ignores-a-0",
        "ignores-a-2147483647",
        "ignores-a-true",
        "ignores-a-false",
        "ignores-b-true",
        "ignores-b-false",
        "ignores-0-0",
        "ignores-0-2147483647",
    ];
    definitions
        .iter()
        .flat_map(|(definition, theorem)| {
            breaks.map(|how| {
                format!("{definition}\t{how}\tfalse\t{theorem}\t{theorem} says something\n")
            })
        })
        .collect()
}
