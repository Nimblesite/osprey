//! [MODULES-HOST-SOURCE]: `[project].host` names one source besides the entry whose file scope may
//! hold handler-owned cells, so an application's `main` can stand in its own file while the host
//! that answers events after `main` returns keeps state. Nothing else of the entry moves with it.
use super::support;

use osprey_ast::Stmt;
use osprey_project::{assemble, ProjectConfig, SourceFile};
use osprey_syntax::Flavor;
use std::path::PathBuf;
use support::{config, parsed};

const HOST: &str = "namespace app\n\
effect Keep\n    keep : int => Unit\n\
mut live = 0\n\
bump n =\n    handle Keep\n        keep value => live := value\n    perform Keep.keep n\n    live\n";

fn hosted(entry: &str) -> ProjectConfig {
    ProjectConfig {
        host: Some(PathBuf::from("host.ospml")),
        ..config(entry)
    }
}

fn host() -> SourceFile {
    parsed("host.ospml", Flavor::Ml, HOST)
}

fn statements(config: &ProjectConfig, sources: &[SourceFile]) -> Vec<Stmt> {
    let outcome = assemble(config, sources);
    assert!(
        outcome.is_ok(),
        "the hosted project must assemble: {:?}",
        outcome.err()
    );
    outcome.map_or_else(|_| Vec::new(), |project| project.program.statements)
}

fn rejects(config: &ProjectConfig, sources: &[SourceFile], message: &str) {
    let errors = assemble(config, sources).err().unwrap_or_default();
    assert!(
        errors.iter().any(|error| error.message.contains(message)),
        "expected `{message}`, got {errors:?}"
    );
}

const MAINS: [(&str, Flavor, &str); 4] = [
    (
        "main.ospml",
        Flavor::Ml,
        "namespace app\nmain () = bump 2\n",
    ),
    (
        "main.osp",
        Flavor::Default,
        "namespace app;\nfn main() = bump(2)\n",
    ),
    (
        "main.py",
        Flavor::Python,
        "# osprey: namespace=app\ndef main():\n    return bump(2)\n",
    ),
    (
        "main.dart",
        Flavor::Dart,
        "// osprey: namespace=app\nvoid main() => bump(2);\n",
    ),
];

/// `main` is in the application's file, in every flavor, and the host's cell comes before every function.
#[test]
fn main_stands_in_the_application_and_the_cell_in_its_host() {
    for (name, flavor, text) in MAINS {
        let program = statements(&hosted(name), &[parsed(name, flavor, text), host()]);
        let first = |wanted: fn(&Stmt) -> bool| program.iter().position(wanted);
        let cell = first(|s| matches!(s, Stmt::Let { name, mutable: true, .. } if name == "live"));
        let function = first(|s| matches!(s, Stmt::Function { .. }));
        let main = first(|s| matches!(s, Stmt::Function { name, .. } if name == "main"));
        assert!(cell.is_some() && cell < function, "{name}: {program:?}");
        assert!(main.is_some(), "{name}: its `main` is the program's");
    }
}

/// Without the manifest key the same project is refused, as it was before.
#[test]
fn an_undeclared_host_holds_no_cell() {
    let main = parsed(
        "main.ospml",
        Flavor::Ml,
        "namespace app\nmain () = bump 2\n",
    );
    rejects(
        &config("main.ospml"),
        &[main, host()],
        "namespace-level `mut` is forbidden",
    );
}

fn main_source() -> SourceFile {
    parsed(
        "main.ospml",
        Flavor::Ml,
        "namespace app\nmain () = bump 2\n",
    )
}

/// A third source gains nothing from the host.
#[test]
fn only_the_host_gains_cells() {
    let text = "namespace app\nmut hidden = 0\n";
    rejects(
        &hosted("main.ospml"),
        &[
            main_source(),
            host(),
            parsed("third.ospml", Flavor::Ml, text),
        ],
        "namespace-level `mut` is forbidden",
    );
}

/// The host may hold cells, and still no `main`.
#[test]
fn a_host_holds_no_main() {
    let text = format!("{HOST}main () = 0\n");
    rejects(
        &hosted("main.ospml"),
        &[main_source(), parsed("host.ospml", Flavor::Ml, &text)],
        "namespace-level `main` is only allowed in the selected entry source",
    );
}

/// The application cannot assign its host's cell, from a function or from `main`.
#[test]
fn the_application_cannot_assign_the_hosts_cell() {
    for text in [
        "namespace app\nset n =\n    handle Keep\n        keep value => live := value\n    perform Keep.keep n\nmain () = set 2\n",
        "namespace app\nlive := 7\n",
    ] {
        rejects(
            &hosted("main.ospml"),
            &[parsed("main.ospml", Flavor::Ml, text), host()],
            "cannot assign to module declaration `live`",
        );
    }
}

/// A cell keeps its own name in the program, so the entry and the host cannot each have one of it.
#[test]
fn two_cells_of_one_name_are_rejected() {
    let main = "namespace other\nmut live = 1\nmain () = app::bump 2\n";
    rejects(
        &hosted("main.ospml"),
        &[parsed("main.ospml", Flavor::Ml, main), host()],
        "state cell `live` is declared by both the entry and its host",
    );
}

/// A host that is no source of the project is a mistake in the manifest.
#[test]
fn a_host_that_is_not_there_is_reported() {
    let main = parsed("main.ospml", Flavor::Ml, "namespace app\nmain () = 0\n");
    rejects(
        &hosted("main.ospml"),
        &[main],
        "host source `host.ospml` was not found",
    );
}
