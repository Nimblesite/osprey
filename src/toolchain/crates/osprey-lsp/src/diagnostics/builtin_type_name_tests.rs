//! #672: a program type may not reuse a built-in type's name. A record named
//! `Unit` was lowered as the unit word, so a list of them was built as a list
//! of scalars and the collector freed the records it still held. Every flavor
//! reports the declaration, on its own line, with the rename remedy.

use super::error_model_extra_tests::assert_diag_at;
use super::*;

const DEF: &str = "file:///builtin_type_name.osp";
const ML: &str = "file:///builtin_type_name.ospml";
const PY: &str = "file:///builtin_type_name.py";
const TS: &str = "file:///builtin_type_name.ts";

/// Every built-in type name a program could declare before #672.
/// Names TypeScript reserves for its own predefined types.
const TS_PREDEFINED: &[&str] = &["string", "any", "never"];

const RESERVED: &[&str] = &[
    "int",
    "int8",
    "uint32",
    "float",
    "float16",
    "string",
    "bool",
    "any",
    "never",
    "Unit",
    "List",
    "Map",
    "Iterator",
    "Fiber",
    "Channel",
    "Ptr",
    "SignalSnapshot",
    "GpuBuffer",
    "Capability",
    "DaemonToken",
];

fn assert_rejected(uri: &str, source: &str, line: u32, name: &str) {
    let named = format!("`{name}`");
    assert_diag_at(
        uri,
        source,
        Severity::Error,
        "type-error",
        line,
        &[&named, "built-in type", "Rename this type"],
    );
}

#[test]
fn every_builtin_type_name_is_rejected_in_every_flavor() {
    for name in RESERVED {
        let def = format!("type {name} = {{ label: string }}\nprint(\"ok\")\n");
        assert_rejected(DEF, &def, 0, name);
        let ml = format!("type {name} =\n    label : string\n\nprint \"ok\"\n");
        assert_rejected(ML, &ml, 0, name);
        let py =
            format!("# osprey: flavor=python\nclass {name}:\n    label: str\n\n\nprint(\"ok\")\n");
        assert_rejected(PY, &py, 1, name);
        let ts = format!("// osprey: flavor=typescript\ninterface {name} {{\n  label: string;\n}}\nprint(\"ok\");\n");
        if TS_PREDEFINED.contains(name) {
            // TypeScript itself forbids these interface names.
            assert_diag_at(
                TS,
                &ts,
                Severity::Error,
                "syntax-error",
                1,
                &["cannot be", name],
            );
        } else {
            assert_rejected(TS, &ts, 1, name);
        }
    }
}

#[test]
fn a_union_and_a_later_declaration_are_rejected_on_their_own_lines() {
    let source = "type Shape = Dot\ntype Map = Plain | Fancy { level: int }\ntype Unit = Amplitude | Hertz\nprint(\"ok\")\n";
    assert_rejected(DEF, source, 1, "Map");
    assert_rejected(DEF, source, 2, "Unit");
}

#[test]
fn a_namespaced_type_may_reuse_a_builtin_name() {
    for name in ["Unit", "Capability", "Map", "int"] {
        let def = format!(
            "namespace synth;\ntype {name} = Amplitude | Hertz\nfn pick() = Hertz\nprint(\"ok\")\n"
        );
        let ml = format!("namespace ui\n\ntype {name} =\n    label : string\n\nprint \"ok\"\n");
        for (uri, source) in [(DEF, def), (ML, ml)] {
            let diags = compute(&source, uri, PositionEncoding::Utf16);
            assert!(
                diags.iter().all(|d| !d.message.contains("built-in type")),
                "{uri} {name}: a namespaced type was rejected {diags:?}"
            );
        }
    }
}

#[test]
fn a_name_that_only_starts_like_a_builtin_stays_legal() {
    for name in [
        "Units",
        "MapEntry",
        "ListItem",
        "UnitOfWork",
        "Function",
        "Int64",
        "Float",
        "Strings",
    ] {
        let source = format!("type {name} = {{ label: string }}\nlet x = {name} {{ label: \"a\" }}\nprint(x.label)\n");
        let diags = compute(&source, DEF, PositionEncoding::Utf16);
        assert!(
            diags.iter().all(|d| d.severity != Severity::Error),
            "{name}: unexpected errors {diags:?}"
        );
    }
}
