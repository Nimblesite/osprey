use super::{compile_module, compile_program_with_options};
use crate::builder::{CodegenOptions, ImportAbi, TargetLayout};
use crate::error::Result;
use osprey_ast::Program;
use osprey_debug::DebugSource;

/// Compile a whole program to an LLVM IR module (text), driven by the inferred
/// types in [`osprey_types::ProgramTypes`].
///
/// # Errors
///
/// Returns `Err` if any function body, top-level statement, or `main`
/// expression contains a construct that cannot be lowered to LLVM IR.
pub fn compile_program(program: &Program) -> Result<String> {
    compile_program_with_options(program, CodegenOptions::default())
}

/// Compile app logic whose module state remains live after initialization.
/// The host owns process lifetime and calls exported functions after entry
/// returns. `debug` adds DWARF metadata rooted at that source.
/// [IOS-TARGET-ENTRY] [WASM-WEB-ABI] [IOS-TARGET-DEBUG]
///
/// # Errors
///
/// Returns `Err` under the same conditions as [`compile_program`].
pub fn compile_library(program: &Program, debug: Option<DebugSource>) -> Result<String> {
    compile_module(program, host_options(debug), true)
}

/// Compile a whole program for wasm32, whose 4-byte pointers change the
/// allocation-mask stride ([`crate::meta`]).
///
/// # Errors
///
/// Returns `Err` under the same conditions as [`compile_program`].
pub fn compile_wasm_program(program: &Program) -> Result<String> {
    compile_program_with_options(program, wasm_options(TargetLayout::Wasm))
}

/// Compile app logic for wasm32 whose module state remains live after the
/// entry returns ([WASM-WEB-ABI]), with wasm32 pointer-width metadata.
///
/// # Errors
///
/// Returns `Err` under the same conditions as [`compile_program`].
pub fn compile_wasm_library(program: &Program) -> Result<String> {
    compile_module(program, wasm_options(TargetLayout::Wasm), true)
}

/// Compile for the direct Wasm backend with a linear-memory abort context.
///
/// # Errors
/// Returns `Err` under the same conditions as [`compile_program`].
pub fn compile_direct_wasm(program: &Program, library: bool) -> Result<String> {
    compile_direct(program, wasm_options(TargetLayout::WasmDirect), library)
}

/// Compile for the in-browser direct Wasm backend, skipping the second
/// whole-program solve of `[OPT-LOOP-RECORD-SPLIT]` for interactive latency.
///
/// # Errors
/// Returns `Err` under the same conditions as [`compile_program`].
pub fn compile_browser_wasm(program: &Program, library: bool) -> Result<String> {
    let options = CodegenOptions {
        skip_loop_record_split: true,
        ..wasm_options(TargetLayout::WasmDirect)
    };
    compile_direct(program, options, library)
}

fn compile_direct(program: &Program, options: CodegenOptions, library: bool) -> Result<String> {
    if library {
        compile_module(program, options, true)
    } else {
        compile_program_with_options(program, options)
    }
}

fn wasm_options(target_layout: TargetLayout) -> CodegenOptions {
    CodegenOptions {
        target_layout,
        ..CodegenOptions::default()
    }
}

/// Compile a whole program with out-of-band arithmetic raise-site tracing
/// (`--arith-trace`) [ARITH-EFFECT-OPS].
///
/// # Errors
///
/// Returns `Err` under the same conditions as [`compile_program`].
pub fn compile_program_arith_trace(program: &Program, source_file: String) -> Result<String> {
    compile_program_with_options(
        program,
        CodegenOptions {
            arith_trace_file: Some(source_file),
            ..CodegenOptions::default()
        },
    )
}

/// Compile a wasm32 program with out-of-band arithmetic raise-site tracing
/// (`--arith-trace`) [ARITH-EFFECT-OPS].
///
/// # Errors
///
/// Returns `Err` under the same conditions as [`compile_program`].
pub fn compile_wasm_program_arith_trace(program: &Program, source_file: String) -> Result<String> {
    compile_program_with_options(
        program,
        CodegenOptions {
            arith_trace_file: Some(source_file),
            ..wasm_options(TargetLayout::Wasm)
        },
    )
}

/// Compile a whole program with LLVM/DWARF debug metadata rooted at `source`.
///
/// # Errors
///
/// Returns `Err` under the same conditions as [`compile_program`].
pub fn compile_program_debug(program: &Program, source: DebugSource) -> Result<String> {
    compile_program_with_options(
        program,
        CodegenOptions {
            debug_source: Some(source),
            ..CodegenOptions::default()
        },
    )
}

/// Compile a whole program for symbolic execution [SYMEX-CODEGEN]: debug
/// metadata rooted at `source` so the engine names Osprey lines, and fatal
/// paths that `abort` so it reports them.
///
/// # Errors
///
/// Returns `Err` under the same conditions as [`compile_program`].
pub fn compile_program_symbolic(program: &Program, source: DebugSource) -> Result<String> {
    compile_program_with_options(
        program,
        CodegenOptions {
            debug_source: Some(source),
            symbolic: true,
            ..CodegenOptions::default()
        },
    )
}

/// Compile a whole program with line-coverage instrumentation
/// [TESTING-COVERAGE-CODEGEN].
///
/// # Errors
///
/// Returns `Err` under the same conditions as [`compile_program`].
pub fn compile_program_coverage(program: &Program) -> Result<String> {
    compile_program_with_options(
        program,
        CodegenOptions {
            coverage: true,
            ..CodegenOptions::default()
        },
    )
}

/// Compile an entry-only program whose C imports are converted by its host adapter.
/// `debug` adds DWARF metadata rooted at that source. [IOS-TARGET-DEBUG]
///
/// # Errors
///
/// Returns `Err` under the same conditions as [`compile_program`].
pub fn compile_host_program(program: &Program, debug: Option<DebugSource>) -> Result<String> {
    compile_program_with_options(program, host_options(debug))
}

fn host_options(debug_source: Option<DebugSource>) -> CodegenOptions {
    CodegenOptions {
        debug_source,
        import_abi: ImportAbi::HostAdapted,
        ..CodegenOptions::default()
    }
}
