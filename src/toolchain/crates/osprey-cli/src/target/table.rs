//! The rows the toolchain ships [TARGET-MODEL-TABLE] [TARGET-MODEL-NAMES].
//! A project's own rows join them through its manifest [TARGET-EXTERNAL].

use super::capability::{
    DIRECTORIES, FERROUI_IMPORTS, FIBERS, FOREIGN_CALLS, LINK_DIRECTIVES, TERMINAL, TLS_AND_MEDIA,
};
use super::{Artifact, Emitter, Memory, Platform, Sdk, Step, Target};

/// The number of shipped rows. The first is the default target.
pub(super) const ROWS: usize = 12;

/// A host application owns sockets, processes and linking, and a suspended
/// continuation cannot outlive its synchronous call [IOS-TARGET-CAPABILITIES].
const ARCHIVE_CAPABILITIES: [&str; 5] =
    [FIBERS, TLS_AND_MEDIA, TERMINAL, DIRECTORIES, FOREIGN_CALLS];
/// One thread, no sockets, no directories [WASM-TARGET-CAPABILITIES].
const WASM_CAPABILITIES: [&str; 2] = [FIBERS, LINK_DIRECTIVES];
/// The page supplies `FerroUI`'s C ABI to a module the compiler joins itself [FERROUI-WASM].
const WASM_DIRECT_CAPABILITIES: [&str; 3] = [FIBERS, LINK_DIRECTIVES, FERROUI_IMPORTS];
/// The interpreter owns scheduling and the network.
const PYTHON_CAPABILITIES: [&str; 4] = [TERMINAL, DIRECTORIES, FOREIGN_CALLS, LINK_DIRECTIVES];

/// Hosted runtimes provide no tracing roots, so ARC is their default [MEM-BACKENDS].
const HOSTED_MEMORY: [Memory; 2] = [Memory::Arc, Memory::Ownership];

pub(super) fn rows() -> [Target; ROWS] {
    [
        native(),
        wasm32(),
        wasm32_direct(),
        apple("ios", "iOS", "ios", "iphoneos", "arm64-apple-ios15.0"),
        apple(
            "ios-sim",
            "iOS",
            "ios",
            "iphonesimulator",
            "arm64-apple-ios15.0-simulator",
        ),
        apple("macos", "macOS", "macos", "macosx", "arm64-apple-macos12.0"),
        android("android-arm64", "aarch64", "aarch64-linux-android26"),
        android("android-x64", "x86_64", "x86_64-linux-android26"),
        desktop("linux-x64", "Linux", "linux", "x86_64"),
        desktop("linux-arm64", "Linux", "linux", "aarch64"),
        desktop("windows-x64", "Windows", "windows", "x86_64"),
        python(),
    ]
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

fn platform(name: &str, triple: &str, os: &str, arch: &str, sdk: Sdk) -> Platform {
    Platform {
        name: name.into(),
        triple: triple.into(),
        os: os.into(),
        arch: arch.into(),
        pointer_bits: if arch == "wasm32" { 32 } else { 64 },
        sdk,
    }
}

fn native() -> Target {
    Target {
        name: "native".into(),
        platform: platform("native", "", "", "", Sdk::Host),
        emitter: Emitter::Llvm,
        artifact: Artifact::Executable,
        steps: vec![Step::Clang],
        memory: vec![Memory::Gc, Memory::Arc, Memory::Ownership],
        capabilities: words(&super::capability::ALL),
        runtime: "libfiber_runtime.a".into(),
        internal: false,
    }
}

fn wasm32() -> Target {
    Target {
        name: "wasm32".into(),
        platform: platform("wasm32", "wasm32-wasip1", "wasi", "wasm32", Sdk::Wasi),
        artifact: Artifact::WasmModule,
        steps: vec![Step::Clang, Step::WasmLd],
        memory: HOSTED_MEMORY.to_vec(),
        capabilities: words(&WASM_CAPABILITIES),
        runtime: "libosprey_runtime_wasm.a".into(),
        ..native()
    }
}

/// The same module with no LLVM tool: the compiler writes it and joins the
/// runtime module the release ships [WASM-TARGET-DIRECT].
fn wasm32_direct() -> Target {
    Target {
        name: "wasm32-direct".into(),
        emitter: Emitter::Wasm,
        steps: Vec::new(),
        runtime: "osprey_runtime_wasm.wasm".into(),
        capabilities: words(&WASM_DIRECT_CAPABILITIES),
        ..wasm32()
    }
}

/// A static archive a host application links [IOS-HOST-ABI].
fn archive(name: &str, platform: Platform, runtime: &str) -> Target {
    Target {
        name: name.into(),
        platform,
        artifact: Artifact::HostArchive,
        steps: vec![Step::Clang, Step::Archive],
        memory: HOSTED_MEMORY.to_vec(),
        capabilities: words(&ARCHIVE_CAPABILITIES),
        runtime: runtime.into(),
        ..native()
    }
}

/// The SDK, triple and runtime archive describe one slice [IOS-TARGET-TRIPLE].
fn apple(name: &str, shown: &str, os: &str, sdk: &str, triple: &str) -> Target {
    let sdk = Sdk::Xcode { name: sdk.into() };
    let runtime = format!("libosprey_runtime_{}.a", name.replace('-', "_"));
    archive(name, platform(shown, triple, os, "aarch64", sdk), &runtime)
}

/// Architecture and minimum platform API are inseparable [ANDROID-TARGET-TRIPLE].
fn android(name: &str, arch: &str, triple: &str) -> Target {
    let runtime = format!("libosprey_runtime_{}.a", name.replace('-', "_"));
    archive(
        name,
        platform("Android", triple, "android", arch, Sdk::Ndk),
        &runtime,
    )
}

/// A desktop slice builds on its own system and bundles the native runtime [GPUI-HOST-TARGETS].
fn desktop(name: &str, shown: &str, os: &str, arch: &str) -> Target {
    archive(
        name,
        platform(shown, "", os, arch, Sdk::Host),
        "libfiber_runtime.a",
    )
}

fn python() -> Target {
    Target {
        name: "python".into(),
        platform: platform("Python", "", "", "", Sdk::Host),
        artifact: Artifact::PythonLibrary,
        memory: HOSTED_MEMORY.to_vec(),
        capabilities: words(&PYTHON_CAPABILITIES),
        runtime: String::new(),
        ..native()
    }
}
