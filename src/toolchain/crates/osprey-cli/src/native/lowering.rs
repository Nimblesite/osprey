//! Lower emitted IR to an object or a program.
//! Implements [ARITH-CHECKED-INLINE-FIRST].
use super::{c_compiler_command, ir_driver, run_build_step, sidecar, NativeOptions};
use std::path::Path;
use std::process::{Command, ExitCode};

/// The argument that stops at an object file.
pub(super) const OBJECT_ONLY: &str = "-c";

/// Lower `ll` into `output`; `rest` ends the command line, `-c` or the link arguments.
pub(super) fn lower(
    ll: &Path,
    output: &Path,
    options: NativeOptions<'_>,
    rest: &[String],
) -> Result<(), ExitCode> {
    if options.optimization().trim() == "-O0" {
        return drive(ll, output, options, rest, ll);
    }
    let inlined = sidecar(ll, ".bc");
    let result = run_build_step(inline_first(ll, &inlined), ll)
        .and_then(|()| drive(&inlined, output, options, rest, ll));
    drop(std::fs::remove_file(&inlined));
    result
}

/// Put each `alwaysinline` function into its callers and optimise nothing. LLVM otherwise weighs a
/// caller of the checked arithmetic while the call still stands in it, and judges it too costly to inline.
pub(crate) fn inline_first(ll: &Path, inlined: &Path) -> Command {
    let mut command = c_compiler_command();
    let _ = command
        .args(["-O0", "-Wno-override-module", "-emit-llvm", "-c"])
        .arg(ll)
        .arg("-o")
        .arg(inlined);
    command
}

fn drive(
    input: &Path,
    output: &Path,
    options: NativeOptions<'_>,
    rest: &[String],
    ll: &Path,
) -> Result<(), ExitCode> {
    let mut command = ir_driver(input, output, options);
    let _ = command.args(rest);
    run_build_step(command, ll)
}
