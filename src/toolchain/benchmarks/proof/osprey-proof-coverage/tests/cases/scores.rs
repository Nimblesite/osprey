//! [PROOF-COVERAGE-SCORES] The scores never mix, every project belongs to one
//! total, and a model, an example program or a proof for picked inputs never
//! raises one.

use osprey_proof_coverage::figures::{projects, text, totals, Figure, BUILT, IR};
use osprey_proof_coverage::report::{Function, Kind, Report};

use osprey_proof_coverage::units::relative;
use std::path::Path;

use super::common::fixture;

const GENERATED: &str = "generated from a.lean, AProofs.lean";
const GATE: &str = "arc-ir-lean";

fn unit(name: &str, kind: Kind, functions: Vec<Function>) -> Report {
    Report::new(name.to_owned(), kind, functions)
}

fn function(name: &str, file: &str, lines: u64, proof: Option<&str>) -> Function {
    let proofs = proof.into_iter().map(str::to_owned).collect();
    Function::new(name.to_owned(), file, lines, proofs)
}

/// A runtime on disk: `a.c` reads its own header, `one.h`, which nothing else
/// reads, and `both.h`, which `b.c` reads too. No file includes `lone.h`.
fn runtime(functions: Vec<Function>) -> Report {
    let dir = fixture(&[
        ("rt/a.c", "#include \"a.h\"\n#include \"one.h\"\n"),
        ("rt/a.h", "#include \"both.h\"\n"),
        ("rt/b.c", "#include \"both.h\"\n#include \"a.h\"\n"),
        ("rt/one.h", ""),
        ("rt/both.h", ""),
        ("rt/lone.h", ""),
    ]);
    let at = |file: &str| relative(Path::new(""), &dir.join("rt").join(file));
    let placed = functions
        .into_iter()
        .map(|f| Function {
            file: at(&f.file),
            ..f
        })
        .collect();
    unit(&relative(Path::new(""), &dir.join("rt")), Kind::C, placed)
}

/// `(kind, name, score, proven, total)` of every figure.
fn rows(figures: &[Figure]) -> Vec<(&str, &str, &str, u64, u64)> {
    figures
        .iter()
        .map(|f| (f.kind.as_str(), f.name.as_str(), f.score, f.proven, f.total))
        .collect()
}

fn measured(reports: &[Report], nodes: &[&str]) -> Vec<Figure> {
    let nodes: Vec<String> = nodes.iter().map(|n| (*n).to_owned()).collect();
    projects(reports, &nodes).unwrap_or_default()
}

#[test]
fn each_total_is_the_sum_of_its_projects_and_of_nothing_else() {
    let reports = [
        unit(
            "one",
            Kind::Rust,
            vec![
                function("f", "f", 30, Some(GENERATED)),
                function("g", "g", 70, None),
            ],
        ),
        unit("two", Kind::Rust, vec![function("f", "f", 100, None)]),
        unit(
            "src/osprey/packages/bounded",
            Kind::Osprey,
            vec![function("f", "f", 5, Some(GENERATED))],
        ),
        unit(
            "src/osprey/packages/ferroui",
            Kind::Osprey,
            vec![function("f", "f", 45, None)],
        ),
        unit(
            "vscode-extension",
            Kind::Editor,
            vec![function("f.ts", "f.ts", 9, None)],
        ),
        unit(
            "language features",
            Kind::Feature,
            vec![
                function("Expr.If", "src/toolchain/schemas/ast.td", 1, None),
                function("+ int", "operators", 1, Some(GATE)),
                function("builtin intDiv", "built-ins", 1, None),
            ],
        ),
        unit(
            "p (--memory=arc)",
            Kind::Ir,
            vec![
                function("main", "p", 8, Some(GATE)),
                function("x", "p", 2, None),
            ],
        ),
        runtime(vec![
            function("f", "a.c", 900, Some(GATE)),
            function("g", "a.c", 1, None),
        ]),
    ];
    let all = measured(&reports, &[]);
    assert_eq!(
        rows(&all),
        [
            ("rust", "one", BUILT, 30, 100),
            ("rust", "two", BUILT, 0, 100),
            ("packages", "bounded", BUILT, 5, 5),
            ("ferroui", "ferroui", BUILT, 0, 45),
            ("editor", "vscode-extension", BUILT, 0, 9),
            ("language_features", "constructs", IR, 0, 1),
            ("language_features", "operators", IR, 1, 1),
            ("language_features", "builtins", IR, 0, 1),
            ("example_programs", "p (--memory=arc)", IR, 8, 10),
            ("c_runtime", "a", BUILT, 0, 2),
            ("c_runtime", "a", IR, 1, 2),
        ],
        "a runtime function counts once, however long it is"
    );
    let sums = totals(&all);
    assert_eq!(
        rows(&sums),
        [
            ("scores", "compiler", BUILT, 30, 200),
            ("scores", "packages", BUILT, 5, 50),
            ("scores", "editor", BUILT, 0, 9),
            ("scores", "language_features", IR, 1, 3),
            ("scores", "c_runtime", BUILT, 0, 2),
            ("scores", "c_runtime", IR, 1, 2),
        ],
        "an example program is in no total"
    );
    assert!(
        sums.iter().all(|t| t.names.is_empty()),
        "names stay with their project"
    );
    let shown = text(&all, &reports);
    for line in [
        "COMPILER, correct by construction: 30 of 200 lines, 15.00%",
        "C RUNTIME, correct by construction: 0 of 2 functions, 0.00%",
        "C RUNTIME, IR to Lean, for every input: 1 of 2 functions, 50.00%",
        "LANGUAGE FEATURES, IR to Lean, for every input: 1 of 3 features, 33.33%",
        "  example programs: 1 functions proven in 1 programs",
    ] {
        assert!(shown.lines().any(|l| l == line), "{line} in:\n{shown}");
    }
}

#[test]
fn a_kind_of_proof_raises_only_its_own_score() {
    let picked = Function {
        picked: vec![GATE.to_owned()],
        ..function("picked", "a.c", 1, None)
    };
    let runtime = runtime(vec![
        function("built", "a.c", 1, Some(GENERATED)),
        function("read", "a.c", 1, Some(GATE)),
        function("read", "a.c", 1, Some(GATE)),
        function("#define MAKE", "a.c", 5, None),
        picked,
    ]);
    let crates = unit("one", Kind::Rust, vec![function("f", "f", 9, Some(GATE))]);
    let all = measured(&[runtime.clone(), crates], &[]);
    assert_eq!(
        rows(&all),
        [
            ("c_runtime", "a", BUILT, 1, 4),
            ("c_runtime", "a", IR, 2, 4),
            ("rust", "one", BUILT, 0, 9)
        ],
        "a macro is no function, and picked inputs stay in the total unproven"
    );
    let names: Vec<&[String]> = all.iter().map(|f| f.names.as_slice()).collect();
    assert_eq!(
        names,
        [&[][..], &["read".to_owned()][..], &[][..]],
        "each name once"
    );
    assert!(text(&all, &[runtime]).contains("only for inputs somebody picked: 1"));
}

#[test]
fn every_c_function_belongs_to_exactly_one_library() {
    let files = ["a.c", "a.h", "one.h", "b.c", "both.h", "lone.h"];
    let reports = [runtime(
        files
            .iter()
            .map(|f| function(f, f, 1, Some(GATE)))
            .collect(),
    )];
    let read = |nodes: &[&str]| -> Vec<(String, Vec<String>)> {
        measured(&reports, nodes)
            .into_iter()
            .filter(|f| f.score == IR)
            .map(|f| (f.name, f.names))
            .collect()
    };
    let owned = |rows: &[(&str, &[&str])]| -> Vec<(String, Vec<String>)> {
        rows.iter()
            .map(|(name, files)| {
                (
                    (*name).to_owned(),
                    files.iter().map(|f| (*f).to_owned()).collect(),
                )
            })
            .collect()
    };
    assert_eq!(
        read(&[]),
        owned(&[
            ("a", &["a.c", "a.h", "one.h"]),
            ("b", &["b.c"]),
            ("shared_headers", &["both.h", "lone.h"])
        ]),
        "its own header, the only library that includes it, or else shared"
    );
    assert_eq!(
        read(&["both", "empty"]),
        owned(&[
            ("a", &["a.c", "a.h", "one.h"]),
            ("b", &["b.c"]),
            ("both", &["both.h"]),
            ("empty", &[]),
            ("shared_headers", &["lone.h"])
        ]),
        "a node may be one header, and a node with no function still states its 0"
    );
}
