//! The emitter's refusals, which no Osprey program can reach through the CLI:
//! each is fed IR directly [WASM-TARGET-DIRECT-VALID].

use crate::compile;

/// The ARC runtime module `make _runtime_wasm_direct` builds.
fn runtime() -> Vec<u8> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compiler/lib/osprey_runtime_wasm_arc.wasm"
    );
    std::fs::read(path).unwrap_or_default()
}

fn main_returning(body: &str) -> String {
    format!("define i32 @main() {{\nentry:\n{body}\n}}\n")
}

#[test]
fn a_valid_unit_joins_and_an_invalid_one_is_an_error_not_a_module() {
    let runtime = runtime();
    assert!(
        runtime.starts_with(b"\0asm"),
        "build the runtime module with `make _runtime_wasm_direct`"
    );
    let good = compile(&main_returning("  ret i32 0"), &runtime);
    assert!(
        good.as_ref()
            .is_ok_and(|module| module.starts_with(b"\0asm")),
        "{good:?}"
    );
    // An `i64` returned where the signature says `i32`: the encoder writes it, the validator refuses it.
    let broken = compile(&main_returning("  ret i64 0"), &runtime);
    let error = broken.expect_err("an invalid module must not be returned");
    assert!(
        error.starts_with("the emitted WebAssembly is not valid: "),
        "{error}"
    );
    assert!(error.contains("type mismatch"), "{error}");
}

#[test]
fn unknown_forms_and_missing_symbols_are_named() {
    let runtime = runtime();
    let cases = [
        (
            main_returning("  %r = fneg x86_fp80 0.0\n  ret i32 0"),
            "x86_fp80",
        ),
        (
            main_returning("  %r = call i32 @no_such_function()\n  ret i32 %r"),
            "no_such_function",
        ),
        (main_returning("  br label %nowhere"), "nowhere"),
        (
            "define i32 @main() {\nentry:\n  ret i32 0\n".to_string(),
            "does not close",
        ),
        // A constant offset past i64 is an error, never a wrapped or zero address.
        (
            main_returning("  %p = getelementptr i32, ptr null, i64 4611686018427387904\n  %v = load i32, ptr %p\n  ret i32 %v"),
            "overflows",
        ),
        (main_returning("  ret i32 0"), ""),
    ];
    for (ir, named) in cases {
        let result = compile(&ir, &runtime);
        if named.is_empty() {
            assert!(result.is_ok(), "{result:?}");
        } else {
            let error = result.expect_err(named);
            assert!(error.contains(named), "{named}: {error}");
        }
    }
    let error = compile(&main_returning("  ret i32 0"), b"not wasm").expect_err("a broken runtime");
    assert!(
        error.starts_with("the runtime module is not readable: "),
        "{error}"
    );
}
