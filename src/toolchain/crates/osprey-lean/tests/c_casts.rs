//! [MATH-CODE-C]: C leaves it to the compiler what a cast to `int64_t` makes of a number above the largest one. Every
//! compiler here wraps, so no answer shows such a cast; the generated text has to.
#![expect(clippy::expect_used, reason = "a failed step is the test failure")]

use osprey_lean::{CStyle, Lean};
use std::path::{Path, PathBuf};

/// The only casts to `int64_t` that may ship: each looks first, so the number it casts is never above the largest one.
const DEFINED_CASTS: [&str; 2] = [
    "return (a >> 63) == 0 ? (int64_t)a : -(int64_t)(~a) - 1;",
    "return -(int64_t)(~(uint64_t)a >> (b & 63)) - 1;",
];

/// Every Lean source the runtime's C is written from, and the one that uses every operator.
fn sources() -> Vec<PathBuf> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let runtime = std::fs::read_dir(here.join("../../compiler/runtime")).expect("the runtime");
    let mut sources: Vec<PathBuf> = runtime
        .map(|entry| entry.expect("a file").path())
        .filter(|path| path.extension() == Some("lean".as_ref()))
        .collect();
    assert!(!sources.is_empty(), "the runtime has Lean sources");
    sources.push(here.join("tests/c_cases.lean"));
    sources
}

fn c_of(source: &Path) -> String {
    let text = std::fs::read_to_string(source).expect("a Lean source");
    let lean = Lean::read(source, &text).expect("the fragment");
    let style = CStyle {
        prefix: "t_",
        qualifier: "static",
    };
    lean.c(style).expect("the C target takes it")
}

#[test]
fn a_number_is_cast_to_signed_only_where_c_defines_the_answer() {
    let mut met = std::collections::BTreeSet::new();
    for source in sources() {
        for line in c_of(&source).lines() {
            let line = line.trim();
            if line.contains("(int64_t)") {
                assert!(
                    DEFINED_CASTS.contains(&line),
                    "{}: {line}",
                    source.display()
                );
                let _ = met.insert(line.to_owned());
            }
        }
    }
    assert_eq!(met.len(), DEFINED_CASTS.len(), "both are used: {met:?}");
}
