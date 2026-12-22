//! Apple app-logic archives with a generated C interface: iPhone, the iOS
//! Simulator and the Mac share one boundary. [IOS-TARGET] [IOS-TARGET-MACOS]

use crate::ios_abi;
use crate::native::{ir_driver_flags, sidecar, NativeOptions};
use crate::project::CompilationInput;
use crate::target::{Sdk, Target};
use crate::toolchain::{fail, publish, run_tool, tool, write, Scratch};
use crate::{find_runtime_lib, Cli};
use osprey_ast::Program;
use osprey_codegen::DebugSource;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const TOOLCHAIN_HINT: &str = "install Xcode and select it with xcode-select";

/// The Xcode SDK of an Apple row. The SDK, LLVM triple and runtime archive
/// describe the same platform because one row states all three.
fn sdk_name(target: &Target) -> &str {
    match &target.platform.sdk {
        Sdk::Xcode { name } => name,
        Sdk::Host | Sdk::Ndk | Sdk::Wasi => "",
    }
}

/// The diagnostic for a slice whose runtime archive has not been built. The
/// `make` goal and the example directory are named for the operating system.
fn missing_runtime(target: &Target, memory: &str) -> String {
    format!(
        "{} not found — run `make -C src/toolchain/targets/{} examples` to build the {} runtime",
        target.runtime_archive(memory),
        target.platform.os,
        target.platform.name
    )
}

/// Refuse native-only settings before invoking the cross compiler.
/// Implements [IOS-TARGET-OPTIONS].
pub(crate) fn validate(cli: &Cli, target: &Target) -> Result<(), ExitCode> {
    crate::reject_cross_target_options(
        cli,
        &target.platform.name,
        Some("a Swift host (see the ios example in https://github.com/Nimblesite/osprey-examples)"),
    )
}

/// The source identity a debug archive's DWARF names; `None` without `--debug`.
/// Implements [IOS-TARGET-DEBUG].
pub(crate) fn debug_source(cli: &Cli, input: &CompilationInput) -> Option<DebugSource> {
    let kind = NativeOptions::from_cli(cli).kind;
    kind.wants_debug_info().then(|| input.debug_source())
}

/// Emit the app's C ABI and LLVM implementation before any toolchain work.
/// Implements [IOS-HOST-ABI] and [IOS-TARGET-ENTRY].
pub(crate) fn source(
    program: &Program,
    path: &str,
    target: &Target,
    scope: &ios_abi::ExportScope,
    debug: Option<DebugSource>,
) -> Result<(String, String), String> {
    // Apple ARM64 zero-extends a C bool in both slices.
    ios_abi::source(program, path, target, true, scope, debug)
}

/// Compile an ARM64 static archive, bundling the matching C runtime, plus its
/// sibling C header. The Swift app supplies the executable entry and imports.
/// Implements [IOS-TARGET-LINK].
pub(crate) fn build(
    cli: &Cli,
    input: &CompilationInput,
    out: &Path,
    scope: &ios_abi::ExportScope,
) -> Result<(), ExitCode> {
    let (path, target, memory) = (input.debug_path(), cli.target, cli.memory.as_str());
    validate_output(out, target).map_err(|e| fail(&e))?;
    let debug = debug_source(cli, input);
    let (ir, header) =
        source(input.backend_program(), path, target, scope, debug).map_err(|e| fail(&e))?;
    preserve_ir(cli, out, &ir)?;
    let sdk = sdk_path(target)?;
    let runtime = find_runtime_lib(&target.runtime_archive(memory))
        .ok_or_else(|| fail(&missing_runtime(target, memory)))?;
    let runtime = crate::linking::fresh_runtime(&runtime).map_err(|e| fail(&e))?;
    let scratch = Scratch::new(path, sdk_name(target))?;
    let ll = scratch.path.join("app.ll");
    write(&ll, &ir)?;
    let obj = scratch.path.join("app.o");
    let policy = build_policy(cli, &ll);
    xcrun(target, &compile_args(&ll, &obj, &sdk, target, &policy))?;
    let archive = scratch.path.join("app.a");
    xcrun(target, &archive_args(&obj, &runtime, &archive))?;
    publish(&archive, out, &header)
}

/// `--debug-preserve-ir` keeps the exact IR beside the archive, before clang can fail.
fn preserve_ir(cli: &Cli, out: &Path, ir: &str) -> Result<(), ExitCode> {
    if !cli.debug_options.preserve_ir {
        return Ok(());
    }
    crate::toolchain::create_parent(out)?;
    write(&sidecar(out, ".ll"), ir)
}

/// A debug archive takes the native debug policy; any other build is `-O2`.
/// Implements [IOS-TARGET-DEBUG].
fn build_policy(cli: &Cli, ll: &Path) -> Vec<String> {
    if cli.debug {
        ir_driver_flags(ll, NativeOptions::from_cli(cli))
    } else {
        vec!["-O2".into()]
    }
}

fn validate_output(out: &Path, target: &Target) -> Result<(), String> {
    crate::toolchain::validate_archive_output(out, &target.platform.name)
}

fn sdk_path(target: &Target) -> Result<PathBuf, ExitCode> {
    let runner = tool("OSPREY_XCRUN", "xcrun");
    let output = Command::new(&runner)
        .args(["--sdk", sdk_name(target), "--show-sdk-path"])
        .output()
        .map_err(|e| {
            fail(&format!(
                "could not invoke {runner}: {e} — {TOOLCHAIN_HINT}"
            ))
        })?;
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    if !output.status.success() || !path.is_dir() {
        return Err(fail(&format!(
            "{} SDK unavailable: {} — {TOOLCHAIN_HINT}",
            sdk_name(target),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(path)
}

fn xcrun(target: &Target, args: &[String]) -> Result<(), ExitCode> {
    let mut invocation = vec!["--sdk".to_string(), sdk_name(target).to_string()];
    invocation.extend_from_slice(args);
    run_tool(&tool("OSPREY_XCRUN", "xcrun"), &invocation, TOOLCHAIN_HINT)
}

fn compile_args(
    ll: &Path,
    obj: &Path,
    sdk: &Path,
    target: &Target,
    policy: &[String],
) -> Vec<String> {
    let flags = [
        "clang".to_string(),
        format!("--target={}", target.platform.triple),
        "-isysroot".into(),
        sdk.display().to_string(),
    ];
    crate::desktop::object_argv(&[&flags, policy].concat(), ll, obj)
}

fn archive_args(obj: &Path, runtime: &str, out: &Path) -> Vec<String> {
    vec![
        "libtool".to_string(),
        "-static".to_string(),
        "-o".to_string(),
        out.display().to_string(),
        obj.display().to_string(),
        runtime.to_string(),
    ]
}

#[cfg(test)]
#[path = "ios_tests.rs"]
mod tests;
