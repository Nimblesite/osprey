//! The label of an example's fence picks its flavor, in a file of any flavor,
//! and fences that show one example agree on what it prints
//! [DOC-EXAMPLE-FLAVORS].

use super::builtin_names::command;
use super::{finished, Scratch};

/// A documented `add` in each flavor: its file, what stands before and after
/// the documentation, and what starts each line of it.
const HOSTS: [(&str, &str, &str, &str); 5] = [
    ("host.osp", "", "/// ", "fn add(a, b) = satAdd(a, b)\n"),
    ("host.ospml", "(** ", "", "*)\nadd (a, b) = satAdd (a, b)\n"),
    (
        "host.py",
        "# osprey: flavor=python\ndef add(a: int, b: int) -> int:\n    \"\"\"",
        "    ",
        "    \"\"\"\n    return satAdd(a, b)\n",
    ),
    (
        "host.ts",
        "/** ",
        " * ",
        " */\nfunction add(a: int, b: int): int { return satAdd(a, b); }\n",
    ),
    (
        "host.dart",
        "",
        "/// ",
        "int add(int a, int b) => satAdd(a, b);\n",
    ),
];

/// One example, `SUM` being the text it prints, written in each flavor.
const TWINS: [(&str, &str); 5] = [
    ("osprey-default", "let total = add(1, 2)\nprint(\"SUM\")"),
    ("osprey-ml", "total = add 1 2\nprint \"SUM\""),
    ("osprey-python", "total = add(1, 2)\nprint(f\"SUM\")"),
    (
        "osprey-typescript",
        "const total = add(1, 2);\nprint(`SUM`);",
    ),
    (
        "osprey-dart",
        "void main() {\n  final total = add(1, 2);\n  print('SUM');\n}",
    ),
];

/// How each flavor writes `total` inside the text of its twin.
const TOTAL: [&str; 5] = ["${total}", "${total}", "{total}", "${total}", "$total"];

fn fence(label: &str, code: &str) -> String {
    format!("```{label}\n{code}\n```\n")
}

/// The fence of twin `at`, which prints the sum and then `after`.
fn twin(at: usize, after: &str) -> String {
    let (Some((label, code)), Some(total)) = (TWINS.get(at), TOTAL.get(at)) else {
        return String::new();
    };
    fence(label, &code.replace("SUM", &format!("{total}{after}")))
}

/// The file of `host` whose `add` has the example `section`.
fn documented(host: &(&str, &str, &str, &str), section: &str) -> String {
    let (_, before, margin, after) = host;
    let doc = format!("Adds.\n\n# Examples\n{section}");
    let margin = |(at, line): (usize, &str)| {
        let open = at == 0 && !before.is_empty();
        let line = if open {
            line.to_owned()
        } else {
            format!("{margin}{line}")
        };
        format!("{}\n", line.trim_end())
    };
    let doc: String = doc.lines().enumerate().map(margin).collect();
    [before, doc.as_str(), after].concat()
}

/// Run the examples of `section` in `host`: the exit code, the tally and what
/// was said, without the folder.
fn doctests(
    scratch: &Scratch,
    host: &(&str, &str, &str, &str),
    section: &str,
    memory: &str,
) -> (Option<i32>, String, String) {
    let source = documented(host, section);
    let mut run = command(scratch, host.0, &source, &["--doctests", memory]);
    let (code, stdout, stderr) = finished(&mut run);
    let said = stderr.replace(&format!("{}/", scratch.0.display()), "");
    (code, stdout, said)
}

fn assert_passes(scratch: &Scratch, host: &(&str, &str, &str, &str), section: &str, count: usize) {
    for memory in ["--memory=gc", "--memory=arc"] {
        let tally = format!("doctests: {count} passed, 0 failed\n");
        let ran = doctests(scratch, host, section, memory);
        assert_eq!(
            ran,
            (Some(0), tally, String::new()),
            "{} {memory} {section}",
            host.0
        );
    }
}

#[test]
fn every_flavor_runs_beside_every_other_in_a_file_of_any_flavor() {
    let scratch = Scratch::new("example_flavors_all");
    let output = fence("output", "3");
    let twins: String = (0..TWINS.len()).map(|at| twin(at, "")).collect();
    let alone: String = (0..TWINS.len()).map(|at| twin(at, "") + &output).collect();
    for host in &HOSTS {
        assert_passes(&scratch, host, &[twins.as_str(), &output].concat(), 5);
        assert_passes(&scratch, host, &alone, 5);
    }
}

#[test]
fn a_twin_that_prints_something_else_fails_and_names_every_fence() {
    let scratch = Scratch::new("example_flavors_twin");
    let output = fence("output", "3");
    for (own, host) in HOSTS.iter().enumerate() {
        for wrong in [own, (own + 2) % TWINS.len()] {
            let after = |at: usize| if at == wrong { "!" } else { "" };
            let twins: String = (0..TWINS.len()).map(|at| twin(at, after(at))).collect();
            let label = |at: &usize| TWINS.get(*at).map_or("", |(label, _)| *label);
            let others: Vec<_> = (0..TWINS.len())
                .filter(|at| *at != wrong)
                .map(|at| format!("`{}`", label(&at)))
                .collect();
            let said = format!(
                "{}: add example {}: stdout mismatch\nexpected: \"3\\n\"\nactual: \"3!\\n\"\n\
                 The `{}` fence and {} show one example, so they must print the same output.\n",
                host.0,
                wrong + 1,
                label(&wrong),
                others.join(", ")
            );
            let ran = doctests(
                &scratch,
                host,
                &[twins.as_str(), &output].concat(),
                "--memory=gc",
            );
            let tally = "doctests: 4 passed, 1 failed\n".to_owned();
            assert_eq!(ran, (Some(1), tally, said));
        }
    }
}

#[test]
fn an_output_fence_belongs_to_the_example_or_twins_right_before_it() {
    let scratch = Scratch::new("example_flavors_own");
    let [host, ..] = &HOSTS;
    let (three, four) = (fence("output", "3"), fence("output", "3 and more"));
    let own = [
        twin(1, ""),
        three.clone(),
        twin(2, " and more"),
        four.clone(),
    ]
    .concat();
    assert_passes(&scratch, host, &own, 2);
    // Swapped, both are wrong, and neither has a fence it must agree with.
    let swapped = [twin(1, ""), four, twin(2, " and more"), three].concat();
    let (code, tally, said) = doctests(&scratch, host, &swapped, "--memory=gc");
    assert_eq!(
        (code, tally.as_str()),
        (Some(1), "doctests: 0 passed, 2 failed\n")
    );
    assert_eq!(
        said,
        "host.osp: add example 1: stdout mismatch\nexpected: \"3 and more\\n\"\nactual: \"3\\n\"\n\
         host.osp: add example 2: stdout mismatch\nexpected: \"3\\n\"\nactual: \"3 and more\\n\"\n"
    );
}

#[test]
fn a_label_that_names_no_flavor_keeps_the_files() {
    let scratch = Scratch::new("example_flavors_label");
    let output = fence("output", "3");
    for (at, host) in HOSTS.iter().enumerate() {
        let bare = twin(at, "").replace(TWINS.get(at).map_or("", |(label, _)| label), "osprey");
        assert_passes(&scratch, host, &[bare.as_str(), &output].concat(), 1);
        // The next flavor's code is no program of the file's flavor.
        let next = (at + 1) % TWINS.len();
        let other =
            twin(next, "").replace(TWINS.get(next).map_or("", |(label, _)| label), "osprey");
        let (code, tally, said) = doctests(
            &scratch,
            host,
            &[other.as_str(), &output].concat(),
            "--memory=gc",
        );
        assert_eq!(code, Some(1), "{}: {said}", host.0);
        assert_eq!(
            tally, "doctests: 0 passed, 1 failed\n",
            "{}: {said}",
            host.0
        );
    }
}

#[test]
fn an_example_whose_main_fails_is_a_failed_example() {
    let scratch = Scratch::new("example_flavors_main");
    let [_, ml, .., dart] = &HOSTS;
    let output = fence("output", "3");
    let status = |last: &str| {
        fence(
            "osprey-ml",
            &format!("main () =\n    print \"3\"\n    {last}"),
        )
    };
    assert_passes(&scratch, ml, &[status("0"), output.clone()].concat(), 1);
    let (code, tally, said) = doctests(
        &scratch,
        ml,
        &[status("7"), output.clone()].concat(),
        "--memory=gc",
    );
    assert_eq!(
        (code, tally.as_str()),
        (Some(1), "doctests: 0 passed, 1 failed\n")
    );
    assert!(
        said.starts_with("host.ospml: add example 1: example exited exit"),
        "{said}"
    );
    // An exception that nothing catches ends a Dart program with status 255.
    let thrown = "void main() {\n  print(add(1, 2));\n  throw StateError('no');\n}";
    for host in [ml, dart] {
        let section = [fence("osprey-dart", thrown), output.clone()].concat();
        let (code, tally, said) = doctests(&scratch, host, &section, "--memory=gc");
        assert_eq!(
            (code, tally.as_str()),
            (Some(1), "doctests: 0 passed, 1 failed\n")
        );
        assert!(said.contains("255"), "{}: {said}", host.0);
    }
}
