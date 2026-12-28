// 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
// THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
// AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
// NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE.
//! [PROOF-GUARD-SIGNED] [PROOF-COVERAGE-MEASURED] The commands that a signer and a complete run use, and what they say when
//! something is wrong.

use super::common::{
    field, fixture, found_out, function, git, json, run, MEASURE, RUN, SIGNATURES,
};
use super::signatures::{edit, signed_fixture};
use std::path::Path;

const CRATE: &str = "src/toolchain/crates/demo";
const RUNTIME: &str = "src/toolchain/compiler/runtime";
/// The compiler's own source of LLVM IR.
const SUM: &str =
    include_str!("../../../../../crates/osprey-codegen/src/arithmetic/checked_math.lean");
const WORDS: &str = "namespace demo.Words
/-- One more. -/
def nextWord (a : Int64) : Int64 := a + 1
def idleWord (a : Int64) : Int64 := a
end demo.Words
";
const SHOUT: &str = "namespace demo.Shout
def loudly (word : String) : String := word ++ \"!\"
end demo.Shout
";
const RULES: &str = "namespace demo.Rules
def capped (a : Int64) : Int64 := if a < 9 then a else 9
def spare (a : Int64) : Int64 := a
end demo.Rules
";
const LIB: &str = "pub fn all(a: i64) -> i64 {
    let _ir = checked_math::ADD_SIGNED;
    let _text = shout::loudly(\"a\");
    words::next_word(a)
}
struct S;
#[cfg(test)]
impl S {
    fn tests_only() -> i64 { words::idle_word(1) }
}
impl S {
    #[test]
    fn a_test() { let _ir = checked_math::SUB_SIGNED; }
}
";

/// What the command says, on both streams, and whether it succeeds.
fn said(repo: &Path, args: &[&str]) -> (bool, String) {
    let output = run(MEASURE, repo, args);
    let text = [output.stdout, output.stderr].concat();
    (
        output.status.success(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

fn built() -> std::path::PathBuf {
    let of = |folder: &str, name: &str| format!("{folder}/{name}.lean | source | {folder} |\n");
    let manifest = of(&format!("{CRATE}/src"), "checked_math")
        + &of(&format!("{CRATE}/src"), "words")
        + &of(&format!("{CRATE}/src"), "shout")
        + &of(RUNTIME, "rules");
    fixture(&[
        ("scripts/proof/compiled-proofs.txt", ""),
        ("scripts/proof/proof-guard/manifest.txt", &manifest),
        ("target/proof/run", "run 7\n"),
        (
            "src/toolchain/Cargo.toml",
            "[workspace]\nmembers = [\"crates/demo\"]\n",
        ),
        (
            &format!("{CRATE}/Cargo.toml"),
            "[package]\nname = \"demo\"\n",
        ),
        (&format!("{CRATE}/src/lib.rs"), LIB),
        (&format!("{CRATE}/src/checked_math.lean"), SUM),
        (&format!("{CRATE}/src/words.lean"), WORDS),
        (&format!("{CRATE}/src/shout.lean"), SHOUT),
        (&format!("{RUNTIME}/rules.lean"), RULES),
        (
            &format!("{RUNTIME}/core.c"),
            "long limit(long a) {\n  return demo_rules_capped(a);\n}\n",
        ),
        (
            "src/osprey/packages/tiny/src/tiny.ospml",
            "module Tiny\n    one = 1\n",
        ),
        (
            "src/toolchain/vscode-extension/client/src/a.ts",
            "export {};\n",
        ),
        ("out/old.json", "from an earlier run"),
    ])
}

/// Whether a caller runs `name`, which a build writes from Lean.
fn runs(report: &serde_json::Value, name: &str) -> bool {
    let all = field(report, "functions").as_array().into_iter().flatten();
    all.filter(|f| field(f, "name") == name)
        .any(|f| field(f, "runs") == true)
}

#[test]
fn everything_that_a_build_writes_from_lean_is_measured() {
    let repo = built();
    let (right, text) = said(&repo, &["generated", "out"]);
    assert!(right, "{text}");
    let mut files: Vec<&str> = text.lines().filter_map(|l| l.rsplit('/').next()).collect();
    files.sort_unstable();
    assert_eq!(
        files,
        [
            "demo.json",
            "src_osprey_packages_tiny.json",
            "src_toolchain_compiler_runtime.json",
            "vscode-extension.json"
        ]
    );
    assert!(!repo.join("out/old.json").exists(), "old reports are gone");
    let report = |name: &str| -> serde_json::Value {
        let text = std::fs::read(repo.join("out").join(name)).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    };
    let of_crate = report("demo.json");
    assert_eq!(field(&of_crate, "run"), "run 7");
    // The IR of a sum, the Rust over numbers and the Rust over texts are all there.
    for (name, called) in [
        ("ADD_SIGNED", true),
        ("SUB_SIGNED", false),
        ("next_word", true),
        ("idle_word", false),
        ("loudly", true),
    ] {
        assert!(function(&of_crate, name).0 > 0, "{name} has lines");
        assert_eq!(runs(&of_crate, name), called, "{name}");
    }
    let of_runtime = report("src_toolchain_compiler_runtime.json");
    assert!(function(&of_runtime, "limit").0 > 0);
    assert!(runs(&of_runtime, "capped"), "{of_runtime}");
    assert!(!runs(&of_runtime, "spare"), "{of_runtime}");
}

#[test]
fn a_source_that_no_build_can_write_is_an_error() {
    let repo = built();
    let file = format!("{CRATE}/src/shout.lean");
    edit(&repo, &file, |t| t.replace("word ++ \"!\"", "word.reverse"));
    let (right, text) = said(&repo, &["generated", "out"]);
    assert!(!right, "{text}");
    assert!(text.contains("shout.lean"), "{text}");
    assert!(text.contains("over trees"), "{text}");
}

#[test]
fn a_signer_learns_what_a_complete_run_would_say() {
    let repo = signed_fixture();
    let (right, text) = said(&repo, &["check-signatures", SIGNATURES]);
    assert!(right, "{text}");
    assert_eq!(text.matches("ok add_ok").count(), 2, "{text}");
    assert!(!text.contains("REJECTED"), "{text}");
    // The runtime gate's proof says something else now.
    edit(
        &repo,
        "src/toolchain/benchmarks/proof/tools/RuntimeProofs.lean",
        |t| t.replace("n + 1", "1 + n"),
    );
    found_out(&repo, RUN);
    let (right, text) = said(&repo, &["check-signatures", SIGNATURES]);
    assert!(!right, "{text}");
    for signer in ["session_a", "session_b"] {
        let line = format!("REJECTED add_ok by {signer}: the proof has changed since");
        assert!(text.contains(&line), "{line} in {text}");
    }
}

#[test]
fn a_signer_gets_a_line_to_complete_for_each_theorem_that_passes() {
    let repo = signed_fixture();
    let (right, text) = said(&repo, &["to-sign"]);
    assert!(right, "{text}");
    let line = "RuntimeProofs.lean#add_ok | EmittedRuntime.add | session_ | ";
    assert_eq!(text.matches(line).count(), 1, "{text}");
    assert!(!text.contains("model_only"), "{text}");
}

#[test]
fn hashes_follow_the_code_and_not_its_comments() {
    let repo = built();
    let proof = "src/toolchain/benchmarks/proof/tools/WordsProofs.lean";
    let source = format!("{CRATE}/src/words.lean");
    let answers = "target/proof/answers/WordsProofs.answer";
    let made = [
        (proof, "import words\ntheorem more : True := trivial\n"),
        (answers, "claim\tmore\tit is one more\tnextWord\n"),
    ];
    for (file, text) in made {
        let file = repo.join(file);
        assert!(std::fs::create_dir_all(file.parent().unwrap_or(&repo)).is_ok());
        assert!(std::fs::write(file, text).is_ok());
    }
    edit(&repo, "scripts/proof/proof-guard/manifest.txt", |t| {
        format!("{t}{proof} | proof | {source} | _test\n")
    });
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "All"]);
    found_out(&repo, RUN);
    let hashes = || -> Vec<Vec<String>> {
        let (right, text) = said(&repo, &["hashes"]);
        assert!(right, "{text}");
        let rows = text.lines().map(|l| l.split(" | ").map(str::to_owned));
        rows.map(Iterator::collect).collect()
    };
    let first = hashes();
    let names: Vec<&str> = first
        .iter()
        .filter_map(|r| r.first())
        .map(String::as_str)
        .collect();
    assert_eq!(names, [proof.to_owned(), format!("{proof}#more")]);
    assert!(
        first
            .iter()
            .flat_map(|r| r.iter().skip(2))
            .all(|h| h.len() == 40),
        "{first:?}"
    );
    let code = |repo: &Path| said(repo, &["code-hash", &source]);
    let before = code(&repo);
    edit(&repo, &source, |t| t.replace("One more", "Another"));
    assert_eq!(hashes(), first, "a comment is no code");
    assert_eq!(code(&repo), before);
    edit(&repo, &source, |t| t.replace("a + 1", "a + 2"));
    assert_ne!(hashes(), first);
    assert_ne!(code(&repo), before);
}

#[test]
fn a_wrong_command_says_how_it_is_used() {
    let repo = signed_fixture();
    for args in [
        &["kinds", "--all"][..],
        &["nothing"],
        &["repo", "--out", "out"],
        &["break-ir", "no-gate", "out"],
        &["apply-break", "a.lean", "a.patch", "a.b"],
        &["--repo", "missing", "kinds"],
    ] {
        let (right, text) = said(&repo, args);
        assert!(!right, "{args:?}: {text}");
        assert!(
            ["proof-coverage", "missing", "no gate no-gate", "a.lean"]
                .iter()
                .any(|word| text.contains(word)),
            "{args:?}: {text}"
        );
    }
}

#[test]
fn compiled_code_is_broken_into_files() {
    let repo = signed_fixture();
    let (right, text) = said(&repo, &["break-ir", "runtime-gate", "broken"]);
    assert!(right, "{text}");
    let mut open = vec![repo.join("broken")];
    let mut all = String::new();
    while let Some(dir) = open.pop() {
        for one in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if one.path().is_dir() {
                open.push(one.path());
            } else {
                all.push_str(&std::fs::read_to_string(one.path()).unwrap_or_default());
            }
        }
    }
    assert!(all.contains("@add("), "{text}: {all}");
    assert!(json(&run(MEASURE, &repo, &["c", RUNTIME])).is_object());
}
