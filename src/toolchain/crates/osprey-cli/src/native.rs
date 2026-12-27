//! Native support for the compiler driver.

use crate::executable_cache::{ensure_cached_executable, test_cache_path};
use crate::linking::link_args;
use crate::project::CompilationInput;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

mod cached;
mod lowering;
mod options;
mod symbols;
#[cfg(test)]
pub(crate) use lowering::inline_first;
pub(crate) use options::NativeOptions;
pub(crate) use symbols::{remove_temporary, sidecar};

/// Build and run; only implicit temporary artifacts are removed afterward. A
/// standalone test file runs in its own temporary working directory, so relative
/// output never lands in the caller's. [TESTING-CLI-RUN-SCRATCH]
pub(crate) fn execute_native(
    input: &CompilationInput,
    options: NativeOptions<'_>,
    output: Option<&Path>,
    args: &[String],
) -> Result<u8, ExitCode> {
    let (exe, temporary) = selected_executable(input, options, output)?;
    let mut command = Command::new(&exe);
    let _ = command.args(args);
    let _scratch = enter_test_scratch(&mut command, input)?;
    let status = crate::toolchain::run_watched(command);
    if temporary {
        remove_temporary(&exe);
    }
    status.map(child_exit_code).map_err(|error| {
        eprintln!("error: could not run {}: {error}", exe.display());
        ExitCode::FAILURE
    })
}

/// Points a standalone test file's `command` at a temporary working directory, kept until the
/// returned guard drops. [TESTING-CLI-RUN-SCRATCH]
pub(crate) fn enter_test_scratch(
    command: &mut Command,
    input: &CompilationInput,
) -> Result<Option<crate::toolchain::Scratch>, ExitCode> {
    let scratch = crate::test_discovery::is_test_file(Path::new(input.display_path()))
        .then(|| crate::toolchain::Scratch::new(input.display_path(), "run"))
        .transpose()?;
    if let Some(directory) = &scratch {
        let _ = command.current_dir(&directory.path);
    }
    Ok(scratch)
}

fn selected_executable(
    input: &CompilationInput,
    options: NativeOptions<'_>,
    output: Option<&Path>,
) -> Result<(PathBuf, bool), ExitCode> {
    let Some(output) = output else {
        return native_executable(input, options);
    };
    build_input(input, output, options)?;
    let path = osprey_project::paths::canonical(output).map_err(|error| {
        eprintln!(
            "error: cannot resolve executable {}: {error}",
            output.display()
        );
        ExitCode::FAILURE
    })?;
    Ok((path, false))
}

pub(super) fn native_executable(
    input: &CompilationInput,
    options: NativeOptions<'_>,
) -> Result<(PathBuf, bool), ExitCode> {
    if let Some(cached) = options
        .cacheable()
        .then(|| test_cache_path(input, options.memory, options.kind))
        .flatten()
    {
        ensure_cached_executable(input, options.memory, options.kind, &cached)?;
        return Ok((cached, false));
    }
    let exe = std::env::temp_dir().join(format!("{}.out", scratch_stem(input.display_path())));
    build_input(input, &exe, options)?;
    Ok((exe, true))
}

pub(super) fn build_input(
    input: &CompilationInput,
    exe: &Path,
    options: NativeOptions<'_>,
) -> Result<(), ExitCode> {
    let ir = cached::ir(input, options)?;
    let ll = write_ir(input.debug_path(), exe, &ir, options.debug.preserve_ir)?;
    let result = build_ir(&ll, &ir, input, exe, options);
    if !options.debug.preserve_ir {
        drop(std::fs::remove_file(&ll));
    }
    result
}

fn build_ir(
    ll: &Path,
    ir: &str,
    input: &CompilationInput,
    exe: &Path,
    options: NativeOptions<'_>,
) -> Result<(), ExitCode> {
    if options.kind.wants_debug_info() {
        return symbols::build(ll, ir, input.source(), exe, options);
    }
    let object = cached::object(input, ll, options)?;
    let link = link_args(ir, input.source(), options.memory);
    let Some(object) = object else {
        return lowering::lower(ll, exe, options, &link);
    };
    let mut command = ir_driver(&object, exe, options);
    let _ = command.args(link);
    run_build_step(command, ll)
}

fn write_ir(path: &str, exe: &Path, ir: &str, preserve: bool) -> Result<PathBuf, ExitCode> {
    let ll = if preserve {
        sidecar(exe, ".ll")
    } else {
        std::env::temp_dir().join(format!("{}.ll", scratch_stem(path)))
    };
    std::fs::write(&ll, ir.as_bytes()).map_err(|error| {
        eprintln!("error: cannot write IR to {}: {error}", ll.display());
        ExitCode::FAILURE
    })?;
    Ok(ll)
}

pub(crate) fn ir_driver_flags(input: &Path, options: NativeOptions<'_>) -> Vec<String> {
    let opt = options.optimization();
    let mut flags = vec!["-Wno-override-module".to_string(), opt.clone()];
    flags.extend(options.kind.native_driver_flags());
    // LLVM's x86_64 FastISel at -O0 miscompiles `load ptr, ptr %swifterror`
    // into `cmpq $0, (%rax)` (dereferencing the NULL error register -> SIGSEGV)
    // on Linux and Windows debug builds. SelectionDAG (`-fast-isel=0`) lowers
    // `swifterror` soundly at -O0; only pass `-mllvm` when lowering `.ll` IR.
    if opt.trim() == "-O0" && input.extension().and_then(|ext| ext.to_str()) == Some("ll") {
        flags.push("-mllvm".to_string());
        flags.push("-fast-isel=0".to_string());
    }
    flags
}

fn ir_driver(input: &Path, output: &Path, options: NativeOptions<'_>) -> Command {
    let mut command = c_compiler_command();
    let _ = command
        .arg(input)
        .arg("-o")
        .arg(output)
        .args(ir_driver_flags(input, options));
    command
}

/// Run one compiler/linker step, mapping failure onto the CLI exit contract.
pub(super) fn run_build_step(mut cmd: Command, input: &Path) -> Result<(), ExitCode> {
    let cc = c_compiler();
    match cmd.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => {
            eprintln!("error: {cc} failed to compile {}", input.display());
            Err(ExitCode::FAILURE)
        }
        Err(e) => {
            eprintln!("error: could not invoke {cc}: {e}");
            Err(ExitCode::FAILURE)
        }
    }
}

/// The LLVM optimization level handed to clang when lowering the emitted IR.
/// Defaults to `-O2`; `OSPREY_OPT` overrides it (e.g. `-O0` for fast debug
/// builds, `-O3` for a more aggressive release build). At `-O2`, LLVM can
/// eliminate non-escaping per-operation `Result` allocations. Allocation
/// reclamation is selected independently by `--memory` ([MEM-BACKENDS]).
pub(super) fn compile_ir(
    source: impl FnOnce() -> osprey_codegen::DebugSource,
    program: &osprey_ast::Program,
    kind: osprey_debug::BuildKind,
    arith_trace: bool,
) -> osprey_codegen::Result<String> {
    if kind.wants_debug_info() {
        return osprey_codegen::compile_program_debug(program, source());
    }
    if kind == osprey_debug::BuildKind::Coverage {
        return osprey_codegen::compile_program_coverage(program);
    }
    if arith_trace || kind == osprey_debug::BuildKind::DebugWithoutInfo {
        return osprey_codegen::compile_program_arith_trace(program, source().filename);
    }
    osprey_codegen::compile_program(program)
}

pub(super) fn opt_flag(kind: osprey_debug::BuildKind) -> String {
    kind.opt_flag(
        std::env::var("OSPREY_OPT").unwrap_or_else(|_| "-O2".to_string()),
        std::env::var("OSPREY_DEBUG_OPT").ok(),
    )
}

/// The C compiler/linker driver used to lower the emitted LLVM IR. Defaults to
/// `clang` (the only driver that consumes textual `.ll`); `OSPREY_CC` overrides
/// it — needed where several clangs coexist and the IR/runtime must link with a
/// matching toolchain (e.g. forcing the MinGW clang on Windows so it links the
/// MinGW-built C runtime archive rather than the system MSVC clang).
pub(super) fn c_compiler() -> String {
    crate::toolchain::tool("OSPREY_CC", "clang")
}

/// The target a Windows build names on every driver call. The shipped C runtime is MinGW-w64,
/// but a stock LLVM clang (Scoop, the LLVM installer) defaults to `*-pc-windows-msvc` and links
/// with `lld-link` against MSVC libraries such as `pthread.lib` that do not exist (#168).
/// [WINDOWS-GNU-TARGET]
const WINDOWS_GNU_TARGET: &str = if cfg!(target_arch = "aarch64") {
    "--target=aarch64-w64-windows-gnu"
} else {
    "--target=x86_64-w64-windows-gnu"
};

/// The driver flags that pin the host target, so any clang links the shipped runtime.
pub(crate) fn host_target_flags() -> &'static [&'static str] {
    if cfg!(windows) {
        &[WINDOWS_GNU_TARGET]
    } else {
        &[]
    }
}

/// A `c_compiler()` command already pinned to the host target. [WINDOWS-GNU-TARGET]
pub(crate) fn c_compiler_command() -> Command {
    let mut command = Command::new(c_compiler());
    let _ = command.args(host_target_flags());
    command
}

/// The source file's stem (`demo` for `examples/demo.osp`).
pub(crate) fn stem_of(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("osprey_out")
        .to_string()
}

/// A process-unique scratch stem, preventing concurrent CLI builds of files
/// named `main` from overwriting each other's temporary IR and executables.
pub(crate) fn scratch_stem(path: &str) -> String {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    format!(
        "{}-{}-{:x}",
        stem_of(path),
        std::process::id(),
        hasher.finish()
    )
}

/// The exit code to propagate for a finished child: its own code when it exited
/// normally, else (Unix) `128 + signal` for a signal death — so a segfaulting
/// program is NOT masked as success (`status.code()` is `None` for a signal).
pub(crate) fn child_exit_code(status: std::process::ExitStatus) -> u8 {
    if let Some(code) = status.code() {
        return u8::try_from(code).unwrap_or(1);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return 128u8.saturating_add(u8::try_from(sig).unwrap_or(0));
        }
    }
    1
}
