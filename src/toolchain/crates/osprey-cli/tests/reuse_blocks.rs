//! [MEM-REUSE-CHECK] The blocks each row of [MEM-REUSE-SHAPES] asks for, counted.
//!
//! Each program under `fixtures/reuse` runs one variant for 100 and for 300
//! steps under ARC. The difference in `requested` blocks, and in peak live
//! bytes, is compared with `fixtures/reuse/blocks.txt`. A figure above the
//! recorded one is a lost reuse; one below it must be recorded, so the file
//! only goes down. Output, timing and leak checks cannot see a missing reuse.

#[path = "reuse_blocks/expected.rs"]
mod expected;
#[path = "common/launcher.rs"]
mod launcher;

use expected::{Case, CASES};
use std::path::{Path, PathBuf};
use std::process::Command;

const FEW: i64 = 100;
const MANY: i64 = 300;
/// Step counts run for their answer and for nothing left live: no step, one
/// step (the first update of a value the program's top level still owns) and two.
const EDGES: [i64; 3] = [0, 1, 2];
const ROWS: &[&str] = &[
    "record",
    "variant",
    "recursive",
    "nested",
    "field",
    "result",
    "list",
    "map",
];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reuse")
}

/// The recorded `(blocks, peak growth)` of `row variant`, both over 200 steps.
fn recorded(row: &str, variant: &str) -> Option<(i64, i64)> {
    let text = std::fs::read_to_string(fixtures().join("blocks.txt")).unwrap_or_default();
    text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next() == Some(row) && words.next() == Some(variant)).then(|| {
            let mut figure = || words.next().and_then(|word| word.parse().ok());
            Some((figure()?, figure()?))
        })?
    })
}

fn built(row: &str) -> PathBuf {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("reuse_{row}"));
    let build = launcher::osprey()
        .arg(fixtures().join(format!("{row}.osp")))
        .args(["--memory=arc", "--warnings-as-errors", "--compile", "-o"])
        .arg(&out)
        .output();
    let ok = build.as_ref().is_ok_and(|done| done.status.success());
    assert!(ok, "{row} does not build under ARC: {build:?}");
    out
}

/// `figure` of the exit report, such as `requested=` or `peak_live_bytes=`.
fn reported(stderr: &str, figure: &str) -> Option<i64> {
    let (_, rest) = stderr.split_once(figure)?;
    rest.split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

/// One run: its answer, the blocks it asked for and its peak live bytes.
fn run(program: &Path, case: &Case, steps: i64) -> Result<(i64, i64), String> {
    let (row, variant, answer) = case;
    let done = Command::new(program)
        .args([*variant, &steps.to_string()])
        .env("OSPREY_ARC_DEBUG", "1")
        .output()
        .map_err(|error| format!("{row} {variant}: {error}"))?;
    let stdout = String::from_utf8_lossy(&done.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&done.stderr);
    let wanted = format!("{}\n", answer(steps));
    if !done.status.success() || stdout != wanted {
        return Err(format!(
            "{row} {variant} {steps}: printed {stdout:?}, expected {wanted:?}: {stderr}"
        ));
    }
    if !stderr.contains("[osp-arc] exit: 0 live objects, ") {
        return Err(format!(
            "{row} {variant} {steps}: blocks left live: {stderr}"
        ));
    }
    reported(&stderr, "requested=")
        .zip(reported(&stderr, "peak_live_bytes="))
        .ok_or_else(|| format!("{row} {variant} {steps}: no block count: {stderr}"))
}

/// What is wrong with one variant, or nothing.
fn fault(program: &Path, case: &Case) -> Option<String> {
    let (row, variant, _) = case;
    if let Some(wrong) = EDGES
        .iter()
        .find_map(|steps| run(program, case, *steps).err())
    {
        return Some(wrong);
    }
    let measured = run(program, case, FEW).and_then(|few| Ok((few, run(program, case, MANY)?)));
    let ((few_blocks, few_peak), (many_blocks, many_peak)) = match measured {
        Ok(counts) => counts,
        Err(wrong) => return Some(wrong),
    };
    let now = (many_blocks - few_blocks, many_peak - few_peak);
    let line = format!("{row} {variant} {} {}", now.0, now.1);
    match recorded(row, variant) {
        None => Some(format!("not recorded, add: {line}")),
        Some(was) if now.0 > was.0 || now.1 > was.1 => Some(format!(
            "REUSE LOST: {} blocks and {} peak bytes recorded, now: {line}",
            was.0, was.1
        )),
        Some(was) if now != was => Some(format!("fewer than recorded, record: {line}")),
        Some(_) => None,
    }
}

fn check(row: &str) {
    let program = built(row);
    let cases: Vec<&Case> = CASES.iter().filter(|case| case.0 == row).collect();
    assert!(cases.len() > 3, "{row}: variants and a shared twin");
    assert!(cases.iter().any(|case| case.1 == "shared"), "{row}: twin");
    let faults: Vec<String> = cases
        .iter()
        .filter_map(|case| fault(&program, case))
        .collect();
    assert!(faults.is_empty(), "\n{}", faults.join("\n"));
}

#[test]
fn a_record_update_asks_for_no_more_blocks_than_recorded() {
    check("record");
}

#[test]
fn a_rebuilt_union_value_asks_for_no_more_blocks_than_recorded() {
    check("variant");
}

#[test]
fn a_mapped_tree_asks_for_no_more_blocks_than_recorded() {
    check("recursive");
}

#[test]
fn a_record_in_a_record_asks_for_no_more_blocks_than_recorded() {
    check("nested");
}

#[test]
fn a_list_or_map_in_a_record_asks_for_no_more_blocks_than_recorded() {
    check("field");
}

#[test]
fn a_result_built_again_asks_for_no_more_blocks_than_recorded() {
    check("result");
}

#[test]
fn a_whole_list_builtin_asks_for_no_more_blocks_than_recorded() {
    check("list");
}

#[test]
fn a_map_change_asks_for_no_more_blocks_than_recorded() {
    check("map");
}

/// The recorded file names exactly the variants that run, so a row cannot be
/// dropped from the gate by deleting its line or its case.
#[test]
fn every_recorded_figure_has_a_variant_that_runs() {
    let text = std::fs::read_to_string(fixtures().join("blocks.txt")).unwrap_or_default();
    let lines: Vec<(&str, &str)> = text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            words.next().zip(words.next())
        })
        .collect();
    let cases: Vec<(&str, &str)> = CASES.iter().map(|case| (case.0, case.1)).collect();
    assert_eq!(lines, cases, "blocks.txt lists every case once, in order");
    for row in ROWS {
        assert!(cases.iter().any(|case| case.0 == *row), "{row} has cases");
    }
    assert!(cases.iter().all(|case| ROWS.contains(&case.0)));
}
