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
    "rebuilt",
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

/// `source` under the fixtures, built for ARC with every warning an error.
fn built(source: &str) -> PathBuf {
    let row = source.replace(['/', '.'], "_");
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("reuse_{row}"));
    let build = launcher::osprey()
        .arg(fixtures().join(source))
        .args(["--memory=arc", "--warnings-as-errors", "--compile", "-o"])
        .arg(&out)
        .output();
    let ok = build.as_ref().is_ok_and(|done| done.status.success());
    assert!(ok, "{source} does not build under ARC: {build:?}");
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
    let program = built(&format!("{row}.osp"));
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

/// [MEM-REUSE-VARIANT] A record built again from the old one's fields is an
/// update of it, unless a new pointer field is read out of the old record.
#[test]
fn a_record_built_again_asks_for_no_more_blocks_than_recorded() {
    check("rebuilt");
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

/// What a program without variants prints and reports. Freed blocks are
/// scribbled, so a read of a released value shows.
fn scribbled(source: &str) -> (String, String) {
    let done = Command::new(built(source))
        .env("OSPREY_ARC_DEBUG", "1")
        .env("OSPREY_SCRIBBLE_FREES", "1")
        .output();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).replace("\r\n", "\n");
    let (ended_well, stdout, stderr) = done.map_or_else(
        |error| (false, String::new(), format!("{source}: {error}")),
        |done| {
            (
                done.status.success(),
                text(&done.stdout),
                text(&done.stderr),
            )
        },
    );
    assert!(ended_well, "{stderr}");
    assert!(stderr.contains("exit: 0 live objects, "), "{stderr}");
    (stdout, stderr)
}

/// [MEM-REUSE-WHEN] [MEM-REUSE-SAFETY] A function that stores its parameter on
/// one path owns it on every path: the path that does not store it releases
/// it, and a caller that still names the value keeps a reference of its own.
#[test]
fn a_parameter_stored_on_one_path_is_released_on_the_other() {
    let (stdout, stderr) = scribbled("moved_on_one_path.osp");
    // Lengths: the unstored list's box, the stored one's, the named one's box,
    // and the named list itself, read after the call that stored it.
    assert_eq!(stdout, "0 1 1 1\n");
    assert_eq!(reported(&stderr, "reused="), Some(0), "{stderr}");
}

/// [MEM-REUSE-WHEN] [MEM-REUSE-SAFETY] A field read in a `match` subject is
/// still in use when the same subject hands its record over, so the record is
/// not rewritten under it: as an argument, an operand, on one path of a nested
/// `match`, through an inlined closure, and from a parameter or a `let`. Nor
/// when both are values of one constructor, update or named call, which run in
/// the order declared and not in the order written.
#[test]
fn a_field_read_before_its_record_is_handed_over_keeps_its_value() {
    let (stdout, _) = scribbled("read_in_the_subject.osp");
    assert_eq!(
        stdout,
        "kept kept kept kept\nkept kept kept kept kept\nkept kept then|text 5|tag 5\n\
         new 5 kept new 5 kept new 5 kept new 5 kept new 5 unread\n"
    );
}

/// The record row in each other flavor: `(file, blocks of named, of shared)`
/// over 200 steps. ML's curried step keeps the record in a closure while it
/// updates it, and Python's unannotated step is inlined where the record is
/// only lent. Neither is reused yet: those figures are losses to remove, never
/// to raise. Dart builds a new object from the old one's fields, which is an
/// update of it [MEM-REUSE-VARIANT].
const TWINS: [(&str, i64, i64); 4] = [
    ("flavors/record.ospml", 400, 600),
    ("flavors/record.py", 200, 200),
    ("flavors/record.ts", 0, 200),
    ("flavors/record.dart", 0, 200),
];

/// The blocks `variant` of a twin asks for over 200 steps, after its answers
/// at every edge and at both lengths matched and nothing was left live.
fn twin_blocks(program: &Path, case: &Case) -> Result<i64, String> {
    let edge = EDGES
        .iter()
        .find_map(|steps| run(program, case, *steps).err());
    edge.map_or(Ok(()), Err)?;
    Ok(run(program, case, MANY)?.0 - run(program, case, FEW)?.0)
}

/// [MEM-REUSE-RECORD] [FLAVOR-IR-EQUIV] A record update reuses the block in
/// every flavor that can write one, and the shared twin copies in all of them.
#[test]
fn a_record_update_in_each_flavor_asks_for_its_recorded_blocks() {
    let faults: Vec<String> = TWINS
        .iter()
        .flat_map(|(source, named, shared)| {
            let program = built(source);
            let rows: [(Case, i64); 2] = [
                ((source, "named", |n| format!("{n} 7")), *named),
                ((source, "shared", |n| (2 * n).to_string()), *shared),
            ];
            rows.map(|(case, recorded)| match twin_blocks(&program, &case) {
                Ok(blocks) if blocks == recorded => None,
                Ok(blocks) => Some(format!(
                    "{source} {}: {blocks}, recorded {recorded}",
                    case.1
                )),
                Err(wrong) => Some(wrong),
            })
        })
        .flatten()
        .collect();
    assert!(faults.is_empty(), "\n{}", faults.join("\n"));
}
