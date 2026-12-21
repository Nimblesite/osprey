use super::{main_returning, runtime};
use std::collections::BTreeSet;

fn export_names(module: &[u8]) -> BTreeSet<&str> {
    wasmparser::Parser::new(0)
        .parse_all(module)
        .filter_map(|section| match section.expect("read compiled section") {
            wasmparser::Payload::ExportSection(exports) => Some(exports),
            _ => None,
        })
        .flatten()
        .map(|export| export.expect("read compiled export").name)
        .collect()
}

#[test]
fn exported_guest_functions_and_runtime_symbols_survive_dead_code_elimination() {
    use crate::{compile_with_exports, Export};
    let runtime = runtime();
    let ir =
        main_returning("  ret i32 0") + "define i64 @guest_dispatch() {\nentry:\n  ret i64 42\n}\n";
    let exports = [
        Export {
            name: "dispatch",
            symbol: "guest_dispatch",
        },
        Export {
            name: "free",
            symbol: "free",
        },
    ];
    let module = compile_with_exports(&ir, &runtime, &exports).expect("exports link");
    let names = export_names(&module);
    assert_eq!(names, ["_start", "dispatch", "free", "memory"].into());
    let missing = [Export {
        name: "dispatch",
        symbol: "missing",
    }];
    let error = compile_with_exports(&ir, &runtime, &missing).expect_err("missing guest function");
    assert!(error.contains("missing"), "{error}");
}

/// [WASM-WEB-ABI] [FERROUI-WASM] Link a callback the program itself never
/// calls. Only its live `FerroUI` dependencies should reach the host.
#[test]
fn browser_dispatch_links_the_allocator_once_and_preserves_the_ferroui_table() {
    let ir = main_returning("  ret i32 0")
        + "
declare i32 @ferro_abi_version()
declare i32 @ferro_animation_pause(i64)
declare i32 @ferro_animation_resume(i64)
define i64 @dispatch(ptr %request) {
entry:
  %v = call i32 @ferro_abi_version()
  %run = zext i32 %v to i64
  %result = call i32 @ferro_animation_pause(i64 %run)
  %answer = zext i32 %result to i64
  ret i64 %answer
}
";
    let module = crate::compile_web(&ir, &runtime(), "dispatch").expect("web ABI links");
    assert_eq!(
        export_names(&module),
        [
            "_start",
            "memory",
            "osprey_web_dispatch",
            "osp_alloc",
            "osp_release",
            "__indirect_function_table"
        ]
        .into()
    );
    let mut imports = Vec::new();
    for part in wasmparser::Parser::new(0).parse_all(&module) {
        if let wasmparser::Payload::ImportSection(section) = part.expect("valid section") {
            for item in section.into_imports() {
                let import = item.expect("valid import");
                if import.module == "ferroui" {
                    imports.push(import.name);
                }
            }
        }
    }
    assert_eq!(imports, ["ferro_abi_version", "ferro_animation_pause"]);
}

#[test]
fn standalone_ferroui_keeps_the_host_allocator_and_rejects_invalid_signatures() {
    let runtime = runtime();
    let ir = main_returning("  %v = call i32 @ferro_abi_version()\n  ret i32 %v")
        + "declare i32 @ferro_abi_version()\n";
    let module = crate::compile(&ir, &runtime).expect("standalone FerroUI links");
    assert_eq!(
        export_names(&module),
        ["_start", "memory", "osp_alloc", "__indirect_function_table"].into()
    );
    for (signature, detail) in [
        ("i32 @ferro_abi_version(i128)", "takes"),
        ("i128 @ferro_abi_version()", "returns"),
    ] {
        let invalid = ir.replace(
            "declare i32 @ferro_abi_version()",
            &format!("declare {signature}"),
        );
        let error = crate::compile(&invalid, &runtime).expect_err("invalid import type");
        assert!(
            error.contains(&format!("FerroUI's `ferro_abi_version` {detail}")),
            "{error}"
        );
    }
}
