//! [PROOF-COVERAGE-UNITS] A Rust crate is every function its module tree
//! reaches, without its tests.

use super::common::{field, fixture, function, functions, json, run, MEASURE};

const LIB_RS: &str = r#"//! demo
mod util;
#[path = "odd_place.rs"]
mod moved;
pub mod outer {
    pub mod inner;
    pub fn shallow() -> u8 {
        1
    }
}
#[cfg(test)]
mod tests;
#[cfg(all(test, unix))]
mod unix_tests;
#[cfg(not(test))]
pub fn only_outside_tests() -> u8 { 2 }

pub struct S;
impl S {
    /// doc
    #[must_use]
    pub fn method(&self) -> u8 {
        // comment
        let inner = || 3;

        inner()
    }
}
pub trait T {
    fn required(&self);
    fn provided(&self) -> u8 {
        4
    }
}
#[test]
fn a_test() {}
#[cfg(test)]
impl S {
    fn test_helper() {}
}
"#;

#[test]
fn rust_crate_walks_the_module_tree_and_skips_test_code() {
    let repo = fixture(&[
        ("scripts/proof/compiled-proofs.txt", ""),
        ("crates/demo/Cargo.toml", "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n\n[dependencies]\nname-like = \"1\"\n"),
        ("crates/demo/src/lib.rs", LIB_RS),
        ("crates/demo/src/util.rs", "pub fn helper() -> u8 { 5 }\nmod deeper;\n"),
        ("crates/demo/src/util/deeper.rs", "pub fn deep() {}\n"),
        ("crates/demo/src/odd_place.rs", "pub fn moved_fn() {}\n"),
        ("crates/demo/src/outer/inner.rs", "pub fn inner_fn() {}\n"),
        ("crates/demo/src/tests.rs", "this is not rust {\n"),
        ("crates/demo/src/orphan.rs", "pub fn orphan() {}\n"),
        ("crates/demo/src/bin/tool/main.rs", "mod helpers;\nfn main() {\n    helpers::go();\n}\n"),
        ("crates/demo/src/bin/tool/helpers.rs", "pub fn go() {}\n"),
        ("crates/demo/src/bin/single.rs", "#[path = \"../util.rs\"]\nmod shared;\nfn main() {}\n"),
        ("crates/demo/build.rs", "fn main() {}\n"),
        ("crates/demo/tests/e2e.rs", "#[test]\nfn e2e() {}\n"),
    ]);
    let report = json(&run(MEASURE, &repo, &["rust", "crates/demo"]));
    assert_eq!(field(&report, "unit"), "demo");
    assert_eq!(field(&report, "kind"), "rust");
    assert_eq!(function(&report, "outer::shallow"), (3, Vec::new()));
    assert_eq!(
        function(&report, "only_outside_tests"),
        (1, Vec::new()),
        "cfg(not(test)) is product code"
    );
    assert_eq!(
        function(&report, "S::method"),
        (4, Vec::new()),
        "no doc, attribute, comment or blank lines"
    );
    assert_eq!(function(&report, "T::provided"), (3, Vec::new()));
    for (name, lines) in [
        ("util::helper", 1),
        ("util::deeper::deep", 1),
        ("moved::moved_fn", 1),
        ("outer::inner::inner_fn", 1),
        ("helpers::go", 1),
    ] {
        assert_eq!(function(&report, name).0, lines, "{name}");
    }
    let outside: Vec<u64> = field(&report, "functions")
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| {
            field(f, "name") == "(outside functions)"
                && field(f, "file") == "crates/demo/src/lib.rs"
        })
        .filter_map(|f| field(f, "lines").as_u64())
        .collect();
    assert_eq!(
        outside,
        [14],
        "types, attributes, modules and braces are code; tests are not"
    );
    let names: Vec<String> = functions(&report).into_iter().map(|f| f.0).collect();
    assert_eq!(
        names.iter().filter(|n| *n == "main").count(),
        3,
        "two bins and build.rs: {names:?}"
    );
    assert_eq!(
        names.iter().filter(|n| n.ends_with("helper")).count(),
        1,
        "util.rs, reached twice, is counted once: {names:?}"
    );
    for absent in ["T::required", "a_test", "S::test_helper", "orphan", "e2e"] {
        assert!(
            !names.iter().any(|n| n == absent),
            "{absent} must not be counted: {names:?}"
        );
    }
    assert_eq!(
        field(&report, "verified_lines"),
        0,
        "no gate proves Rust source"
    );
    assert_eq!(field(&report, "basis_points"), 0);
    let files: Vec<String> = field(&report, "functions")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| field(f, "file").as_str().map(str::to_owned))
        .collect();
    assert!(
        files.contains(&"crates/demo/src/outer/inner.rs".to_owned()),
        "{files:?}"
    );
    let broken = fixture(&[
        ("scripts/proof/compiled-proofs.txt", ""),
        ("c/Cargo.toml", "[package]\nname = \"c\"\n"),
        ("c/src/lib.rs", "mod gone;\n"),
    ]);
    let missing = run(MEASURE, &broken, &["rust", "c"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("no file for mod gone"));
}
