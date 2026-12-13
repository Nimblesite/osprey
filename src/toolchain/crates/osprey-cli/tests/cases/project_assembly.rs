//! Mixed-flavor project initializers and type rewriting.

use super::{checked, run_in, temp_project, TestResult};
use std::fs;
use std::path::Path;

const CONSTANTS: &str = r#"namespace app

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

const CONSTANT_ENTRY: &str = r#"namespace app;
import app::Consts::{greeting, formatted, indexed, updated, baseCount, polyBlock, bumpedBox}
fn main() = {
    let empty: List<int> = polyBlock
    let c = indexed
    let d = updated
    let g = bumpedBox()
    print("${greeting}|${formatted}|${c.tag}:${c.value ?: 0}|${d.count}|${baseCount}|${listLength(empty)}|${g.item}")
}
"#;

const DOMAIN: &str = "namespace app\n\nmodule Domain\n    export type Item =\n        value : int\n    export effect Tick\n        ping : Unit => int\n";
const REGISTRY_ENTRY: &str = r#"namespace app;
import app::Domain::{Item, Tick}
type Registry = { combine: Option<fn(Item, List<Item>) -> Item>, make: Option<fn() -> Item>, ticking: fn(Item) -> Item !Tick }
fn emptyRegistry() -> Registry = Registry { combine: None, make: None, ticking: fn(item: Item) => { let _ = perform Tick.ping()
 item } }
fn main() = {
    let has = match emptyRegistry().make { Some { value: _ } => 1
 None => 0 }
    print("${has}")
}
"#;

const IMPURE: &str = r#"namespace app

module Impure
    export mutBlock =
        mut x = 1
        x
    export effectBlock =
        _ = print "side"
        1
"#;

#[test]
fn mixed_flavor_initializers_and_function_types_run_through_the_project_cli() -> TestResult {
    let (root, _) = temp_project("project_assembly");
    let sources = root.join("src");
    fs::create_dir(&sources)?;
    fs::write(
        root.join("osprey.toml"),
        "[project]\nname = \"app\"\nentry = \"src/main.osp\"\n",
    )?;
    fs::write(sources.join("consts.ospml"), CONSTANTS)?;
    fs::write(sources.join("domain.ospml"), DOMAIN)?;
    assert_project_output(&root, CONSTANT_ENTRY, "hello world|tag=k|blk:10|2|1|0|2\n")?;
    assert_project_output(&root, REGISTRY_ENTRY, "0\n")?;
    fs::write(sources.join("impure.ospml"), IMPURE)?;
    fs::write(
        sources.join("main.osp"),
        r#"namespace app;
import app::Impure::{mutBlock, effectBlock}
fn main() = print("${mutBlock}|${effectBlock}")
"#,
    )?;
    let rejected = run_in(&root, &[".", "--run"]);
    assert_eq!(rejected.code, Some(1), "{}", rejected.stderr);
    assert!(rejected.stdout.is_empty(), "{}", rejected.stdout);
    for constant in ["mutBlock", "effectBlock"] {
        let diagnostic =
            format!("initializer for `app::Impure::{constant}` must be a compile-time constant");
        assert!(rejected.stderr.contains(&diagnostic), "{}", rejected.stderr);
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

fn assert_project_output(root: &Path, source: &str, expected: &str) -> TestResult {
    fs::write(root.join("src/main.osp"), source)?;
    for memory in ["--memory=gc", "--memory=arc"] {
        let output = checked(run_in(root, &[".", "--run", memory]));
        assert_eq!(output.stdout, expected, "{memory}");
    }
    Ok(())
}
