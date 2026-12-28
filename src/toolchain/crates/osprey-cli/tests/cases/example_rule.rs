//! A package shows how to call each of its exports [DOC-EXPORT-EXAMPLE-REQUIRED],
//! through the real CLI: one package written in all five flavors, where some
//! exports have an example and some do not.

use super::{finish, osprey, temp_dir, Out};
use std::path::{Path, PathBuf};

const PROJECT: &str = "[project]\nname = \"kit\"\nsource_roots = [\"src\"]\npython_sources = [\"src/py.py\"]\ntypescript_sources = [\"src/ts.ts\"]\ndart_sources = [\"src/da.dart\"]\ndefault_namespace = \"kit\"\n";
const PACKAGE: &str = "[package]\nname = \"@fixture/kit\"\nversion = \"1.0.0\"\n\n";

/// Each file has `twice` with an example and `thrice` without. The Default one
/// also has an empty example, a nested module, a type and an effect.
const SOURCES: [(&str, &str); 5] = [
    (
        "src/df.osp",
        r"namespace kit;
/// Default.
module Df {
    /// Twice.
    /// # Examples
    /// ```osprey
    /// print(twice(2))
    /// ```
    /// ```output
    /// 4
    /// ```
    export fn twice(x) = wrapMul(x, 2)
    /// Thrice.
    export fn thrice(x) = wrapMul(x, 3)
    /// Empty.
    /// # Examples
    /// ```osprey
    /// ```
    export fn hollow(x) = x
    /// Inner.
    export module Inner {
        /// One.
        export let one = 1
    }
    /// A size.
    export type Size = Small | Large
    /// Asks.
    export effect Ask {
        /// The answer.
        get: fn() -> int
    }
}
",
    ),
    (
        "src/ml.ospml",
        r"namespace kit

(** ML. *)
module Ml
    (** Twice.
    # Examples
    ```osprey
    print (Ml::twice 2)
    ```
    ```output
    4
    ```
    *)
    export twice x = wrapMul (x, 2)
    (** Thrice. *)
    export thrice x = wrapMul (x, 3)
",
    ),
    (
        "src/py.py",
        r#"# osprey: flavor=python
# osprey: namespace=kit
# osprey: module=Py
"""Python."""

__all__ = ["twice", "thrice"]


def twice(x):
    """Twice.

    # Examples
    ```osprey
    print(twice(2))
    ```
    ```output
    4
    ```
    """
    return wrapMul(x, 2)


def thrice(x):
    """Thrice."""
    return wrapMul(x, 3)
"#,
    ),
    (
        "src/ts.ts",
        r"// osprey: namespace=kit
// osprey: module=Ts

/**
 * TypeScript.
 */

/**
 * Twice.
 *
 * # Examples
 * ```osprey
 * print(twice(2))
 * ```
 * ```output
 * 4
 * ```
 */
export function twice(x) {
  return wrapMul(x, 2);
}

/** Thrice. */
export function thrice(x) {
  return wrapMul(x, 3);
}
",
    ),
    (
        "src/da.dart",
        r"// osprey: namespace=kit
// osprey: module=Da

/// Dart.
library;

/// Twice.
///
/// # Examples
/// ```osprey
/// main() {
///   print(twice(2));
/// }
/// ```
/// ```output
/// 4
/// ```
int twice(int x) => x * 2;

/// Thrice.
int thrice(int x) => x * 3;
",
    ),
];

/// What each flavor calls the comment an example belongs in.
const SLASHES: &str = "`///` doc comment";

/// Every export with no example: its file, line, column, name and comment.
const MISSING: [(&str, &str, &str, &str); 8] = [
    ("src/da.dart", "21:0", "function `Da::thrice`", SLASHES),
    ("src/df.osp", "14:14", "function `Df::thrice`", SLASHES),
    ("src/df.osp", "19:14", "function `Df::hollow`", SLASHES),
    ("src/df.osp", "23:15", "value `Df::Inner::one`", SLASHES),
    ("src/df.osp", "30:8", "operation `Df::Ask.get`", SLASHES),
    (
        "src/ml.ospml",
        "16:11",
        "function `Ml::thrice`",
        "`(** ... *)` doc comment",
    ),
    ("src/py.py", "23:0", "function `Py::thrice`", "docstring"),
    (
        "src/ts.ts",
        "24:7",
        "function `Ts::thrice`",
        "`/** ... */` doc comment",
    ),
];

fn kit(name: &str, manifest: &str) -> PathBuf {
    let root = temp_dir(name);
    assert!(std::fs::create_dir_all(root.join("src")).is_ok());
    assert!(std::fs::write(root.join("osprey.toml"), manifest).is_ok());
    for (file, text) in SOURCES {
        assert!(std::fs::write(root.join(file), text).is_ok());
    }
    root
}

/// `osprey . FLAGS` in the package's own folder.
fn run(root: &Path, flags: &[&str]) -> Out {
    let mut command = osprey();
    let _ = command.current_dir(root).arg(".").args(flags);
    finish(&mut command)
}

/// The whole report: each finding at `level`, under its file, and `tally` last.
/// The order of the files is the project's, not the rule's.
fn assert_reports(ran: &Out, level: &str, tally: &str) {
    let expected: Vec<_> = MISSING
        .iter()
        .map(|(file, at, export, comment)| (*file, format!("{at}  {level}: The exported {export} has no example. Add a `# Examples` section to its {comment} with an ```osprey block that uses it and an ```output block showing what it prints.")))
        .collect();
    let mut said = Vec::new();
    let mut under = "";
    let mut lines = ran
        .stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    assert_eq!(lines.next_back(), Some(tally), "{}", ran.stderr);
    for line in lines {
        let file = MISSING.iter().find(|(file, ..)| line.ends_with(file));
        match file {
            Some((file, ..)) => under = file,
            None => said.push((under, line.to_owned())),
        }
    }
    said.sort_by_key(|(file, _)| *file);
    assert_eq!(said, expected);
}

const DENIED: &str = "8 errors, 0 warnings (unexampled-export)";

#[test]
fn every_export_without_an_example_is_named_in_every_flavor() {
    let denied = format!("{PACKAGE}{PROJECT}\n[lints]\nunexampled-export = \"deny\"\n");
    let root = kit("example_rule_deny", &denied);
    for mode in ["--check", "--llvm", "--run", "--doctests"] {
        let ran = run(&root, &[mode]);
        assert_eq!(
            (ran.code, ran.stdout.as_str()),
            (Some(1), ""),
            "{mode}: {}",
            ran.stderr
        );
        assert_reports(&ran, "error", DENIED);
    }
    let default = format!("{PACKAGE}{PROJECT}");
    let root = kit("example_rule_default", &default);
    let ran = run(&root, &["--check"]);
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_reports(&ran, "warning", "8 warnings (unexampled-export)");
    assert_eq!(
        run(&root, &["--check", "--warnings-as-errors"]).code,
        Some(1)
    );
}

#[test]
fn an_application_and_a_package_that_allows_it_hear_nothing() {
    let allowed = format!("{PACKAGE}{PROJECT}\n[lints]\nunexampled-export = \"allow\"\n");
    for (name, manifest) in [("app", PROJECT), ("allow", &allowed)] {
        let root = kit(&format!("example_rule_{name}"), manifest);
        let ran = run(&root, &["--check", "--warnings-as-errors"]);
        assert_eq!((ran.code, ran.stderr.trim()), (Some(0), ""), "{name}");
    }
}

/// The rule asks that an example is there; the doctest harness runs each one.
#[test]
fn an_example_that_is_wrong_satisfies_the_rule_and_fails_the_doctests() {
    let root = kit("example_rule_wrong", PROJECT);
    let ran = run(&root, &["--doctests"]);
    // The empty example in `hollow` compiles, as nothing does.
    assert_eq!(
        (ran.code, ran.stdout.as_str()),
        (Some(0), "doctests: 6 passed, 0 failed\n"),
        "{}",
        ran.stderr
    );
    let denied = format!("{PACKAGE}{PROJECT}\n[lints]\nunexampled-export = \"deny\"\n");
    let manifest = root.join("osprey.toml");
    for (at, (file, text)) in SOURCES.into_iter().enumerate() {
        let wrong = text.replacen("4\n", "5\n", 1);
        assert_ne!(wrong, text, "{file}");
        assert!(std::fs::write(root.join(file), wrong).is_ok());
        assert!(std::fs::write(&manifest, PROJECT).is_ok());
        let ran = run(&root, &["--doctests"]);
        let tally = format!("doctests: {} passed, {} failed\n", 5 - at, at + 1);
        assert_eq!(
            (ran.code, ran.stdout),
            (Some(1), tally),
            "{file}: {}",
            ran.stderr
        );
        assert_eq!(
            ran.stderr.matches("stdout mismatch").count(),
            at + 1,
            "{}",
            ran.stderr
        );
        assert!(std::fs::write(&manifest, &denied).is_ok());
        assert_reports(&run(&root, &["--check"]), "error", DENIED);
    }
}
