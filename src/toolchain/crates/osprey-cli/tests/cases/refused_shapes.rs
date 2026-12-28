//! Values a program builds itself, with each block they ask for refused in turn
//! [MEM-REFUSED-STOP]. The answers are worked out from the fixture by hand.
use super::refused_builtins::{refuse_subject, Case, Subject, World};
use super::refused_memory::BACKENDS;

const SHAPES: &[Case] = &[
    ("record", r#"é!["xé", "", "日"] 7 0.5 true"#, &["join"]),
    ("record of empty parts", "[]", &[]),
    (
        "record at the largest number",
        r#"!["x", "", "日"] 9223372036854775807 0.5 true"#,
        &["join"],
    ),
    ("record changed", r#"!ba!["new"] 0 0.5 true"#, &["join"]),
    ("union of none", ".", &[]),
    ("union of one", "n1>.", &[]),
    (
        "union of many",
        "n12>n11>n10>n9>n8>n7>n6>n5>n4>n3>n2>n1>.",
        &[],
    ),
    (
        "union in a union",
        "é![](n2>n1>. . é![]() é![](n1>.))",
        &["join"],
    ),
    ("map", "3:e-acute:empty:none", &["map"]),
    ("map of none", "0", &["map"]),
    ("map changed", "3:none:empty:last", &["map"]),
    (
        "map of records",
        r#"a!["xa", "", "日"] 1 0.5 true; !["x", "", "日"] 0 0.5 true; nobody at é"#,
        &["map", "join"],
    ),
    (
        "list of records",
        r#"a!["xa", "", "日"] 1 0.5 true; !["x", "", "日"] 0 0.5 true; 日é!["x日é", "", "日"] 5 0.5 true"#,
        &["join"],
    ),
    ("list of no records", "<>", &[]),
    ("list of lists", r#"[["a", "日"], [], [""]]"#, &["join"]),
    ("closure", "w!,w!日", &["join"]),
    ("text of 0", "<>", &[]),
    ("text of 1", "<日>", &[]),
    ("text past a page", "5000 日 日é", &[]),
];

/// [MEM-REFUSED-STOP] "Compiled code never receives a null block or a null text.
/// This covers records, lists, maps, joined text."
#[test]
fn each_value_a_program_builds_is_whole_or_the_run_stops() {
    let subject = Subject {
        file: "refused_shapes.osp",
        source: include_str!("../fixtures/refused/shapes.osp"),
        backends: &BACKENDS,
    };
    refuse_subject(&subject, SHAPES, &World::default(), |_, case| {
        case.to_owned()
    });
}
