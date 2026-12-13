//! State-cell isolation and flavor-conflict loading errors.

use super::support;

use osprey_ast::{Expr, ModuleKind, Stmt, SymbolPath, Visibility};
use osprey_project::{assemble, load};
use support::{ast, config, function, handler, item, path, state_module};

#[test]
fn state_cell_cannot_escape_its_owning_module() {
    let mut counter = state_module(
        "Counter",
        Expr::Integer(0),
        Vec::new(),
        handler("CounterFx", path(&["Counter", "count"])),
    );
    if let Stmt::Module { body, .. } = &mut counter
        && let Some(first) = body.first_mut()
    {
        first.visibility = Visibility::Exported;
    }
    let leak_module = Stmt::Module {
        path: SymbolPath::single("Other"),
        kind: ModuleKind::Plain,
        signature: None,
        body: vec![item(
            Visibility::Exported,
            function("steal", path(&["Counter", "count"])),
        )],
        doc: None,
        position: None,
        inner_doc: None,
    };
    let result = assemble(
        &config("src/state.osp"),
        &[ast("src/state.osp", vec![counter, leak_module])],
    );
    assert!(result.is_err(), "escaping state cell must fail: {result:?}");
    if let Err(errors) = result {
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("cannot escape its owning module")),
            "expected escape error, got: {errors:?}"
        );
    }
}

#[test]
fn load_project_reports_flavor_conflict_marker() {
    let dir = std::env::temp_dir().join(format!(
        "osprey_project_flavor_conflict_{}",
        std::process::id()
    ));
    drop(std::fs::remove_dir_all(&dir));
    let src = dir.join("src");
    assert!(std::fs::create_dir_all(&src).is_ok());
    assert!(std::fs::write(
        dir.join("osprey.toml"),
        "[project]\nname = \"app\"\nentry = \"src/main.osp\"\n"
    )
    .is_ok());
    assert!(std::fs::write(
        src.join("main.osp"),
        "// osprey: flavor=ml\nmain () = print \"hi\"\n"
    )
    .is_ok());
    let loaded = load(&dir);
    drop(std::fs::remove_dir_all(&dir));
    assert!(loaded.is_err(), "flavor conflict must fail: {loaded:?}");
    if let Err(errors) = loaded {
        assert!(
            errors.iter().any(|e| e.message.contains("flavor")),
            "expected flavor conflict diagnostic, got: {errors:?}"
        );
    }
}
