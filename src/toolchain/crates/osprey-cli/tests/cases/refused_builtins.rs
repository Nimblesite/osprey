//! Every builtin that answers fresh text, a list or a map, with each block it
//! asks for refused in turn [MEM-REFUSED-STOP]. A run prints its whole answer
//! or stops with status 71, one exact line and nothing printed.
use super::built::{build_file, BACKENDS};
use super::refused_memory::{refusal, refuser, run, STOPPED};
use super::{temp_dir, Out};
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// An expression that answers text, what it prints, and the operations a refusal
/// names in it beside those every run has ([`EVERY_RUN`]).
pub(super) type Case = (&'static str, &'static str, &'static [&'static str]);

/// What the counting heaps ask for in every run: the argument list, its texts,
/// the closures and results of compiled code, and their own table.
const EVERY_RUN: &[&str] = &["block registry", "compiled code", "list", "text"];
/// A run asks for this only when it frees a block that holds others.
const SOMETIMES: &str = "release worklist";

const TEXT: &[Case] = &[
    (r#"toUpperCase("aé日z")"#, "Aé日Z", &[]),
    (r#"toUpperCase("")"#, "", &[]),
    (r#"toLowerCase("AÉ日Z")"#, "aÉ日z", &[]),
    (r#"trim("  \t a b \n ")"#, "a b", &[]),
    (r#"trim("   ")"#, "", &[]),
    (r#"trimStart("  日 ")"#, "日 ", &[]),
    (r#"trimEnd("  日 ")"#, "  日", &[]),
    (r#"reverse("abc")"#, "cba", &[]),
    (r#"take("hello", 2)"#, "he", &[]),
    (r#"take("hello", 0)"#, "", &[]),
    (r#"take("hello", 99)"#, "hello", &[]),
    (r#"take("hello", 0 - 1)"#, "", &[]),
    (r#"drop("hello", 2)"#, "llo", &[]),
    (r#"drop("hello", 5)"#, "", &[]),
    (r#"drop("hello", 99)"#, "", &[]),
    (r#"ok(substring("hello", 1, 4))"#, "ell", &[]),
    (r#"ok(substring("hello", 5, 5))"#, "", &[]),
    (r#"ok(replace("a-b-c", "-", "日本"))"#, "a日本b日本c", &[]),
    (r#"ok(replace("abc", "z", "y"))"#, "abc", &[]),
    (r#"ok(replace("aaa", "a", ""))"#, "", &[]),
    (r#"ok(repeat("ab", 3))"#, "ababab", &[]),
    (r#"ok(repeat("ab", 0))"#, "", &[]),
    (r#"ok(padStart("7", 3, "0"))"#, "007", &[]),
    (r#"ok(padStart("long", 2, "0"))"#, "long", &[]),
    (r#"ok(padEnd("7", 4, "ab"))"#, "7aba", &[]),
    ("ok(fromCodePoint(233))", "é", &[]),
    ("ok(fromCodePoint(128512))", "😀", &[]),
    (r#""a" + "日" + toString(byteLength("xyz"))"#, "a日3", &[]),
    (
        "toString(0 - 9223372036854775807)",
        "-9223372036854775807",
        &[],
    ),
    ("toString(9223372036854775807)", "9223372036854775807", &[]),
    ("toString(0.1)", "0.1", &[]),
    ("toString(0.0 - 1234567.875)", "-1234567.875", &[]),
    ("toString([1.5, 0.25])", "[1.5, 0.25]", &["join"]),
    (r#"toString([["a"], []])"#, r#"[["a"], []]"#, &["join"]),
];

const LISTS: &[Case] = &[
    (
        r#"match split("a,日,,c", ",") { Success { value } => toString(value) Error { message } => "error ${message}" }"#,
        r#"["a", "日", "", "c"]"#,
        &["join"],
    ),
    (
        r#"match split("", ",") { Success { value } => toString(value) Error { message } => "error ${message}" }"#,
        r#"[""]"#,
        &["join"],
    ),
    (
        r#"toString(words("  x  日 z "))"#,
        r#"["x", "日", "z"]"#,
        &["join"],
    ),
    (r#"toString(words(""))"#, "[]", &[]),
    (r#"toString(lines("p\nq\n"))"#, r#"["p", "q"]"#, &["join"]),
    (r#"join(["a", "日", ""], "--")"#, "a--日--", &["join"]),
    (r#"join([], "--")"#, "", &[]),
    ("toString(listAppend([1, 2], 3))", "[1, 2, 3]", &["join"]),
    ("toString(listPrepend([1, 2], 0))", "[0, 1, 2]", &["join"]),
    ("toString(listConcat([1], [2, 3]))", "[1, 2, 3]", &["join"]),
    ("toString(listReverse([1, 2, 3]))", "[3, 2, 1]", &["join"]),
    (
        "toString(listSlice([1, 2, 3, 4], 1, 3))",
        "[2, 3]",
        &["join"],
    ),
    ("toString(listTake([1, 2, 3], 2))", "[1, 2]", &["join"]),
    ("toString(listDrop([1, 2, 3], 2))", "[3]", &["join"]),
    (
        r#"toString(listSort(["b", "日", "a", ""]))"#,
        r#"["", "a", "b", "日"]"#,
        &["listSort", "join"],
    ),
    (
        "toString(listSortBy([1, 3, 2], fn(a: int, b: int) => wrapSub(b, a)))",
        "[3, 2, 1]",
        &["join"],
    ),
    (
        r#"toString(mapList([1, 2], fn(n: int) => "n${n}"))"#,
        r#"["n1", "n2"]"#,
        &["join"],
    ),
    (
        "toString(filterList([1, 2, 3], fn(n: int) => n > 1))",
        "[2, 3]",
        &["join"],
    ),
    ("toString(toList(range(0, 40)) |> listLength)", "40", &[]),
    (
        r#"toString(mapKeys(mapSet({ "a": 1 }, "日", 2)))"#,
        r#"["a", "日"]"#,
        &["join", "map"],
    ),
    (
        r#"toString(mapValues(mapMerge({ "a": 1 }, { "b": 2 })))"#,
        "[1, 2]",
        &["join", "map"],
    ),
    (
        r#"toString(mapKeys(mapRemove({ "a": 1, "b": 2 }, "a")))"#,
        r#"["b"]"#,
        &["join", "map"],
    ),
];

const HOST: &[Case] = &[
    ("osName()", "linux", &[]),
    ("tempDir()", "/osprey-refused-scratch", &[]),
    ("toString(listLength(args()))", "1", &[]),
    (r#"ok(env("OSP_GIVEN"))"#, "日 given", &[]),
    (
        r#"ok(env("OSP_ABSENT"))"#,
        "error env: variable is not set",
        &[],
    ),
    (r#"ok(findOnPath("sh"))"#, "/bin/sh", &[]),
    (
        r#"ok(jsonGet(99, "k"))"#,
        "error jsonGet: k: invalid document handle",
        &["failure reason"],
    ),
    (
        "ok(httpResponseBody(99))",
        "error httpResponseBody: handle: no response with that handle",
        &["failure reason"],
    ),
];

/// One program that answers the case its argument names.
fn program(cases: &[Case]) -> String {
    let mut arms = String::new();
    for (at, (expression, _, _)) in cases.iter().enumerate() {
        let written = writeln!(arms, "    \"{at}\" => {expression}");
        assert!(written.is_ok(), "{written:?}");
    }
    format!(
        r#"fn ok(r) = match r {{
    Success {{ value }} => value
    Error {{ message }} => "error ${{message}}"
}}
fn answer(at: string) -> string = match at {{
{arms}    _ => "no such case"
}}
print(answer(listGet(args(), 0) ?: ""))
"#
    )
}

/// [MEM-REFUSED-STOP], claim by claim, for one run with a refused block.
fn judge(out: &Out, whole: &str, refused: &[&str], context: &str) -> Option<String> {
    let typed = refused.iter().any(|end| out.stdout.ends_with(end));
    if out.code == Some(0) {
        // The refusal was absorbed: a collector asks again, libc writes unbuffered.
        assert!(typed || out.stdout == whole, "{context}: {}", out.stdout);
        assert_eq!(out.stderr, "", "{context}: a whole run said something");
        return None;
    }
    assert_eq!(out.code, Some(STOPPED), "{context}: {}", out.stderr);
    assert_eq!(out.stdout, "", "{context}: a part of the answer came out");
    let told = refusal(&out.stderr);
    assert!(
        told.is_some(),
        "{context}: not one exact line: {}",
        out.stderr
    );
    let (operation, bytes) = told.unwrap_or_default();
    assert!(bytes > 0, "{context}: {operation} asked for nothing");
    Some(operation.to_owned())
}

/// [MEM-REFUSED-STOP] The line "names the operation". `told` holds the names one
/// case gave under each backend, over every block refused in it. No backend
/// names another operation, the counting heaps always name their own, and
/// together they name each one the case has.
fn named_exactly(expression: &str, backends: &[&str], told: &[BTreeSet<String>], more: &[&str]) {
    let set =
        |names: &[&str]| -> BTreeSet<String> { names.iter().map(ToString::to_string).collect() };
    let base = set(EVERY_RUN);
    let all: BTreeSet<String> = base.union(&set(more)).cloned().collect();
    for (backend, names) in backends.iter().zip(told) {
        assert!(names.is_subset(&all), "{backend} {expression}: {names:?}");
        assert!(
            names.contains("compiled code"),
            "{backend} {expression}: {names:?}"
        );
        assert!(
            *backend == "gc" || base.is_subset(names),
            "{backend} {expression}: {names:?}"
        );
    }
    let every: BTreeSet<String> = told.iter().flatten().cloned().collect();
    assert_eq!(every, all, "{expression}: the operations named");
}

/// What a program is given beside its cases: functions of its own, its standard
/// input and its environment.
#[derive(Default)]
pub(super) struct World {
    pub(super) functions: &'static str,
    pub(super) input: String,
    pub(super) variables: Vec<(&'static str, String)>,
    /// How an answer ends when an earlier step, whose failure is typed, says
    /// memory was refused.
    pub(super) refused: &'static [&'static str],
    /// The case runs threads of its own, so two runs may ask for a few blocks
    /// more or fewer.
    pub(super) threads: bool,
}

/// Every case, written into one program and named there by its place.
pub(super) fn refuse_each_block(name: &str, cases: &[Case], world: &World) {
    let source = format!("{}{}", world.functions, program(cases));
    let subject = Subject {
        file: &format!("{name}.osp"),
        source: &source,
        backends: &BACKENDS,
    };
    refuse_subject(&subject, cases, world, |at, _| at.to_string());
}

/// A program that prints the answer to the case its first argument names.
pub(super) struct Subject<'a> {
    /// Its file name, whose extension says the flavor.
    pub(super) file: &'a str,
    pub(super) source: &'a str,
    /// The backends that build it.
    pub(super) backends: &'a [&'a str],
}

/// Every case under each backend: whole when nothing is refused, then each
/// block refused alone, then each block and all after it.
pub(super) fn refuse_subject(
    subject: &Subject<'_>,
    cases: &[Case],
    world: &World,
    named: impl Fn(usize, &str) -> String,
) {
    let dir = temp_dir(subject.file);
    let library = refuser(&dir);
    let input = dir.join("input");
    let written = std::fs::write(&input, &world.input);
    assert!(written.is_ok(), "write the input: {written:?}");
    let built: Vec<_> = subject
        .backends
        .iter()
        .map(|backend| build_file(&dir, subject.file, subject.source, backend))
        .collect();
    for (at, (expression, answer, operations)) in cases.iter().enumerate() {
        let whole = format!("{answer}\n");
        let told: Vec<_> = built
            .iter()
            .zip(subject.backends)
            .map(|(program, backend)| {
                let case = |mode: &'static str, nth: usize| {
                    let mut variables = world.variables.clone();
                    variables.push((mode, nth.to_string()));
                    run(
                        program,
                        &library,
                        &[named(at, expression)],
                        &variables,
                        &input,
                    )
                };
                let name = format!("{} {backend} {expression}", subject.file);
                refuse_blocks(case, &whole, world, &name)
            })
            .collect();
        named_exactly(expression, subject.backends, &told, operations);
    }
}

/// The operations named while each block of one case is refused.
fn refuse_blocks(
    case: impl Fn(&'static str, usize) -> Out,
    whole: &str,
    world: &World,
    name: &str,
) -> BTreeSet<String> {
    let counted = case("REFUSE_COUNT", 1);
    assert_eq!(counted.stdout, whole, "{name}");
    let blocks: usize = counted.stderr.trim().parse().unwrap_or(0);
    assert!(blocks > 0, "{name}: {}", counted.stderr);
    let mut told = BTreeSet::new();
    for mode in ["REFUSE_AT", "REFUSE_FROM"] {
        for nth in 1..=blocks {
            told.extend(judge(
                &case(mode, nth),
                whole,
                world.refused,
                &format!("{name} {mode} {nth} of {blocks}"),
            ));
        }
        // Past the last block nothing is refused.
        let past = if world.threads {
            blocks * 2
        } else {
            blocks + 1
        };
        assert_eq!(
            judge(&case(mode, past), whole, &[], name),
            None,
            "{name} {mode}"
        );
    }
    let _ = told.remove(SOMETIMES);
    told
}

/// [MEM-REFUSED-STOP] "Compiled code never receives a null text."
#[test]
fn each_text_builtin_answers_whole_or_stops() {
    refuse_each_block("refused_each_text", TEXT, &World::default());
}

/// [MEM-REFUSED-STOP] "This covers records, lists, maps."
#[test]
fn each_list_and_map_builtin_answers_whole_or_stops() {
    refuse_each_block("refused_each_list", LISTS, &World::default());
}

/// [MEM-REFUSED-STOP] "A refusal is never another failure", and
/// [BUILTIN-FILE-ERRMSG] a real failure keeps its own reason.
#[test]
fn each_host_builtin_answers_whole_or_stops() {
    let world = World {
        variables: vec![("OSP_GIVEN", "日 given".into()), ("PATH", "/bin".into())],
        ..World::default()
    };
    refuse_each_block("refused_each_host", HOST, &world);
}
