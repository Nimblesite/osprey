//! The scan does nothing twice ([FLAVOR-DART-COLLECTION-ALIASES], #973): how
//! often it goes through a function, or runs a function literal, does not grow
//! with how many others a program has. It counts the work, not the time.
use super::alias_kinds::COMPARED;
use super::alias_project::Project;
use super::collection_aliases::scanned;
use super::{build_index, parse_source, private_names::Renames};
use std::collections::BTreeMap;

/// How often the scan did one thing at most, and how much it did in all.
#[derive(Debug, PartialEq, Eq)]
struct Work {
    scans: (usize, usize),
    runs: (usize, usize),
    puts: usize,
    applies: usize,
    lazy_steps: usize,
    compared: usize,
}

fn work(source: &str) -> Work {
    let (file, errors) = parse_source(source, Renames::default());
    assert!(errors.is_empty(), "{errors:?} in {source}");
    let files = [file];
    let index = build_index(&files, &[None]);
    let files: Vec<_> = files.iter().flatten().map(|(file, _)| file).collect();
    let project = Project::of(&files, &index);
    COMPARED.with(|all| all.set(0));
    let scan = scanned(&files, &project);
    let work = scan.memo.work;
    Work {
        scans: most(&work.scans),
        runs: most(&work.runs),
        puts: work.puts,
        applies: work.applies,
        lazy_steps: project.lazy.query_steps.get(),
        compared: COMPARED.with(std::cell::Cell::get),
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

/// Lazy `.map(...)` calls over a chain of `count` functions must not walk the
/// whole call graph again for every lazy call (#973).
fn lazy_chain(count: usize) -> String {
    let chain = each(count, |i| format!("int f{i}(int x) => f{}(x);", i + 1));
    let maps = each(count, |i| {
        format!("final m{i} = xs.map((x) => f0(x)); print(m{i}.toList());")
    });
    format!(
        "int g = 0; {chain} int f{count}(int x) => x + g;\
         void main() {{ final xs = [1, 2]; {maps} }}"
    )
}

/// Storing into `count` parameters that all alias the same caller box must
/// merge duplicate `(holder, part)` stores before putting (#973).
fn aliased_stores(count: usize) -> String {
    let params = (0..count)
        .map(|i| format!("Box b{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let writes = each(count, |i| format!("b{i}.items = [1];"));
    let args = (0..count).map(|_| "b").collect::<Vec<_>>().join(", ");
    format!(
        "class Box {{ List<int> items = []; }}\
         void fill({params}) {{ {writes} }}\
         void main() {{ final b = Box(); fill({args}); print(b.items); }}"
    )
}

#[test]
fn lazy_reads_do_not_walk_the_call_graph_again() {
    let (small, large) = grown(lazy_chain);
    assert!(
        large.lazy_steps <= small.lazy_steps * 4,
        "quadratic lazy reachability: small={small:?} large={large:?}"
    );
}

#[test]
fn aliased_stores_are_merged_before_putting() {
    let (small, large) = grown(aliased_stores);
    assert_eq!(
        small.puts, large.puts,
        "duplicate stores were not merged: small={small:?} large={large:?}"
    );
}

/// Dynamic dispatch over `count` classes with identical method summaries must
/// deduplicate targets before calling `apply` (#973).
fn identical_dynamic_targets(count: usize) -> String {
    let classes = each(count, |i| {
        format!("class C{i} {{ void touch(List<int> xs) {{ xs.add(1); }} }}")
    });
    format!(
        "{classes}\
         void run(dynamic x, List<int> xs) {{ x.touch(xs); x.touch(xs); }}\
         void main() {{ final xs = <int>[]; run(C0(), xs); print(xs); }}"
    )
}

#[test]
fn identical_dynamic_targets_are_deduplicated() {
    let (small, large) = grown(identical_dynamic_targets);
    assert_eq!(
        small.applies, large.applies,
        "identical targets were applied repeatedly: small={small:?} large={large:?}"
    );
}

/// `other is C` inside `operator ==` must narrow `other` so plain field
/// comparisons do not dispatch to every class's `operator ==` (#973).
fn narrowed_equality(count: usize) -> String {
    let classes = each(count, |i| {
        format!(
            "class C{i} {{\
               int v = {i};\
               List<int> xs = [];\
               bool operator ==(Object other) {{\
                 if (other is! C{i}) return false;\
                 return other.v == v;\
               }}\
             }}"
        )
    });
    format!(
        "{classes}\
         void main() {{ final a = C0(); final b = C1(); print(a == b); }}"
    )
}

#[test]
fn is_type_check_narrows_operator_dispatch() {
    let (small, large) = grown(narrowed_equality);
    assert_eq!(
        small.applies, large.applies,
        "narrowed plain equality dispatched dynamically: small={small:?} large={large:?}"
    );
}

/// `count` calls that may each run the same four callbacks, which change four
/// lists.
fn retold(count: usize) -> String {
    let lists = each(4, |i| format!("final l{i} = [1];"));
    let changes = each(4, |i| format!("l{i}.add(1); print(l{i});"));
    let callbacks = each(4, |i| format!("on(() {{ print({i}); {changes} }});"));
    let calls = each(count, |i| format!("on(() {{ print({i}); }});"));
    keeping(&format!("{lists} {callbacks} {calls}"))
}

#[test]
fn changes_told_at_every_call_are_compared_once() {
    let (small, large) = grown(retold);
    assert!(small.compared > 0, "{small:?} {large:?}");
    assert_eq!(
        small.compared, large.compared,
        "compared again at each call: small={small:?} large={large:?}"
    );
}
