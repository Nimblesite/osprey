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

const PURE_CONSTANTS_LIB: &str = r#"
namespace app

module Consts
    export type GBox T =
        item : T

    export type Entry =
        tag : string
        count : int

    export base = Entry (tag = "k", count = 1)
    export greeting = "hello " + "world"
    export formatted = "tag=${base.tag}"
    export indexed =
        nums = [10, 20]
        first = nums[0]
        { tag = "blk", value = first }
    export updated = base(count = 2)
    export baseCount = base.count
    export polyBlock =
        empty = []
        empty
    export genericDefault = GBox (item = 1)
    export bumpedBox () = genericDefault(item = 2)
"#;

const PURE_CONSTANTS_MAIN: &str = r#"
namespace app;
import app::Consts::{greeting, formatted, indexed, updated, baseCount, polyBlock, bumpedBox}

fn main() = {
    let a = greeting
    let b = formatted
    let c = indexed
    let d = updated
    let e = baseCount
    let empty: List<int> = polyBlock
    let g = bumpedBox()
    print("${a}|${b}|${c.tag}:${c.value ?: 0}|${d.count}|${e}|${listLength(empty)}|${g.item}")
}
"#;

#[test]
fn pure_block_interpolated_and_inlined_record_update_constants_assemble() {
    let sources = [
        parsed("src/consts.ospml", Flavor::Ml, PURE_CONSTANTS_LIB),
        parsed("src/main.osp", Flavor::Default, PURE_CONSTANTS_MAIN),
    ];
    assembles_cleanly(&config("src/main.osp"), &sources);
}

const IMPURE_BLOCK_CONSTANTS_LIB: &str = r#"
namespace app

module Impure
    export mutBlock =
        mut x = 1
        x
    export effectBlock =
        _ = print "side"
        1
"#;

const IMPURE_BLOCK_CONSTANTS_MAIN: &str = r#"
namespace app;
import app::Impure::{mutBlock, effectBlock}

fn main() = print("${mutBlock}|${effectBlock}")
"#;

#[test]
fn impure_block_constants_are_rejected_as_module_initializers() {
    let sources = [
        parsed("src/impure.ospml", Flavor::Ml, IMPURE_BLOCK_CONSTANTS_LIB),
        parsed("src/main.osp", Flavor::Default, IMPURE_BLOCK_CONSTANTS_MAIN),
    ];
    let assembled = assemble(&config("src/main.osp"), &sources);
    assert!(assembled.is_err(), "impure blocks must fail: {assembled:?}");
}

const FN_TYPE_REWRITE_DOMAIN: &str = r"
namespace app

module Domain
    export type Item =
        value : int
    export effect Tick
        ping : Unit => int
";

const FN_TYPE_REWRITE_MAIN: &str = r#"
namespace app;
import app::Domain::{Item, Tick}

type Registry = {
    combine: Option<fn(Item, List<Item>) -> Item>,
    make: Option<fn() -> Item>,
    ticking: fn(Item) -> Item !Tick
}

fn emptyRegistry() -> Registry = Registry {
    combine: None,
    make: None,
    ticking: fn(item: Item) => {
        let _ = perform Tick.ping()
        item
    }
}

fn main() = {
    let r = emptyRegistry()
    let has = match r.make {
        Some { value: _ } => 1
        None => 0
    }
    print("${has}")
}
"#;

#[test]
fn generic_function_type_fields_rewrite_cross_module_types() {
    let sources = [
        parsed("src/domain.ospml", Flavor::Ml, FN_TYPE_REWRITE_DOMAIN),
        parsed("src/main.osp", Flavor::Default, FN_TYPE_REWRITE_MAIN),
    ];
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
