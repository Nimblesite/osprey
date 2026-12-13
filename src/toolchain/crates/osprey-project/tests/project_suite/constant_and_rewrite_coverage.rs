//! Active project-assembly coverage for constant hoisting/purity ([MODULES-INIT]),
//! generic function-type text rewriting, record updates on inlined constants
//! ([TYPE-RECORD-UPDATE]), state-cell module isolation ([MODULES-STATE]), and
//! flavor-conflict loading errors.

use super::support;

use osprey_ast::{Expr, ModuleKind, Stmt, SymbolPath, Visibility};
use osprey_project::{assemble, load};
use osprey_syntax::Flavor;
use support::{
    assembles_cleanly, ast, config, function, handler, item, parsed, path, state_module,
};

fn ml_and_default(
    lib_path: &str,
    lib_src: &str,
    main_src: &str,
) -> [osprey_project::SourceFile; 2] {
    [
        parsed(lib_path, Flavor::Ml, lib_src),
        parsed("src/main.osp", Flavor::Default, main_src),
    ]
}

#[test]
fn pure_block_interpolated_and_inlined_record_update_constants_assemble() {
    let sources = ml_and_default(
        "src/consts.ospml",
        concat!(
            "namespace app\n\nmodule Consts\n",
            "    export type GBox T =\n        item : T\n",
            "    export type Entry =\n        tag : string\n        count : int\n",
            "    export base = Entry (tag = \"k\", count = 1)\n",
            "    export greeting = \"hello \" + \"world\"\n",
            "    export formatted = \"tag=${base.tag}\"\n",
            "    export indexed =\n        nums = [10, 20]\n        first = nums[0]\n",
            "        { tag = \"blk\", value = first }\n",
            "    export updated = base(count = 2)\n",
            "    export baseCount = base.count\n",
            "    export polyBlock =\n        empty = []\n        empty\n",
            "    export genericDefault = GBox (item = 1)\n",
            "    export bumpedBox () = genericDefault(item = 2)\n",
        ),
        concat!(
            "namespace app;\n",
            "import app::Consts::{greeting, formatted, indexed, updated, baseCount, polyBlock, bumpedBox}\n",
            "fn main() = {\n",
            "    let empty: List<int> = polyBlock\n",
            "    let c = indexed\n",
            "    let d = updated\n",
            "    let g = bumpedBox()\n",
            "    print(\"${greeting}|${formatted}|${c.tag}:${c.value ?: 0}|${d.count}|${baseCount}|${listLength(empty)}|${g.item}\")\n",
            "}\n",
        ),
    );
    assembles_cleanly(&config("src/main.osp"), &sources);
}

#[test]
fn impure_block_constants_are_rejected_as_module_initializers() {
    let sources = ml_and_default(
        "src/impure.ospml",
        concat!(
            "namespace app\n\nmodule Impure\n",
            "    export mutBlock =\n        mut x = 1\n        x\n",
            "    export effectBlock =\n        _ = print \"side\"\n        1\n",
        ),
        "namespace app;\nimport app::Impure::{mutBlock, effectBlock}\nfn main() = print(\"${mutBlock}|${effectBlock}\")\n",
    );
    let assembled = assemble(&config("src/main.osp"), &sources);
    assert!(assembled.is_err(), "impure blocks must fail: {assembled:?}");
}

#[test]
fn generic_function_type_fields_rewrite_cross_module_types() {
    let sources = ml_and_default(
        "src/domain.ospml",
        concat!(
            "namespace app\n\nmodule Domain\n",
            "    export type Item =\n        value : int\n",
            "    export effect Tick\n        ping : Unit => int\n",
        ),
        concat!(
            "namespace app;\nimport app::Domain::{Item, Tick}\n",
            "type Registry = { combine: Option<fn(Item, List<Item>) -> Item>, make: Option<fn() -> Item>, ticking: fn(Item) -> Item !Tick }\n",
            "fn emptyRegistry() -> Registry = Registry { combine: None, make: None, ticking: fn(item: Item) => { let _ = perform Tick.ping()\n item } }\n",
            "fn main() = {\n",
            "    let has = match emptyRegistry().make { Some { value: _ } => 1\n None => 0 }\n",
            "    print(\"${has}\")\n}\n",
        ),
    );
    assembles_cleanly(&config("src/main.osp"), &sources);
}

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
