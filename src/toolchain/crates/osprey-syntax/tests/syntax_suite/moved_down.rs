//! A file that starts further down has the same tree, with every position further down. Project assembly and the prelude
//! rely on it: `offset_program` moves the positions of a parsed file instead of parsing it again.

use crate::closing_runs::osprey_sources;
use osprey_ast::{span::offset_program, to_json::rendered, Program};
use osprey_syntax::{parse_program_with_flavor, Flavor};

/// Lines that no source has between two of its own positions by chance.
const DOWN: u32 = 1009;

fn moved(source: &str, flavor: Flavor) -> Program {
    let mut program = parse_program_with_flavor(source, flavor).program;
    offset_program(&mut program, DOWN);
    program
}

/// The same source with empty lines above it.
fn lower(source: &str, flavor: Flavor) -> Program {
    let above = "\n".repeat(usize::try_from(DOWN).unwrap_or_default());
    parse_program_with_flavor(&(above + source), flavor).program
}

fn differs(source: &str, flavor: Flavor) -> bool {
    rendered(&moved(source, flavor)) != rendered(&lower(source, flavor))
}

#[test]
fn positions_inside_record_patterns_and_field_rows_move_too() {
    let nested = "fn f(v: any) = match v {\n  { at: n: int, .. } => n\n  _ => 0\n}\n";
    assert!(
        !differs(nested, Flavor::Default),
        "a slot of a record pattern"
    );
    let row = "effect Log { write: fn(string) -> Unit }\ntype Job = { run: fn() -> int !Log }\n";
    assert!(!differs(row, Flavor::Default), "the effect row of a field");
}

#[test]
fn every_position_of_every_source_moves() {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../src/osprey/tests");
    let files = osprey_sources(&root);
    assert!(files.len() >= 400, "scanned {}", files.len());
    let left: Vec<_> = files
        .into_iter()
        .filter(|(path, flavor)| {
            std::fs::read_to_string(path).is_ok_and(|source| differs(&source, *flavor))
        })
        .map(|(path, _)| path)
        .collect();
    assert!(left.is_empty(), "positions stay behind in {left:#?}");
}
