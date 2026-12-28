//! Linking support for the compiler driver.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

mod version;
#[cfg(test)]
pub(crate) use version::own_stamp;
pub(crate) use version::{compiler_version, read_own_runtime};

/// Assemble the link arguments — everything a compiled binary needs beyond
/// libc: the prebuilt C runtime static library (the HTTP superset when the
/// program touches HTTP/WebSocket, else the fiber runtime), OpenSSL for HTTP,
/// and any `// @link:` / `// @linkdir:` FFI directives (e.g. `-lsqlite3`).
/// Implements [FFI-LINK-DIRECTIVES].
pub(super) fn link_args(ir: &str, source: &str, memory: &str) -> Result<Vec<String>, String> {
    let uses_http = uses_http(ir);
    let uses_gpu = ir.contains("@osprey_gpu_");
    let linux_gpu = cfg!(target_os = "linux") && uses_gpu;
    let mut args = vec![runtime_archive(uses_http, memory)?];
    if uses_http {
        args.extend(openssl_flags());
    }
    // The Linux GPU archive itself uses libm, even when the IR does not.
    args.extend(platform_flags(uses_http, linux_gpu || needs_libm(ir)));
    if cfg!(target_os = "macos") && uses_gpu {
        args.extend(["-framework", "Foundation", "-framework", "Metal"].map(str::to_owned));
    }
    if linux_gpu {
        args.extend(["-ldl", "-pthread"].map(str::to_owned));
    }
    args.extend(source.lines().filter_map(ffi_flag));
    Ok(args)
}

/// Whether a program needs the HTTP archive and OpenSSL: HTTP, WebSocket, or the extern-callable
/// TLS session, file server and media render, which live in that archive [FFI-TLS-CLIENT]
/// [FFI-FILE-SERVER] [FFI-MEDIA-RENDER].
pub(crate) fn uses_http(ir: &str) -> bool {
    ["http", "websocket"]
        .iter()
        .chain(&HTTP_RUNTIME_EXTERNS)
        .any(|prefix| ir.contains(&format!("@{prefix}")))
}

/// The prefixes of the `extern fn`s the HTTP archive itself defines, so a program that declares
/// one links it from the archive rather than asking a host for it.
pub(crate) const HTTP_RUNTIME_EXTERNS: [&str; 4] = [
    "osprey_tls_",
    "osprey_net_",
    "osprey_file_server_",
    "osprey_media_",
];

/// The prefix of the `extern fn`s every runtime archive defines itself ([NATIVE-SHM-SCENE]), so a
/// library that writes into the shared bridge never asks its host for them.
pub(crate) const BRIDGE_RUNTIME_EXTERN: &str = "osp_native_";

fn runtime_archive(http: bool, memory: &str) -> Result<String, String> {
    let base = if http {
        "libhttp_runtime"
    } else {
        "libfiber_runtime"
    };
    let name = runtime_name(base, memory);
    let archive = find_runtime_lib(&name).ok_or_else(|| {
        format!("{name} not found beside this compiler; reinstall Osprey, or run `make _runtime` in a checkout")
    })?;
    read_own_runtime(&archive).map(|_| archive)
}

pub(crate) fn runtime_name(base: &str, memory: &str) -> String {
    // [MEM-BACKENDS]: the reclaiming backend is an archive swap.
    let (stem, extension) = base.rsplit_once('.').unwrap_or((base, "a"));
    format!("{stem}_{memory}.{extension}")
}

/// The IR spellings that reach libm: `frem` may lower to `fmod`
/// [FLOAT-IEEE-RESULTS], and the float functions [BUILTIN-MATH] and its
/// sections are libm calls — the trig/log/pow intrinsics lower to them and
/// the rest are called by name. `llvm.sqrt.f64` is deliberately absent: sqrt
/// lives in libc on every target the compiler links against.
const LIBM_SPELLINGS: [&str; 29] = [
    "frem ",
    "@llvm.exp.f64",
    "@llvm.log.f64",
    "@llvm.sin.f64",
    "@llvm.cos.f64",
    "@llvm.log2.f64",
    "@llvm.log10.f64",
    "@llvm.pow.f64",
    "@llvm.copysign.f64",
    "@llvm.floor.f64",
    "@llvm.ceil.f64",
    "@llvm.trunc.f64",
    "@llvm.roundeven.f64",
    "@tan(",
    "@tanh(",
    "@asin(",
    "@acos(",
    "@atan(",
    "@atan2(",
    "@sinh(",
    "@cosh(",
    "@asinh(",
    "@acosh(",
    "@atanh(",
    "@log1p(",
    "@expm1(",
    "@erf(",
    "@erfc(",
    "@hypot(",
];

fn needs_libm(ir: &str) -> bool {
    LIBM_SPELLINGS
        .iter()
        .any(|spelling| ir.contains(spelling) || ir.contains(&binary32_spelling(spelling)))
}

/// The `float32` form of a libm spelling: `@llvm.exp.f32` and `@tanhf(`.
fn binary32_spelling(spelling: &str) -> String {
    spelling.replace(".f64", ".f32").replace('(', "f(")
}

/// The linker flag that reserves an 8 MiB main-thread stack on Windows.
const WINDOWS_MAIN_STACK: &str = "-Wl,--stack,8388608";

/// Keeps the build time out of a Windows executable [TESTING-NATIVE-REPEATABLE].
const WINDOWS_NO_TIMESTAMP: &str = "-Wl,--no-insert-timestamp";

/// What every Windows executable needs beyond libc: no build time, an 8 MiB stack,
/// winpthreads, and for HTTP/TLS clients Winsock plus `CryptoAPI` (`CertOpenStore`
/// for the Windows ROOT certificate store, #492).
fn windows_platform_flags(http: bool) -> Vec<String> {
    let mut flags = vec![
        WINDOWS_NO_TIMESTAMP.into(),
        WINDOWS_MAIN_STACK.into(),
        "-lpthread".into(),
    ];
    if http {
        flags.push("-lws2_32".into());
        flags.push("-lcrypt32".into());
    }
    flags
}

fn platform_flags(http: bool, libm: bool) -> Vec<String> {
    let mut flags = Vec::new();
    // Place libraries after the object/archive that references their symbols.
    if cfg!(unix) && libm {
        flags.push("-lm".into());
    }
    if cfg!(target_os = "macos") {
        flags.push("-Wl,-dead_strip".into());
    } else if cfg!(target_os = "linux") {
        flags.push("-Wl,--gc-sections".into());
    }
    if cfg!(windows) {
        flags.extend(windows_platform_flags(http));
    }
    flags
}

fn ffi_flag(line: &str) -> Option<String> {
    directive(line, "link")
        .map(|lib| format!("-l{lib}"))
        .or_else(|| directive(line, "linkdir").map(|dir| format!("-L{dir}")))
}

/// The operating system a native build runs on, as a qualified directive
/// names it: `// @link(windows): ospgfx` links only a Windows executable.
const NATIVE_OS: &str = if cfg!(target_os = "windows") {
    "windows"
} else if cfg!(target_os = "macos") {
    "macos"
} else {
    "linux"
};

/// The trimmed value of a `// @<key>:` FFI directive line, or of one qualified
/// with this build's operating system (accepting the space-less `//@` spelling
/// too), or `None` if `line` is neither. Implements [FFI-LINK-DIRECTIVES].
pub(super) fn directive<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    unscoped(line, key).or_else(|| unscoped(line, &format!("{key}({NATIVE_OS})")))
}

fn unscoped<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let t = line.trim();
    t.strip_prefix(&format!("// @{key}:"))
        .or_else(|| t.strip_prefix(&format!("//@{key}:")))
        .map(str::trim)
}

/// The first unqualified link directive in `source`, as a capability name. An
/// app-library archive carries no library and its host does the linking, so
/// such a target refuses the directive instead of silently dropping it; a
/// directive qualified with a native operating system does not apply there.
/// Implements [FFI-LINK-DIRECTIVES] and [IOS-TARGET-CAPABILITIES].
pub(crate) fn unscoped_link_directive(source: &str) -> Option<String> {
    source.lines().find_map(|line| {
        ["link", "linkdir"].iter().find_map(|key| {
            unscoped(line, key).map(|value| format!("link directive `// @{key}: {value}`"))
        })
    })
}

/// Search for a runtime static lib in the folder `OSPREY_RUNTIME_DIR` names, then
/// in the conventional install/build locations, never in the working directory,
/// which may be another version's checkout [FFI-LINK-OWN-RUNTIME]: next to the
/// `osprey` executable, then below each of its ancestors (covering arbitrary
/// in-workspace Cargo target/profile nesting, release-tarball layouts and an
/// installed `<prefix>/bin` + `<prefix>/lib` pair such as Homebrew's), the
/// compile-time workspace as a development fallback, then the system lib dir.
pub(crate) fn find_runtime_lib(lib: &str) -> Option<String> {
    let folders = std::env::current_exe().map_or_else(|_| Vec::new(), executable_folders);
    named_runtime_lib(lib)
        .into_iter()
        .chain(runtime_lib_candidates(lib, &folders))
        .find(|candidate| Path::new(candidate).exists())
}

/// The folder `executable` really is in, then the one it was started from: a Mac
/// reports the link that a shell found, and the runtime is not beside that.
fn executable_folders(executable: PathBuf) -> Vec<PathBuf> {
    let mut paths = vec![
        osprey_project::paths::canonical_or_given(&executable),
        executable,
    ];
    paths.dedup();
    paths
        .iter()
        .filter_map(|path| path.parent().map(Path::to_path_buf))
        .collect()
}

/// `lib` in the folder a host kit names for the archives it carries. An empty
/// name is no folder, not the working directory.
fn named_runtime_lib(lib: &str) -> Option<String> {
    std::env::var_os("OSPREY_RUNTIME_DIR")
        .filter(|folder| !folder.is_empty())
        .map(|folder| Path::new(&folder).join(lib).display().to_string())
}

/// `archive`, unless it was built in a checkout whose runtime sources have
/// changed since. Mobile build receipts identify the sources in that slice;
/// other checkout archives retain the conservative source check. A shipped archive has
/// no sources beside it and is taken as built. Either has to be this compiler's
/// own [FFI-LINK-OWN-RUNTIME].
pub(crate) fn fresh_runtime(archive: &str) -> Result<String, String> {
    let path = Path::new(archive);
    let built = modified(path);
    let newer = checkout_runtime(path)
        .and_then(|sources| newest_source(&sources, path))
        .filter(|(_, changed)| built.is_some_and(|built| *changed > built));
    match newer {
        Some((source, _)) => Err(format!(
            "{archive} is older than {}; rebuild it with `make {}`",
            source.display(),
            rebuild_goal(path)
        )),
        None => read_own_runtime(archive).map(|_| archive.to_owned()),
    }
}

/// `src/toolchain/compiler/runtime` beside an archive in `src/toolchain/compiler/bin` or `src/toolchain/compiler/lib`.
fn checkout_runtime(archive: &Path) -> Option<PathBuf> {
    let directory = archive.parent()?;
    let compiler = directory.parent()?;
    let in_checkout = matches!(directory.file_name()?.to_str()?, "bin" | "lib")
        && compiler.file_name()?.to_str()? == "compiler";
    in_checkout.then(|| compiler.join("runtime"))
}

fn newest_source(directory: &Path, archive: &Path) -> Option<(PathBuf, std::time::SystemTime)> {
    let selected = runtime_inputs(archive);
    std::fs::read_dir(directory)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| runtime_source_selected(path, selected.as_ref()))
        .filter_map(|path| modified(&path).map(|changed| (path, changed)))
        .max_by_key(|(_, changed)| *changed)
}

fn runtime_source_selected(path: &Path, selected: Option<&BTreeSet<String>>) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("c" | "h" | "m" | "metal")
    ) && selected.is_none_or(|names| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| names.contains(name))
    })
}

/// Mobile builders record the selected units and headers beside each archive.
/// Missing or unusable receipts retain the conservative checkout-wide check.
fn runtime_inputs(archive: &Path) -> Option<BTreeSet<String>> {
    let receipt = std::fs::read_to_string(archive.with_extension("a.inputs")).ok()?;
    let names: BTreeSet<_> = receipt.lines().filter_map(runtime_input_name).collect();
    (!names.is_empty()).then_some(names)
}

fn runtime_input_name(line: &str) -> Option<String> {
    let mut fields = line.split_whitespace();
    let _checksum = fields.next()?.parse::<u64>().ok()?;
    let _size = fields.next()?.parse::<u64>().ok()?;
    let path = Path::new(fields.next()?);
    path.parent()?
        .ends_with("compiler/runtime")
        .then(|| path.file_name()?.to_str().map(str::to_owned))?
}

fn modified(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
}

/// The make goal that builds an archive: `libosprey_runtime_macos.a` is
/// built by `_runtime_macos`.
fn rebuild_goal(archive: &Path) -> String {
    let name = archive
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    format!(
        "_{}",
        name.trim_start_matches("libosprey_").trim_end_matches(".a")
    )
}

pub(super) fn runtime_lib_candidates(lib: &str, folders: &[PathBuf]) -> Vec<String> {
    let mut roots = Vec::new();
    for dir in folders {
        roots.push(dir.join(lib).display().to_string());
        for ancestor in dir.ancestors() {
            roots.extend(library_paths(
                ancestor,
                lib,
                &[
                    "src/toolchain/compiler/lib",
                    "src/toolchain/compiler/bin",
                    "bin",
                    "lib",
                ],
            ));
        }
    }
    roots.extend(workspace_libraries(lib));
    roots.push(format!("/usr/local/lib/{lib}"));
    roots
}

fn workspace_libraries(lib: &str) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    library_paths(
        &root,
        lib,
        &["src/toolchain/compiler/lib", "src/toolchain/compiler/bin"],
    )
}

fn library_paths(root: &Path, library: &str, directories: &[&str]) -> Vec<String> {
    directories
        .iter()
        .map(|directory| root.join(directory).join(library).display().to_string())
        .collect()
}

/// OpenSSL link flags, searching the conventional Homebrew/system lib dirs.
pub(super) fn openssl_flags() -> Vec<String> {
    for dir in [
        "/opt/homebrew/opt/openssl@3/lib",
        "/opt/homebrew/lib",
        "/usr/local/opt/openssl@3/lib",
        "/usr/local/lib",
    ] {
        if Path::new(dir).join("libssl.dylib").exists() {
            return vec![format!("-L{dir}"), "-lssl".into(), "-lcrypto".into()];
        }
    }
    vec!["-lssl".into(), "-lcrypto".into()]
}

#[cfg(test)]
#[path = "linking_tests.rs"]
mod tests;
