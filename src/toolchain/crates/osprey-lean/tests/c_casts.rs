//! [MATH-CODE-C]: C leaves it to the compiler what a signed number is made of an unsigned one above the largest. Every
//! compiler here wraps, so no answer shows such a conversion. Clang's own reading of the generated C does, however it is
//! spelled and whether or not it is written at all.
#![expect(clippy::expect_used, reason = "a failed step is the test failure")]

use osprey_lean::{CStyle, Lean};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The functions that may make a signed number of an unsigned one, and their bodies: each looks first, so what it
/// converts is never above the largest signed number.
const CONVERTERS: [(&str, &str); 2] = [
    (
        "t_lean_signed",
        "(uint64_t a) {\n  return (a >> 63) == 0 ? (int64_t)a : -(int64_t)(~a) - 1;\n}",
    ),
    (
        "t_lean_shr",
        "(int64_t a, int64_t b) {\n  if (a >= 0) return a >> (b & 63);\n  return -(int64_t)(~(uint64_t)a >> (b & 63)) - 1;\n}",
    ),
];

/// Every Lean source the runtime's C is written from, and the one that uses every operator.
fn sources() -> Vec<PathBuf> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let runtime = std::fs::read_dir(here.join("../../compiler/runtime")).expect("the runtime");
    let mut sources: Vec<PathBuf> = runtime
        .map(|entry| entry.expect("a file").path())
        .filter(|path| path.extension() == Some("lean".as_ref()))
        .collect();
    assert!(!sources.is_empty(), "the runtime has Lean sources");
    sources.push(here.join("tests/c_cases.lean"));
    sources
}

fn c_of(source: &Path) -> String {
    let text = std::fs::read_to_string(source).expect("a Lean source");
    let lean = Lean::read(source, &text).expect("the fragment");
    let style = CStyle {
        prefix: "t_",
        qualifier: "static",
    };
    let generated = lean.c(style).expect("the C target takes it");
    format!("#include <stdint.h>\n#include <stdbool.h>\n{generated}")
}

/// What clang makes of `text`: its syntax tree, with every conversion C adds by itself in it.
fn syntax_tree(name: &str, text: &str) -> Value {
    let file = std::env::temp_dir().join(format!("osprey-c-casts-{}-{name}.c", std::process::id()));
    std::fs::write(&file, text).expect("a scratch file");
    let said = Command::new("clang")
        .args(["-fsyntax-only", "-Xclang", "-ast-dump=json"])
        .arg(&file)
        .output()
        .expect("clang runs");
    std::fs::remove_file(&file).expect("the scratch file goes");
    assert!(said.status.success(), "{name}: clang takes it");
    serde_json::from_slice(&said.stdout).expect("clang's JSON")
}

/// Whether the type of `node` is an unsigned integer, looked up through its typedefs.
fn unsigned(node: &Value) -> bool {
    let ty = &node["type"];
    let name = ty["desugaredQualType"].as_str().or(ty["qualType"].as_str());
    name.is_some_and(|name| name.contains("unsigned"))
}

/// The functions under `node` that make a signed number of an unsigned one, into `found`.
fn converting(node: &Value, function: &str, found: &mut BTreeSet<String>) {
    let kind = node["kind"].as_str().unwrap_or_default();
    let function = match node["name"].as_str() {
        Some(name) if kind == "FunctionDecl" => name,
        _ => function,
    };
    let inner = node["inner"].as_array().map_or(&[][..], Vec::as_slice);
    let to_signed = node["castKind"] == "IntegralCast" && !unsigned(node);
    if to_signed && inner.iter().any(unsigned) {
        let _ = found.insert(function.to_owned());
    }
    for child in inner {
        converting(child, function, found);
    }
}

fn converters_of(name: &str, text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    converting(&syntax_tree(name, text), "", &mut found);
    found
}

#[test]
fn a_signed_number_is_made_of_an_unsigned_one_only_where_c_defines_the_answer() {
    let mut met = BTreeSet::new();
    for source in sources() {
        let name = source.file_stem().expect("a name").to_string_lossy();
        let text = c_of(&source);
        for function in converters_of(&name, &text) {
            let known = CONVERTERS.iter().find(|(known, _)| *known == function);
            let whole = known.map(|(function, body)| format!("{function}{body}"));
            assert!(
                whole.is_some_and(|whole| text.contains(&whole)),
                "{name}: `{function}` converts without looking"
            );
            let _ = met.insert(function);
        }
    }
    assert_eq!(met.len(), CONVERTERS.len(), "both are used: {met:?}");
}

/// Every way to write the conversion that the generator must not use is seen.
#[test]
fn clangs_reading_shows_every_spelling() {
    let ways = [
        "return a;",
        "return (int64_t)a;",
        "return (long long)a;",
        "int64_t kept = a; return kept;",
        "return (int64_t)((uint64_t)3 * a);",
        "return a > 3 ? a : 1;",
    ];
    for (number, way) in ways.iter().enumerate() {
        let text = format!("#include <stdint.h>\nint64_t t_f(uint64_t a) {{ {way} }}\n");
        let found = converters_of(&format!("way{number}"), &text);
        assert_eq!(found, BTreeSet::from(["t_f".to_owned()]), "{way}");
    }
    let safe = "#include <stdint.h>\nint64_t t_f(int64_t a) { return a + 1; }\nuint64_t t_g(int64_t a) { return (uint64_t)a; }\n";
    assert_eq!(converters_of("safe", safe), BTreeSet::new());
}
