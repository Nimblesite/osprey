//! The scan does nothing twice ([FLAVOR-DART-COLLECTION-ALIASES], #973): how
//! often it goes through a function, or runs a function literal, does not grow
//! with how many others a program has. It counts the work, not the time.
use super::alias_project::Project;
use super::collection_aliases::scanned;
use super::{build_index, parse_source, private_names::Renames};
use std::collections::BTreeMap;

/// How often the scan did one thing at most, and how much it did in all.
#[derive(Debug, PartialEq, Eq)]
struct Work {
    scans: (usize, usize),
    runs: (usize, usize),
}

fn work(source: &str) -> Work {
    let (file, errors) = parse_source(source, Renames::default());
    assert!(errors.is_empty(), "{errors:?} in {source}");
    let files = [file];
    let index = build_index(&files, &[None]);
    let files: Vec<_> = files.iter().flatten().map(|(file, _)| file).collect();
    let project = Project::of(&files, &index);
    let work = scanned(&files, &project).memo.work;
    Work {
        scans: most(&work.scans),
        runs: most(&work.runs),
    }
}

/// How often the most frequent of `all` is there, and how many there are.
fn most(all: &[usize]) -> (usize, usize) {
    let mut times = BTreeMap::new();
    for one in all {
        *times.entry(*one).or_insert(0) += 1;
    }
    (times.into_values().max().unwrap_or(0), all.len())
}

/// `line` of each number below `count`, one after the other.
fn each(count: usize, line: impl Fn(usize) -> String) -> String {
    (0..count).map(line).collect()
}

/// A `main` that keeps the functions it gives to `on` and runs `body`.
fn keeping(body: &str) -> String {
    format!(
        "final kept = <void Function()>[];
         void on(void Function() f) {{ kept.add(f); }}
         void main() {{ {body} }}"
    )
}

/// A program of that many functions or callbacks.
type Program = fn(usize) -> String;

/// The work of `program` with 8 and with 32 functions or callbacks.
fn grown(program: Program) -> (Work, Work) {
    (work(&program(8)), work(&program(32)))
}

/// Callbacks that others keep: each with its own list, all reading one, all
/// changing one, and each in another. A callback runs that many times at most.
const CALLBACKS: [(&str, usize, Program); 4] = [
    ("own", 3, |count| {
        let line = |i| format!("final l{i} = <int>[]; on(() {{ l{i}.add(1); print(l{i}); }});");
        keeping(&each(count, line))
    }),
    ("read", 3, |count| {
        let all = each(count, |i| format!("on(() {{ print(l); print({i}); }});"));
        keeping(&format!("final l = [1]; {all}"))
    }),
    ("written", 4, |count| {
        let all = each(count, |i| format!("on(() {{ l.add({i}); print(l); }});"));
        keeping(&format!("final l = [1]; {all}"))
    }),
    ("nested", 3, |count| {
        let line = |i| format!("on(() {{ final l{i} = <int>[]; on(() {{ l{i}.add(1); }}); }});");
        keeping(&each(count, line))
    }),
];

/// Functions that call the next one, in both orders, in a ring, and all each
/// other. A function is scanned that many times at most, once it is known which
/// fields to follow.
const FUNCTIONS: [(&str, usize, Program); 4] = [
    ("callers first", 1, |count| {
        let all = each(count, |i| {
            format!("void f{i}(List<int> l) {{ f{}(l); }}", i + 1)
        });
        format!("{all} void f{count}(List<int> l) {{ l.add(1); }} {MAIN}")
    }),
    ("callees first", 1, |count| {
        let line = |i| {
            format!(
                "void f{}(List<int> l) {{ f{}(l); }}",
                count - i - 1,
                count - i
            )
        };
        format!(
            "void f{count}(List<int> l) {{ l.add(1); }} {} {MAIN}",
            each(count, line)
        )
    }),
    ("in a ring", 2, |count| {
        let next = |i: usize| (i + 1) % count;
        each(count, |i| changing(i, &format!("f{}(l);", next(i)))) + MAIN
    }),
    ("each calls all", 2, |count| {
        let calls = each(count, |i| format!("f{i}(l);"));
        each(count, |i| changing(i, &calls)) + MAIN
    }),
];

const MAIN: &str = "void main() { final l = [1]; f0(l); print(l); }";

/// The function `i`, which changes the list it is given and then does `more`.
fn changing(i: usize, more: &str) -> String {
    format!("void f{i}(List<int> l) {{ if (l.length < 9) {{ l.add({i}); {more} }} }}")
}

#[test]
fn a_callback_runs_no_more_often_when_there_are_others() {
    for (name, times, program) in CALLBACKS {
        let (small, large) = grown(program);
        assert_eq!(small.runs.0, times, "{name}: {small:?}");
        assert_eq!(large.runs.0, times, "{name}: {large:?}");
        assert!(
            large.runs.1 <= small.runs.1 * 4,
            "{name}: {small:?} {large:?}"
        );
        assert_eq!(small.scans, large.scans, "{name}: {small:?} {large:?}");
    }
}

#[test]
fn a_function_is_scanned_no_more_often_when_there_are_others() {
    for (name, times, program) in FUNCTIONS {
        let (small, large) = grown(program);
        assert_eq!(small.scans.0, times, "{name}: {small:?}");
        assert_eq!(large.scans.0, times, "{name}: {large:?}");
        assert!(
            large.scans.1 <= small.scans.1 * 4,
            "{name}: {small:?} {large:?}"
        );
    }
}
