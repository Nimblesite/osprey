//! Writes WebAssembly from the compiler's lowered IR with `wasm-encoder`: no
//! clang, no `wasm-ld`, no WASI sysroot [WASM-TARGET-DIRECT].

mod arith;
mod body;
mod calls;
mod context;
mod data;
mod flow;
mod fold;
mod host;
mod ir;
mod join;
mod locals;
mod layout;
mod lex;
mod locals;
mod ops;
mod opt;
mod parse;
mod runtime;
mod shape;
mod tail;

pub use host::{is_ferroui_extern, is_ferroui_import};

/// Compile the lowered IR of one program and join it with the runtime module
/// into one WASI command module. The module is validated before it is
/// returned [WASM-TARGET-DIRECT-VALID].
///
/// # Errors
/// An IR form the emitter does not know, a runtime symbol the module lacks,
/// or a module the validator refuses, each as a message naming the cause.
pub fn compile(ir: &str, runtime: &[u8]) -> Result<Vec<u8>, String> {
    compile_with_exports(ir, runtime, &[])
}

/// A guest function retained and published for a WebAssembly host to call.
#[derive(Debug)]
pub struct Export<'a> {
    /// The public WebAssembly name.
    pub name: &'a str,
    /// The function name in the program or runtime.
    pub symbol: &'a str,
}

/// Compile a WASI module with extra guest entry points [WASM-WEB-ABI].
/// # Errors
/// The same errors as [`compile`], plus missing or conflicting exports.
pub fn compile_with_exports(
    ir: &str,
    runtime: &[u8],
    exports: &[Export<'_>],
) -> Result<Vec<u8>, String> {
    let mut program = parse::module(ir)?;
    opt::optimize(&mut program, exports);
    let externals = join::externals(&mut program);
    let module = join::join(&program, &externals, runtime, exports)?;
    drop(
        wasmparser::Validator::new()
            .validate_all(&module)
            .map_err(|error| format!("the emitted WebAssembly is not valid: {error}"))?,
    );
    Ok(module)
}

/// Compile a module and publish its persistent browser dispatcher and buffer ABI.
/// # Errors
/// Returns the same diagnostics as the direct compiler with explicit exports.
pub fn compile_web(ir: &str, runtime: &[u8], dispatcher: &str) -> Result<Vec<u8>, String> {
    compile_with_exports(
        ir,
        runtime,
        &[
            Export {
                name: "osprey_web_dispatch",
                symbol: dispatcher,
            },
            Export {
                name: "osp_alloc",
                symbol: "osp_alloc",
            },
            Export {
                name: "osp_release",
                symbol: "osp_release",
            },
        ],
    )
}

#[cfg(test)]
mod tests;
