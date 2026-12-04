//! Apple app-logic archives with a generated C interface: iPhone, the iOS
//! Simulator and the Mac share one boundary. [IOS-TARGET] [IOS-TARGET-MACOS]

use crate::ios_abi;
use crate::target::{Sdk, Target};
use crate::toolchain::{fail, publish, run_tool, tool, write, Scratch};
use crate::{find_runtime_lib, Cli};
use osprey_ast::Program;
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
        Some(&format!(
            "a Swift host (see src/osprey/examples/{}/)",
            target.platform.os
        )),
    )
}

/// Emit the app's C ABI and LLVM implementation before any toolchain work.
/// Implements [IOS-HOST-ABI] and [IOS-TARGET-ENTRY].
pub(crate) fn source(
    program: &Program,
    path: &str,
    target: &Target,
    scope: &ios_abi::ExportScope,
) -> Result<(String, String), String> {
    // Apple ARM64 zero-extends a C bool in both slices.
    ios_abi::source(program, path, target, true, scope)
}

/// Compile an ARM64 static archive, bundling the matching C runtime, plus its
/// sibling C header. The Swift app supplies the executable entry and imports.
/// Implements [IOS-TARGET-LINK].
pub(crate) fn build(
    path: &str,
    program: &Program,
    out: &Path,
    target: &Target,
    scope: &ios_abi::ExportScope,
    memory: &str,
) -> Result<(), ExitCode> {
    validate_output(out, target).map_err(|e| fail(&e))?;
    let (ir, header) = source(program, path, target, scope).map_err(|e| fail(&e))?;
    let sdk = sdk_path(target)?;
    let runtime = find_runtime_lib(&target.runtime_archive(memory))
        .ok_or_else(|| fail(&missing_runtime(target, memory)))?;
    let runtime = crate::linking::fresh_runtime(&runtime).map_err(|e| fail(&e))?;
    let scratch = Scratch::new(path, sdk_name(target))?;
    write(&scratch.path.join("app.ll"), &ir)?;
    let obj = scratch.path.join("app.o");
    xcrun(
        target,
        &compile_args(&scratch.path.join("app.ll"), &obj, &sdk, target),
    )?;
    let archive = scratch.path.join("app.a");
    xcrun(target, &archive_args(&obj, &runtime, &archive))?;
    publish(&archive, out, &header)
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

fn compile_args(ll: &Path, obj: &Path, sdk: &Path, target: &Target) -> Vec<String> {
    let flags = [
        "clang".to_string(),
        format!("--target={}", target.platform.triple),
        "-isysroot".into(),
        sdk.display().to_string(),
        "-O2".into(),
    ];
    crate::desktop::object_argv(&flags, ll, obj)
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
