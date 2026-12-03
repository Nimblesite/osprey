//! Assertions and scratch paths shared by every crate's unit tests.
//!
//! Rendered output — LLVM IR, hover markdown, a docs page, an export document —
//! is checked the same way everywhere: does the text contain this, and not
//! that. Each crate used to spell that as one bare
//! `assert!(text.contains(needle))` per needle, which reports only `false` when
//! it trips, and the copies drifted apart on their failure messages while
//! asserting the same thing. Scratch directories went the same way: every unit
//! test that writes files spelled its own
//! `std::env::temp_dir().join(format!("…{}", std::process::id()))` and its own
//! stale-leftover removal, so the copies drifted on whether a failed run's
//! output survived into the next one. [`scratch_path`] names such a directory
//! and [`scratch_dir`] hands it over empty. Included by path rather than
//! published as a dev-dependency, so it stays one file with one set of
//! wordings.

use std::path::PathBuf;

/// Assert `text` holds every needle, naming the one that is missing and
/// printing the whole rendering.
pub(crate) fn shows(text: &str, needles: &[&str]) {
    contents(text, needles, &[]);
}

/// Assert both required and forbidden fragments, retaining the full rendering.
pub(crate) fn contents(text: &str, present: &[&str], absent: &[&str]) {
    for (needles, expected) in [(present, true), (absent, false)] {
        for needle in needles {
            assert_eq!(
                text.contains(needle),
                expected,
                "contains({needle:?}) must be {expected} in:\n{text}"
            );
        }
    }
}

#[test]
fn mixed_text_expectations_check_both_polarities() {
    contents("visible", &["visible"], &["hidden"]);
}

#[test]
#[should_panic(expected = "contains(\"missing\") must be true")]
fn a_missing_required_fragment_fails() {
    shows("visible", &["missing"]);
}

#[test]
#[should_panic(expected = "contains(\"visible\") must be false")]
fn a_present_forbidden_fragment_fails() {
    contents("visible", &[], &["visible"]);
}

/// A path under the system temp dir that only this process's tests share:
/// `osprey_<tag>_<pid>`. Nothing is created or removed: a directory several
/// parallel tests write into must survive each of their starts.
pub(crate) fn scratch_path(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("osprey_{tag}_{}", std::process::id()))
}

/// [`scratch_path`] as an empty directory: an earlier run's leftovers are
/// removed first, so a test never reads a stale artifact as its own.
pub(crate) fn scratch_dir(tag: &str) -> std::io::Result<PathBuf> {
    let dir = scratch_path(tag);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn a_scratch_dir_is_this_process_own_and_starts_empty() -> std::io::Result<()> {
    let dir = scratch_dir("testkit")?;
    assert_eq!(
        dir,
        std::env::temp_dir().join(format!("osprey_testkit_{}", std::process::id()))
    );
    std::fs::write(dir.join("leftover"), "an earlier run's output")?;
    assert_eq!(scratch_dir("testkit")?, dir);
    let leftovers = std::fs::read_dir(&dir)?.count();
    assert_eq!(
        leftovers, 0,
        "an earlier run's output survived into this one"
    );
    std::fs::remove_dir_all(&dir)
}
