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

/// Every shape under every backend, from the program in one flavor.
fn refuse_shapes(file: &str, source: &str) {
    let subject = Subject {
        file,
        source,
        backends: &BACKENDS,
    };
    refuse_subject(&subject, SHAPES, &World::default(), |_, case| {
        case.to_owned()
    });
}

/// [MEM-REFUSED-STOP] "Compiled code never receives a null block or a null text.
/// This covers records, lists, maps, joined text."
#[test]
fn each_value_a_program_builds_is_whole_or_the_run_stops() {
    refuse_shapes(
        "refused_shapes.osp",
        include_str!("../fixtures/refused/shapes.osp"),
    );
}

/// [MEM-REFUSED-STOP] [FLAVOR-ML-MAP] [FLAVOR-ML-RECORD-UPDATE-FIELD]
#[test]
fn each_value_an_ml_program_builds_is_whole_or_the_run_stops() {
    refuse_shapes(
        "refused_shapes.ospml",
        include_str!("../fixtures/refused/shapes.ospml"),
    );
}

/// [MEM-REFUSED-STOP] The Python flavor has its own classes, unions and texts.
#[test]
fn each_value_a_python_program_builds_is_whole_or_the_run_stops() {
    refuse_shapes(
        "refused_shapes.py",
        include_str!("../fixtures/refused/shapes.py"),
    );
}

/// What a handler that can resume asks for, beside the text it is given.
const RESUMING: &[&str] = &[
    "effect continuation",
    "effect continuation start args",
    "effect continuation thread",
    "effect operation argument kinds",
    "effect operation arguments",
    "effect operation mailbox",
    "effect region end",
    "handler finalizer",
    "handler snapshot",
    "handler stack",
];

const SHARED: &[Case] = &[
    (
        "record read after a change",
        r#"é["a", "日"] é["a"]"#,
        &["join"],
    ),
    (
        "empty record read after a change",
        r#"["日"] []"#,
        &["join"],
    ),
    (
        "list read after a change",
        r#"["日", "", "b", "new"] ["b", "", "日"] ["日", "", "b"]"#,
        &["join"],
    ),
    (
        "empty list read after a change",
        r#"["new"] [] []"#,
        &["join"],
    ),
    ("map read after a change", "changed none old 2", &["map"]),
];

const HANDLED: &[Case] = &[
    ("handler", "[AB日] [ABAB日]", RESUMING),
    ("handler given no text", "[日] [日]", RESUMING),
    (
        "handler inside a handler",
        "[in out c] [in out cc]",
        RESUMING,
    ),
    ("handler that stops", "stopped at first", RESUMING),
];

const FIBERS: &[Case] = &[
    (
        "fibers",
        "left ééé r-日",
        &["handler stack", "join", "spawn"],
    ),
    (
        "fibers with handlers",
        "[日日] [日日日] [A日] [AA日]",
        &[
            "effect continuation",
            "effect continuation start args",
            "effect continuation thread",
            "effect operation argument kinds",
            "effect operation arguments",
            "effect operation mailbox",
            "effect region end",
            "handler finalizer",
            "handler snapshot",
            "handler stack",
            "spawn",
        ],
    ),
];

const CHANNEL: &[Case] = &[("channel", "one 1||日日日", &["Channel"])];

/// Cases of the program whose values have more than one owner. Ownership gives a
/// value one owner, so it refuses to build that program [MEM-OWNERSHIP-STATIC].
fn refuse_shared(name: &str, cases: &[Case], world: &World) {
    let subject = Subject {
        file: name,
        source: include_str!("../fixtures/refused/shared.osp"),
        backends: &["gc", "arc"],
    };
    refuse_subject(&subject, cases, world, |_, case| case.to_owned());
}

/// [MEM-REFUSED-STOP] A value read after a changed copy was made of it is what it was.
#[test]
fn each_value_with_two_owners_is_whole_or_the_run_stops() {
    refuse_shared("refused_shared.osp", SHARED, &World::default());
}

/// [MEM-REFUSED-STOP] [EFFECTS-FINALIZATION] A handled body runs on a thread of
/// its own. Its start, its operations and its end when no arm resumes it stop
/// the run with the one line, and never with a signal.
#[test]
fn each_handled_body_answers_whole_or_the_run_stops() {
    let world = World {
        threads: true,
        ..World::default()
    };
    refuse_shared("refused_handled.osp", HANDLED, &world);
}

/// [MEM-REFUSED-STOP] Two fibers refused at once still end the run with one line.
#[test]
fn each_fiber_answers_whole_or_the_run_stops() {
    let world = World {
        threads: true,
        ..World::default()
    };
    refuse_shared("refused_fibers.osp", FIBERS, &world);
}

/// [MEM-REFUSED-STOP] [CONCURRENCY-CHANNEL] A channel with no room is the typed
/// error the specification words; every other refused block stops the run.
#[test]
fn each_channel_answers_whole_or_the_run_stops() {
    let world = World {
        refused: &["no channel: Channel capacity must be positive and fit in memory\n"],
        threads: true,
        ..World::default()
    };
    refuse_shared("refused_channel.osp", CHANNEL, &world);
}

/// A failure, then the record, the list and the map that were held meanwhile.
const CAUGHT: &[Case] = &[
    (
        "file",
        r#"read 日 given | é1["a", "", "日"] ["1!", "日"] 1?b"#,
        &["failure reason", "join", "map"],
    ),
    (
        "empty file",
        r#"read  | é1["a", "", "日"] ["1!", "日"] 1?b"#,
        &["failure reason", "join", "map"],
    ),
    (
        "missing file",
        r#"error readFile: tests/fixtures/refused/folder/missing: No such file or directory | é1["a", "", "日"] ["1!", "日"] 1?b"#,
        &["failure reason", "join", "map"],
    ),
    (
        "folder",
        r#"entries 2 | é1["a", "", "日"] ["1!", "日"] 1?b"#,
        &["failure reason", "join", "map"],
    ),
    (
        "missing folder",
        r#"error listDir: tests/fixtures/refused/folder/missing: No such file or directory | é1["a", "", "日"] ["1!", "日"] 1?b"#,
        &["failure reason", "join", "map"],
    ),
    (
        "json",
        r#"read 日é | é1["a", "", "日"] ["1!", "日"] 1?b"#,
        &["failure reason", "join", "map", "jsonGet"],
    ),
    (
        "json with no such key",
        r#"error jsonGet: k: no such key in the document | é1["a", "", "日"] ["1!", "日"] 1?b"#,
        &["failure reason", "join", "map"],
    ),
    (
        "broken json",
        r#"error jsonParse: byte 5: unexpected end of text | é1["a", "", "日"] ["1!", "日"] 1?b"#,
        &["failure reason", "join", "map"],
    ),
];

/// [MEM-REFUSED-STOP] The builtins that answer an `Error` for a refused block say so
/// and name no other failure, a real failure keeps its reason, and in both cases
/// the values the program held read back as they were.
#[test]
fn each_value_held_over_a_failure_is_what_it_was() {
    let subject = Subject {
        file: "refused_caught.osp",
        source: include_str!("../fixtures/refused/caught.osp"),
        backends: &BACKENDS,
    };
    let world = World {
        refused: &[
            "out of memory | é1[\"a\", \"\", \"日\"] [\"1!\", \"日\"] 1?b\n",
            "Cannot allocate memory | é1[\"a\", \"\", \"日\"] [\"1!\", \"日\"] 1?b\n",
        ],
        ..World::default()
    };
    refuse_subject(&subject, CAUGHT, &world, |_, case| case.to_owned());
}
