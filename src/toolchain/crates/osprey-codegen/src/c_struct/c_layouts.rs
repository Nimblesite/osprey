//! Every layout of `c_layouts.txt` is the one that the shipped `CStructLayout::of`
//! gives ([FFI-STRUCT-VALUE]). That the C compiler gives the same ones is checked
//! by `osprey-cli/tests/ffi_struct_abi.rs`, which can call it.

use super::{CLeaf, CStructLayout};
use osprey_syntax::{parse_program_with_flavor, Flavor};
use std::collections::BTreeSet;

/// One record per line: the bytes of a pointer, its fields, its size, its alignment,
/// and the offset and size of every number in it.
const CASES: &str = include_str!("c_layouts.txt");

/// The records that others hold.
const NESTED: &str = "type Pair = { a: int8, b: uint32 }\n\
                      type Deep = { a: int8, b: Pair, c: int }\n";

/// Every list of 1 or 2 fields over 10 types and of 3 over 7, at 2 pointer widths.
const RECORDS: usize = 10 + 10 * 10 + 7 * 7 * 7;

struct Case<'a> {
    pointer_bytes: u64,
    fields: &'a str,
    expected: (u64, u64, &'a str),
}

fn case(line: &str) -> Option<Case<'_>> {
    let mut words = line.split(' ');
    Some(Case {
        pointer_bytes: words.next()?.parse().ok()?,
        fields: words.next()?,
        expected: (
            words.next()?.parse().ok()?,
            words.next()?.parse().ok()?,
            words.next()?,
        ),
    })
}

fn record_name(fields: &str) -> String {
    format!("R_{}", fields.replace(',', "_"))
}

fn declaration(fields: &str) -> String {
    let listed: Vec<_> = fields
        .split(',')
        .enumerate()
        .map(|(at, ty)| format!("f{at}: {ty}"))
        .collect();
    format!(
        "type {} = {{ {} }}\n",
        record_name(fields),
        listed.join(", ")
    )
}

fn spelled(leaves: &[CLeaf]) -> String {
    let each: Vec<_> = leaves
        .iter()
        .map(|leaf| format!("{}:{}", leaf.offset, leaf.size))
        .collect();
    each.join(",")
}

#[test]
fn records_are_laid_out_as_the_table_says() -> Result<(), String> {
    let cases = CASES
        .lines()
        .map(|line| case(line).ok_or_else(|| format!("unreadable case: {line}")))
        .collect::<Result<Vec<_>, _>>()?;
    let records: BTreeSet<_> = cases.iter().map(|case| case.fields).collect();
    assert_eq!(
        (records.len(), cases.len()),
        (RECORDS, 2 * RECORDS),
        "the case file covers every record at both pointer widths"
    );
    let source = records.iter().map(|fields| declaration(fields));
    let source = format!("{NESTED}{}", source.collect::<String>());
    let parsed = parse_program_with_flavor(&source, Flavor::Default);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let types = osprey_types::infer_program(&parsed.program);
    for case in cases {
        let layout = CStructLayout::of(&types, &record_name(case.fields), case.pointer_bytes)
            .map_err(|err| err.to_string())?
            .ok_or_else(|| format!("missing record {}", case.fields))?;
        assert_eq!(
            (layout.total_size, layout.align, spelled(&layout.leaves)),
            (case.expected.0, case.expected.1, case.expected.2.to_owned()),
            "{{ {} }} with {}-byte pointers",
            case.fields,
            case.pointer_bytes
        );
    }
    Ok(())
}
