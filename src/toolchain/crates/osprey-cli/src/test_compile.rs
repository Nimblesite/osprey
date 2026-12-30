//! When one suite of an `osprey test` run has an error, no suite runs.
//! Implements [TESTING-RED-STOPS] (docs/specs/tooling/TestRunner.md).

use crate::test_cmd::SuiteOutput;
use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;

/// Report each suite that has an error, and say whether there was one. An error that several
/// suites share, such as one in their project, is printed once.
pub(crate) fn refused(files: &[PathBuf], mut checked: Vec<SuiteOutput>) -> bool {
    checked.retain(|output| !output.passed);
    if checked.is_empty() {
        return false;
    }
    checked.sort_by_key(|output| output.index);
    report(files, &checked).unwrap_or_default();
    outln!("# suites: 0 passed, {} failed", checked.len());
    true
}

fn report(files: &[PathBuf], checked: &[SuiteOutput]) -> std::io::Result<()> {
    let mut printed = HashSet::new();
    let mut stderr = std::io::stderr().lock();
    for output in checked {
        if let Some(file) = files.get(output.index) {
            outln!("# file: {}", file.display());
        }
        if printed.insert(&output.stderr) {
            stderr.write_all(&output.stderr)?;
        }
    }
    let count = checked.len();
    writeln!(
        stderr,
        "osprey test: {count} of {} suites have errors, so no test ran. Fix the errors first.",
        files.len()
    )
}
