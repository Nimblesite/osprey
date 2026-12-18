//! Dart `///` and `/** ... */` doc comments parse through the shared doc-comment
//! parser (#692), populating `# Parameters`, `# Returns`, `# Examples` and
//! ```` ```output ```` blocks so Dart packages pass `unexampled-export` and
//! execute their examples under `osprey --doctests`.
//! Implements [FLAVOR-DART-DOCS], [DOC-EXPORT-EXAMPLE-REQUIRED], [DOC-DOCTEST-HARNESS].

use std::path::Path;
use std::process::Command;

const MANIFEST: &str = "[project]
name = \"probe_pkg\"
source_roots = [\"lib\"]
dart_sources = [\"lib/mod.dart\"]

[package]
name = \"@osprey/probe-pkg\"
license = \"MIT\"
summary = \"Dart doc examples\"
";

const CLEAN_MOD: &str = "// osprey: namespace=probe_pkg
// osprey: module=Mod

/// Probe module docs.
///
/// Extra module prose.

/// Adds one to `x`.
///
/// Preserves indented code inside examples.
///
/// # Parameters
/// - x: the input number
///
/// # Returns
/// one more than `x`
///
/// # Examples
/// ```osprey
/// main() {
///   final out = addOne(41);
///   print(out);
/// }
/// ```
/// ```output
/// 42
/// ```
int addOne(int x) => x + 1;

/**
 * Multiplies two integers.
 *
 * # Examples
 * ```osprey
 * main() {
 *   print(times(6, 7));
 * }
 * ```
 * ```output
 * 42
 * ```
 */
int times(int a, int b) => a * b;

/// A named label with a Dart core `Uri` helper.
class Label {
  /// The label text.
  final String text;

  /// Creates a label for [text].
  const Label(this.text);

  /// Formats [text] with a parsed path segment.
  ///
  /// # Examples
  /// ```osprey
  /// main() {
  ///   final host = Uri.parse('https://ospreylang.dev/docs').host;
  ///   print(Label(host).banner());
  /// }
  /// ```
  /// ```output
  /// [ospreylang.dev]
  /// ```
  String banner() => '[' + text + ']';
}
";

fn run_osprey(args: &[&str]) -> std::io::Result<(bool, String)> {
    let output = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .args(args)
        .output()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    Ok((output.status.success(), text))
}

fn write_pkg(dir: &Path, source: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir.join("lib"))?;
    std::fs::write(dir.join("osprey.toml"), MANIFEST)?;
    std::fs::write(dir.join("lib/mod.dart"), source)
}

fn assert_structured_ast(mod_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let path = mod_path.to_string_lossy();
    let (ok, json) = run_osprey(&[&path, "--ast-json"])?;
    assert!(ok, "--ast-json failed:\n{json}");
    for expected in [
        "\"summary\":\"Adds one to `x`.\"",
        "\"body\":\"Preserves indented code inside examples.\"",
        "\"params\":[[\"x\",\"the input number\"]]",
        "\"returns\":\"one more than `x`\"",
        "\"expected_output\":\"42\"",
        "  final out = addOne(41);",
        "\"summary\":\"Multiplies two integers.\"",
        "\"expected_output\":\"[ospreylang.dev]\"",
    ] {
        assert!(json.contains(expected), "missing {expected} in:\n{json}");
    }
    Ok(())
}

fn assert_doctest_fails(
    dir: &Path,
    source: &str,
    expected: &[&str],
) -> Result<(), Box<dyn std::error::Error>> {
    write_pkg(dir, source)?;
    let arg = dir.to_string_lossy().into_owned();
    let (ok, out) = run_osprey(&[&arg, "--doctests"])?;
    assert!(!ok, "expected failure for {}:\n{out}", dir.display());
    for needle in expected {
        assert!(out.contains(needle), "missing {needle} in:\n{out}");
    }
    Ok(())
}

#[test]
fn dart_doc_comments_parse_examples_and_run_doctests() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_doctests_{}", std::process::id()));
    drop(std::fs::remove_dir_all(&root));
    let clean = root.join("clean");
    write_pkg(&clean, CLEAN_MOD)?;
    let arg = clean.to_string_lossy().into_owned();
    let (ok, out) = run_osprey(&[&arg, "--check", "--warnings-as-errors"])?;
    assert!(
        ok && !out.contains("warning:") && !out.contains("error:"),
        "{out}"
    );
    assert_structured_ast(&clean.join("lib/mod.dart"))?;
    for memory in ["--memory=gc", "--memory=arc"] {
        let (ok, out) = run_osprey(&[&arg, "--doctests", memory])?;
        assert!(ok && out.contains("doctests: 3 passed, 0 failed"), "{out}");
    }
    assert_doctest_fails(
        &root.join("wrong"),
        &CLEAN_MOD.replace("/// 42\n", "/// 99\n"),
        &["2 passed, 1 failed"],
    )?;
    assert_doctest_fails(
        &root.join("orphan"),
        &CLEAN_MOD.replace(
            "/// ```output\n/// 42\n",
            "/// Prints:\n/// ```output\n/// 42\n",
        ),
        &["`output` fence", "3 passed, 1 failed"],
    )?;
    std::fs::remove_dir_all(&root)?;
    Ok(())
}
