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
    let work = scanned(&files, &project).work;
    let most = |all: &[usize]| {
        let mut times = BTreeMap::new();
        for one in all {
            *times.entry(*one).or_insert(0) += 1;
        }
        (times.into_values().max().unwrap_or(0), all.len())
    };
    Work {
        scans: most(&work.scans),
        runs: most(&work.runs),
    }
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

/// Asserts that a program four times as large has four times the work at most,
/// and that nothing in it is done more often: `most` times at most.
fn assert_grows_evenly(name: &str, most: usize, program: impl Fn(usize) -> String) {
    let (small, large) = (work(&program(8)), work(&program(32)));
    println!("{name} {small:?} {large:?}");
    for (small, large) in [(small.scans, large.scans), (small.runs, large.runs)] {
        assert!(large.0 <= most, "{name}: {large:?}");
        assert_eq!(small.0, large.0, "{name}: {small:?} {large:?}");
        assert!(large.1 <= small.1 * 4, "{name}: {small:?} {large:?}");
    }
}

#[test]
fn a_callback_runs_no_more_often_when_there_are_others() {
    assert_grows_evenly("own", 3, |count| {
        let line = |i| format!("final l{i} = <int>[]; on(() {{ l{i}.add(1); print(l{i}); }});");
        keeping(&each(count, line))
    });
    assert_grows_evenly("read", 3, |count| {
        let all = each(count, |i| format!("on(() {{ print(l); print({i}); }});"));
        keeping(&format!("final l = [1]; {all}"))
    });
    assert_grows_evenly("written", 4, |count| {
        let all = each(count, |i| format!("on(() {{ l.add({i}); print(l); }});"));
        keeping(&format!("final l = [1]; {all}"))
    });
    assert_grows_evenly("nested", 3, |count| {
        let line = |i| {
            format!("on(() {{ final l{i} = <int>[]; on(() {{ l{i}.add(1); print(l{i}); }}); }});")
        };
        keeping(&each(count, line))
    });
}

#[test]
fn a_function_is_scanned_no_more_often_when_there_are_others() {
    let last = "void main() { final l = [1]; f0(l); print(l); }";
    assert_grows_evenly("callers first", 1, |count| {
        let line = |i| format!("void f{i}(List<int> l) {{ f{}(l); }}", i + 1);
        let all = each(count, line);
        format!("{all} void f{count}(List<int> l) {{ l.add(1); }} {last}")
    });
    assert_grows_evenly("callees first", 1, |count| {
        let line = |i| {
            format!(
                "void f{}(List<int> l) {{ f{}(l); }}",
                count - i - 1,
                count - i
            )
        };
        let all = each(count, line);
        format!("void f{count}(List<int> l) {{ l.add(1); }} {all} {last}")
    });
    assert_grows_evenly("in a ring", 2, |count| {
        let next = |i: usize| (i + 1) % count;
        let line = |i| {
            format!(
                "void f{i}(List<int> l) {{ if (l.length < 9) {{ l.add({i}); f{}(l); }} }}",
                next(i)
            )
        };
        format!("{} {last}", each(count, line))
    });
    assert_grows_evenly("each calls all", 2, |count| {
        let calls = each(count, |i| format!("f{i}(l);"));
        let line =
            |i| format!("void f{i}(List<int> l) {{ if (l.length < 9) {{ l.add({i}); {calls} }} }}");
        format!("{} {last}", each(count, line))
    });
}
