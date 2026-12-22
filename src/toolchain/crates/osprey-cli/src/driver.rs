//! The one seam between the pipeline and every family of targets [TARGET-ADD].
//!
//! Adding a target:
//! 1. Add its row to `target/table.rs`. When a driver here already builds that
//!    kind of row, nothing else changes.
//! 2. Otherwise implement [`Driver`] below and select it in [`of`] from the
//!    row's fields, never from its name [TARGET-MODEL-TABLE].
//!
//! The pipeline calls only this trait, so a row whose emitter a package supplies
//! ([TARGET-EXTERNAL-EMITTER]) will be one more driver and no change to the pipeline.

use crate::invocation::Cli;
use crate::native::{build_input, compile_ir, execute_native, NativeOptions};
use crate::pipeline::build_kind;
use crate::profiling::execute_profiled;
use crate::project::CompilationInput;
use crate::target::{Artifact, Emitter, Sdk, Target};
use crate::toolchain::fail;
use crate::{android, desktop, ios, python_target, wasm, wasm_direct};
use std::path::Path;
use std::process::ExitCode;

/// What a family of targets does with a checked program.
pub(crate) trait Driver {
    /// Refuse the options this target cannot honour, before any lowering.
    fn options(&self, cli: &Cli) -> Result<(), ExitCode>;
    /// The emitter's text form: what `--llvm` prints and a library `--check` lowers.
    fn text(&self, cli: &Cli, input: &CompilationInput) -> Result<String, String>;
    /// Write the artifact to `out`.
    fn build(&self, cli: &Cli, input: &CompilationInput, out: &Path) -> Result<(), ExitCode>;
    /// `--run`: build and execute, or say what hosts the artifact.
    fn run(&self, cli: &Cli, input: &CompilationInput) -> ExitCode;
}

/// The driver a row selects, decided by its emitter, artifact and SDK.
pub(crate) fn of(target: &Target) -> &'static dyn Driver {
    match (&target.emitter, target.artifact, &target.platform.sdk) {
        (Emitter::Llvm, Artifact::WasmModule, _) => &Wasi,
        (Emitter::Llvm, Artifact::PythonLibrary, _) => &Python,
        (Emitter::Llvm, Artifact::HostArchive, Sdk::Xcode { .. }) => &Apple,
        (Emitter::Llvm, Artifact::HostArchive, Sdk::Ndk) => &Android,
        (Emitter::Llvm, Artifact::HostArchive, Sdk::Host | Sdk::Wasi) => &Desktop,
        (Emitter::Llvm, Artifact::Executable, _) => &Native,
        (Emitter::Wasm, ..) => &Direct,
    }
}

/// A library has no `--run`: its host application calls it.
fn hosted(options: Result<(), ExitCode>, message: &str) -> ExitCode {
    options.map_or_else(|code| code, |()| fail(message))
}

fn scope(cli: &Cli, input: &CompilationInput) -> crate::ios_abi::ExportScope {
    input.export_scope(cli.exports.entry_only())
}

/// The executable this machine runs.
struct Native;

impl Driver for Native {
    fn options(&self, _: &Cli) -> Result<(), ExitCode> {
        Ok(())
    }

    fn text(&self, cli: &Cli, input: &CompilationInput) -> Result<String, String> {
        compile_ir(
            || input.debug_source(),
            input.backend_program(),
            build_kind(cli),
            cli.arith_trace.enabled() || cli.debug,
        )
        .map_err(|error| error.to_string())
    }

    fn build(&self, cli: &Cli, input: &CompilationInput, out: &Path) -> Result<(), ExitCode> {
        build_input(input, out, NativeOptions::from_cli(cli))
    }

    fn run(&self, cli: &Cli, input: &CompilationInput) -> ExitCode {
        let result = if cli.profile {
            execute_profiled(cli, input)
        } else {
            let keeps = cli.output.is_some() || cli.debug_options.keeps_artifacts();
            let output =
                (cli.debug && keeps).then(|| input.output_path(cli.output.as_deref(), cli.target));
            let options = NativeOptions::from_cli(cli);
            execute_native(input, options, output.as_deref(), &cli.program_args)
        };
        result.map_or_else(|code| code, ExitCode::from)
    }
}

/// A WASI command module lowered by clang and linked by `wasm-ld` [WASM-TARGET].
struct Wasi;

impl Driver for Wasi {
    /// `--memory=gc` is refused: the tracing collector walks a shadow stack
    /// wasm32 does not have [WASM-TARGET-MEMORY].
    fn options(&self, cli: &Cli) -> Result<(), ExitCode> {
        crate::pipeline::reject_debug_cross_target(cli).map_or(Ok(()), Err)?;
        if !cli.target.accepts(&cli.memory) {
            return Err(fail(
                "wasm32 has no garbage-collecting runtime; use --memory=arc (the default) or --memory=ownership",
            ));
        }
        Ok(())
    }

    fn text(&self, cli: &Cli, input: &CompilationInput) -> Result<String, String> {
        let trace = cli
            .arith_trace
            .enabled()
            .then(|| input.debug_source().filename);
        wasm::program_ir_traced(input.backend_program(), trace).map_err(|error| error.to_string())
    }

    fn build(&self, cli: &Cli, input: &CompilationInput, out: &Path) -> Result<(), ExitCode> {
        self.options(cli)?;
        wasm::build_with_options(
            cli.target,
            input.debug_path(),
            input.backend_program(),
            out,
            &cli.memory,
            &scope(cli, input),
            cli.arith_trace
                .enabled()
                .then(|| input.debug_source().filename),
        )
    }

    fn run(&self, cli: &Cli, input: &CompilationInput) -> ExitCode {
        self.options(cli).map_or_else(
            |code| code,
            |()| {
                wasm::run(
                    cli.target,
                    input.debug_path(),
                    input.backend_program(),
                    &cli.memory,
                    &cli.program_args,
                    cli.arith_trace
                        .enabled()
                        .then(|| input.debug_source().filename),
                )
            },
        )
    }
}

/// A WASI command module the compiler writes itself [WASM-TARGET-DIRECT].
struct Direct;

impl Driver for Direct {
    fn options(&self, cli: &Cli) -> Result<(), ExitCode> {
        wasm_direct::options(cli)
    }

    fn text(&self, cli: &Cli, _: &CompilationInput) -> Result<String, String> {
        Err(wasm_direct::text(cli.target))
    }

    fn build(&self, cli: &Cli, input: &CompilationInput, out: &Path) -> Result<(), ExitCode> {
        wasm_direct::build(cli, input, out)
    }

    fn run(&self, cli: &Cli, input: &CompilationInput) -> ExitCode {
        wasm_direct::run(cli, input)
    }
}

type TargetSourceFn<M> = fn(
    &osprey_ast::Program,
    &str,
    &Target,
    &crate::ios_abi::ExportScope,
) -> Result<(String, M), String>;

/// Emit LLVM IR text through a target backend's `(ir, metadata)` builder.
fn target_ir<M>(
    cli: &Cli,
    input: &CompilationInput,
    emit: TargetSourceFn<M>,
) -> Result<String, String> {
    let (program, path) = (input.backend_program(), input.debug_path());
    emit(program, path, cli.target, &scope(cli, input)).map(|(ir, _)| ir)
}

/// An Apple archive built with an Xcode SDK [IOS-TARGET] [IOS-TARGET-MACOS].
struct Apple;

impl Driver for Apple {
    fn options(&self, cli: &Cli) -> Result<(), ExitCode> {
        ios::validate(cli, cli.target)
    }

    fn text(&self, cli: &Cli, input: &CompilationInput) -> Result<String, String> {
        let (program, path) = (input.backend_program(), input.debug_path());
        let debug = ios::debug_source(cli, input);
        ios::source(program, path, cli.target, &scope(cli, input), debug).map(|(ir, _)| ir)
    }

    fn build(&self, cli: &Cli, input: &CompilationInput, out: &Path) -> Result<(), ExitCode> {
        self.options(cli)?;
        ios::build(cli, input, out, &scope(cli, input))
    }

    fn run(&self, cli: &Cli, _: &CompilationInput) -> ExitCode {
        hosted(
            self.options(cli),
            "Apple app-logic libraries must run inside a host app",
        )
    }
}

/// An Android archive built with the NDK [ANDROID-TARGET].
struct Android;

impl Driver for Android {
    fn options(&self, cli: &Cli) -> Result<(), ExitCode> {
        android::validate(cli)
    }

    fn text(&self, cli: &Cli, input: &CompilationInput) -> Result<String, String> {
        target_ir(cli, input, android::source)
    }

    fn build(&self, cli: &Cli, input: &CompilationInput, out: &Path) -> Result<(), ExitCode> {
        let (program, path) = (input.backend_program(), input.debug_path());
        let scope = scope(cli, input);
        android::build(path, program, out, cli.target, &scope, &cli.memory)
    }

    fn run(&self, _: &Cli, _: &CompilationInput) -> ExitCode {
        fail("Android libraries must run inside a host app; use --compile")
    }
}

/// A desktop archive built on its own system [GPUI-HOST-TARGETS].
struct Desktop;

impl Driver for Desktop {
    fn options(&self, cli: &Cli) -> Result<(), ExitCode> {
        desktop::validate(cli, cli.target)
    }

    fn text(&self, cli: &Cli, input: &CompilationInput) -> Result<String, String> {
        target_ir(cli, input, desktop::source)
    }

    fn build(&self, cli: &Cli, input: &CompilationInput, out: &Path) -> Result<(), ExitCode> {
        let (program, path) = (input.backend_program(), input.debug_path());
        desktop::build(cli, path, program, out, cli.target, &scope(cli, input))
    }

    fn run(&self, _: &Cli, _: &CompilationInput) -> ExitCode {
        fail("Desktop app libraries must run inside an Osprey Native desktop host (https://ospreynative.dev/). Build the library with --compile.")
    }
}

/// A shared library a Python interpreter loads.
struct Python;

impl Driver for Python {
    fn options(&self, cli: &Cli) -> Result<(), ExitCode> {
        python_target::validate(cli)
    }

    fn text(&self, cli: &Cli, input: &CompilationInput) -> Result<String, String> {
        target_ir(cli, input, python_target::source)
    }

    fn build(&self, cli: &Cli, input: &CompilationInput, out: &Path) -> Result<(), ExitCode> {
        python_target::build(cli, input, out)
    }

    fn run(&self, _: &Cli, _: &CompilationInput) -> ExitCode {
        fail("Python libraries must run inside a Python host; use python -m osprey")
    }
}
