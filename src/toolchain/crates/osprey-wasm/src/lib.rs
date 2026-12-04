//! Writes WebAssembly from the compiler's lowered IR with `wasm-encoder`: no
//! clang, no `wasm-ld`, no WASI sysroot [WASM-TARGET-DIRECT].

mod arith;
mod body;
mod calls;
mod context;
mod data;
mod flow;
mod fold;
mod ir;
mod join;
mod layout;
mod lex;
mod ops;
mod opt;
mod parse;
mod runtime;
mod shape;
mod tail;

/// Compile the lowered IR of one program and join it with the runtime module
/// into one WASI command module. The module is validated before it is
/// returned [WASM-TARGET-DIRECT-VALID].
///
/// # Errors
/// An IR form the emitter does not know, a runtime symbol the module lacks,
/// or a module the validator refuses, each as a message naming the cause.
pub fn compile(ir: &str, runtime: &[u8]) -> Result<Vec<u8>, String> {
    let mut program = parse::module(ir)?;
    opt::optimize(&mut program);
    let externals = join::externals(&mut program);
    let module = join::join(&program, &externals, runtime)?;
    drop(
        wasmparser::Validator::new()
            .validate_all(&module)
            .map_err(|error| format!("the emitted WebAssembly is not valid: {error}"))?,
    );
    Ok(module)
}

#[cfg(test)]
mod tests;
