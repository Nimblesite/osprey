//! `--target=wasm32-direct`: the compiler writes the module itself and joins it
//! with the shipped runtime module, so no clang, `wasm-ld` or WASI sysroot is
//! needed [WASM-TARGET-DIRECT].

use crate::invocation::Cli;
use crate::project::CompilationInput;
use crate::target::Target;
use crate::toolchain::fail;
use crate::{find_runtime_lib, scratch_stem};
use std::path::Path;
use std::process::ExitCode;

/// The memory backend the target has no runtime module for, refused by name
/// [WASM-TARGET-MEMORY].
pub(crate) fn options(cli: &Cli) -> Result<(), ExitCode> {
    crate::pipeline::reject_debug_cross_target(cli).map_or(Ok(()), Err)?;
    if cli.target.accepts(&cli.memory) {
        return Ok(());
    }
    Err(fail(&format!(
        "{} has no {} runtime; use --memory=arc (the default) or --memory=ownership",
        cli.target.name, cli.memory
    )))
}

/// The target writes WebAssembly, so it has no LLVM text [WASM-TARGET-DIRECT-TEXT].
pub(crate) fn text(target: &Target) -> String {
    format!(
        "{} writes WebAssembly, not LLVM IR, so it has no --llvm output; use --target=wasm32 to see the IR",
        target.name
    )
}

/// The runtime module for `memory`, read whole.
fn runtime(target: &Target, memory: &str) -> Result<Vec<u8>, String> {
    let name = target.runtime_archive(memory);
    let path = find_runtime_lib(&name)
        .ok_or_else(|| format!("{name} not found; build it with `make _runtime_wasm_direct`"))?;
    std::fs::read(&path).map_err(|error| format!("cannot read {path}: {error}"))
}

/// Write the joined module for `input` to `out`.
pub(crate) fn build(cli: &Cli, input: &CompilationInput, out: &Path) -> Result<(), ExitCode> {
    options(cli)?;
    let (program, path) = (input.backend_program(), input.debug_path());
    crate::target_capabilities::validate(program, cli.target)
        .map_err(|error| fail(&format!("{path}: {error}")))?;
    let ir = crate::wasm::direct_program_ir(program)
        .map_err(|error| fail(&format!("{path}: {error}")))?;
    let runtime = runtime(cli.target, &cli.memory).map_err(|error| fail(&error))?;
    let module = match osprey_codegen::wasm_abi::dispatcher(program) {
        Some(dispatcher) => osprey_wasm::compile_web(&ir, &runtime, dispatcher),
        None => osprey_wasm::compile(&ir, &runtime),
    }
    .map_err(|error| fail(&format!("{path}: {error}")))?;
    std::fs::write(out, module)
        .map_err(|error| fail(&format!("cannot write {}: {error}", out.display())))
}

/// `--run`: build to a scratch module and execute it under the WASI host.
pub(crate) fn run(cli: &Cli, input: &CompilationInput) -> ExitCode {
    let module =
        std::env::temp_dir().join(format!("{}.direct.wasm", scratch_stem(input.debug_path())));
    if let Err(code) = build(cli, input, &module) {
        return code;
    }
    let code = crate::wasm::run_host(&module, &cli.program_args);
    drop(std::fs::remove_file(&module));
    code
}
