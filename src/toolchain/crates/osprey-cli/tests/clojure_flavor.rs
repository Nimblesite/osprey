//! Clojure flavor programs compiled and run end to end under every memory mode
//! ([FLAVOR-CLOJURE-VERIFICATION]). Clojure 1.12.0 wrote every expected output.

#[path = "clojure_flavor/refusals.rs"]
mod refusals;
#[path = "common/runtime_output.rs"]
mod runtime_output;

use runtime_output::{assert_run, runtime_environment};
use std::hash::{Hash, Hasher};
use std::io::Result;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const EXAMPLES: &str = "../../../osprey/examples/clojure";
const TESTS: &str = "tests/clojure_flavor";
const MODES: [&str; 2] = ["gc", "arc"];

fn programs(directory: &str) -> Result<Vec<PathBuf>> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join(directory);
    let mut found: Vec<_> = std::fs::read_dir(&directory)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "clj"))
        .collect();
    found.sort();
    Ok(found)
}

fn compiles(path: &Path, arguments: &[&str], memory: &str) -> Result<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_osprey"));
    let _ = command.arg(path).args(arguments);
    runtime_environment(&mut command, memory);
    command.output()
}

/// The compiler's answer for `source`, written to a folder of its own.
fn writes(name: &str, source: &str, arguments: &[&str]) -> Result<Output> {
    let mut hasher = std::hash::DefaultHasher::new();
    (source, arguments).hash(&mut hasher);
    let folder = std::env::temp_dir().join(format!(
        "osprey_clojure_{}_{:x}",
        std::process::id(),
        hasher.finish()
    ));
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(format!("{name}.clj"));
    std::fs::write(&path, source)?;
    let output = compiles(&path, arguments, "gc")?;
    std::fs::remove_dir_all(&folder)?;
    Ok(output)
}

fn runs(name: &str, source: &str, memory: &str) -> Result<Output> {
    let memory = format!("--memory={memory}");
    writes(
        name,
        source,
        &["--run", "--quiet", "--no-warnings", &memory],
    )
}

fn assert_answers_as_clojure(path: &Path) -> Result<()> {
    let expected =
        std::fs::read_to_string(path.with_extension("expectedoutput"))?.replace("\r\n", "\n");
    for memory in MODES {
        let output = compiles(path, &["--run", &format!("--memory={memory}")], memory)?;
        assert_run(
            &output,
            &expected,
            &format!("{}/{memory}", path.display()),
            memory,
        );
    }
    Ok(())
}

/// The example programs a reader opens first, each a whole program.
#[test]
fn every_example_prints_what_clojure_prints() -> Result<()> {
    let examples = programs(EXAMPLES)?;
    let names: Vec<_> = examples
        .iter()
        .filter_map(|path| path.file_stem()?.to_str())
        .collect();
    assert_eq!(names, ["calc", "describe", "ledger", "life"]);
    for example in &examples {
        assert_answers_as_clojure(example)?;
    }
    Ok(())
}

/// About two hundred expressions, one line each, under the spec ID they check,
/// and a program that calls its own functions what Clojure calls its own.
#[test]
fn every_expression_answers_what_clojure_answers() -> Result<()> {
    let found = programs(TESTS)?;
    assert_eq!(found.len(), 2, "{found:?}");
    for program in &found {
        assert_answers_as_clojure(program)?;
    }
    Ok(())
}

/// Java answers half of an emoji, which no Osprey text can hold: asking for one
/// throws, and a sequence of characters keeps it whole [FLAVOR-CLOJURE-TEXT].
#[test]
fn half_of_a_character_is_refused_and_a_sequence_keeps_it_whole() -> Result<()> {
    let source = r#"(defn asked [f] (try (f) (catch UnsupportedOperationException e (ex-message e))))
(run! println (map asked [#(subs "a😀b" 2) #(subs "a😀b" 0 2) #(nth "a😀b" 1) #(nth "a😀b" 2) #(get "a😀b" 2 :other) #(nth "a😀b" 2 :other)]))
(prn [(count (seq "a😀b")) (vec "a😀b") (last "a😀") (map identity "😀é")])
"#;
    let refused = "Osprey's Clojure flavor cannot take half of a character\n".repeat(6);
    let expected = format!("{refused}[3 [\\a \\😀 \\b] \\😀 (\\😀 \\é)]\n");
    for memory in MODES {
        let output = runs(&format!("halves_{memory}"), source, memory)?;
        assert!(output.status.success(), "{memory}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            expected,
            "{memory}"
        );
    }
    Ok(())
}

/// CI fails on a warning, so the compiler's own code must not cause one in a
/// program that has none ([FLAVOR-CLOJURE-RUNTIME], [TYPE-WARNINGS-BUNDLED]).
#[test]
fn an_example_builds_without_a_warning() -> Result<()> {
    for example in [programs(EXAMPLES)?, programs(TESTS)?].concat() {
        let output = compiles(&example, &["--check", "--warnings-as-errors"], "gc")?;
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{}: {said}", example.display());
        assert!(!said.contains("warning"), "{}: {said}", example.display());
    }
    Ok(())
}
