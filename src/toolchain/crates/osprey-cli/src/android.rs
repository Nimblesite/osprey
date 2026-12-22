//! Android app-logic archives, lowered with the NDK. [ANDROID-TARGET]

use crate::target::Target;
use crate::toolchain::{fail, publish, run_tool, write, Scratch};
use crate::{find_runtime_lib, ios_abi, Cli};
use osprey_ast::Program;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Unsupported options fail even when only checking a program. [ANDROID-TARGET-OPTIONS]
pub(crate) fn validate(cli: &Cli) -> Result<(), ExitCode> {
    crate::reject_cross_target_options(
        cli,
        "Android",
        Some("an Osprey Native Android host (https://ospreynative.dev/)"),
    )
}

pub(crate) fn source(
    program: &Program,
    path: &str,
    target: &Target,
    scope: &ios_abi::ExportScope,
) -> Result<(String, String), String> {
    // AAPCS64 leaves bool extension to the callee; x86-64 requires zeroext.
    ios_abi::source(
        program,
        path,
        target,
        target.zero_extends_bool(),
        scope,
        None,
    )
}

/// Bundle generated PIC code and the matching runtime. [ANDROID-TARGET-LINK]
pub(crate) fn build(
    path: &str,
    program: &Program,
    out: &Path,
    target: &Target,
    scope: &ios_abi::ExportScope,
    memory: &str,
) -> Result<(), ExitCode> {
    crate::toolchain::validate_archive_output(out, "Android").map_err(|e| fail(&e))?;
    let (ir, header) = source(program, path, target, scope).map_err(|e| fail(&e))?;
    let bin = ndk_bin().map_err(|e| fail(&e))?;
    let runtime = find_runtime_lib(&target.runtime_archive(memory)).ok_or_else(|| {
        fail(&format!(
            "{} not found; run `make _runtime_android`",
            target.runtime_archive(memory)
        ))
    })?;
    let runtime = crate::linking::fresh_runtime(&runtime).map_err(|e| fail(&e))?;
    let scratch = Scratch::new(path, &target.name)?;
    let ll = scratch.path.join("app.ll");
    let obj = scratch.path.join("app.o");
    let archive = scratch.path.join("app.a");
    write(&ll, &ir)?;
    ndk_tool(&bin, "clang", &compile_args(target, &ll, &obj))?;
    ndk_tool(
        &bin,
        "llvm-ar",
        &[
            "qcsL".into(),
            archive.display().to_string(),
            obj.display().to_string(),
            runtime,
        ],
    )?;
    publish(&archive, out, &header)
}

fn compile_args(target: &Target, ll: &Path, obj: &Path) -> Vec<String> {
    let flags = [
        format!("--target={}", target.platform.triple),
        "-O2".into(),
        "-fPIC".into(),
    ];
    crate::desktop::object_argv(&flags, ll, obj)
}

fn ndk_tool(bin: &Path, name: &str, args: &[String]) -> Result<(), ExitCode> {
    run_tool(
        &bin.join(name).display().to_string(),
        args,
        "install the Android NDK and set ANDROID_NDK_HOME",
    )
}

/// Explicit NDK selection wins; otherwise choose the newest SDK side-by-side installation.
pub(crate) fn ndk_bin() -> Result<PathBuf, String> {
    let ndk = std::env::var_os("ANDROID_NDK_HOME")
        .or_else(|| std::env::var_os("ANDROID_NDK_ROOT"))
        .map(PathBuf::from)
        .or_else(|| sdk_root().and_then(|sdk| newest_directory(&sdk.join("ndk"))))
        .ok_or("Android NDK not found; install it with Android Studio and set ANDROID_NDK_HOME")?;
    let host = match std::env::consts::OS {
        "macos" => "darwin-x86_64",
        "linux" => "linux-x86_64",
        other => return Err(format!("Android NDK host `{other}` is not supported")),
    };
    let bin = ndk.join("toolchains/llvm/prebuilt").join(host).join("bin");
    if !bin.join("clang").is_file() {
        return Err(format!("Android NDK clang not found in {}", bin.display()));
    }
    Ok(bin)
}

fn sdk_root() -> Option<PathBuf> {
    std::env::var_os("ANDROID_HOME")
        .or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home).join(if cfg!(target_os = "macos") {
                    "Library/Android/sdk"
                } else {
                    "Android/Sdk"
                })
            })
        })
}

fn newest_directory(root: &Path) -> Option<PathBuf> {
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .max_by_key(|path| {
            path.file_name().map(|name| {
                name.to_string_lossy()
                    .split('.')
                    .map(|part| part.parse::<u32>().unwrap_or(0))
                    .collect::<Vec<_>>()
            })
        })
}

#[cfg(test)]
#[path = "android_tests.rs"]
mod tests;
