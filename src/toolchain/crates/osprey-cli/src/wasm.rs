//! WebAssembly (`wasm32-wasip1`) backend driver. [WASM-TARGET]
//!
//! Osprey codegen already emits target-agnostic textual LLVM IR
//! [WASM-TARGET-IR] (no triple or datalayout; `int` is `i64`; pointers
//! round-trip through `i64`, which is safe
//! on wasm32 since addresses fit in 32 bits). This module turns that IR into a
//! browser-ready `.wasm`:
//!
//!   1. append a `__main_void` entry thunk (see [`with_entry_thunk`]);
//!   2. clang lowers the IR to a wasm object — `-c` only, because stock
//!      Homebrew/apt LLVM does not ship a wasm compiler-rt archive;
//!   3. `wasm-ld` links `crt1-command.o` + that object + the portable wasm
//!      runtime archive (`libosprey_runtime_wasm_arc.a`, `make -C src/toolchain/website wasm`) + libc. The
//!      runtime supplies the standard `__multi3` helper used when LLVM lowers
//!      checked i64 multiplication through a widened intermediate.
//!
//! Driving `wasm-ld` directly — rather than the clang link driver — is what lets
//! step 3 control the exact link line and sidestep the missing builtins archive.
//! The result is a command module (`_start` → `__wasm_call_ctors` →
//! `__main_void`) that runs uniformly under `wasmtime`, Node's WASI and a browser
//! WASI shim. The non-portable runtime (fibers/socket HTTP/FFI) is out of scope:
//! a program that references those symbols fails at link with a clear undefined
//! symbol, not silently. Browser UI messaging uses the portable `osprey_web`
//! host ABI below.

use crate::target::Target;
use crate::toolchain::{fail, run_tool, tool};
use crate::{find_runtime_lib, scratch_stem};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// The WASI Preview 1 target triple.
/// Implements [WASM-TARGET-TRIPLE].
const TRIPLE: &str = "wasm32-wasip1";
/// The ARC runtime twin `--memory=arc` links: same portable unit set with the
/// managed allocator and the ARC ownership shims. It is the wasm32 default, so
/// this is the archive a plain `--target=wasm32` build takes. [WASM-TARGET-MEMORY]
const RUNTIME_LIB_ARC: &str = "libosprey_runtime_wasm_arc.a";
/// The ownership twin `--memory=ownership` links: the same units over a heap that
/// frees each value at its one release and counts nothing [MEM-OWNERSHIP-STATIC].
const RUNTIME_LIB_OWNERSHIP: &str = "libosprey_runtime_wasm_ownership.a";
/// The managed backend a wasm32 build links when the user left `--memory` off.
/// Source-level browser event entry point. When present it is rooted and
/// exported from the otherwise command-oriented WASI module. [WASM-WEB-ABI]
const WEB_DISPATCH: &str = "osprey_web_dispatch";
/// A flattened project symbol ends in a length-prefixed, hex-encoded source
/// segment. This is the mangled terminal segment for [`WEB_DISPATCH`].
const WEB_DISPATCH_MANGLED_SUFFIX: &str = "_19x6f73707265795f7765625f6469737061746368";
/// [NATIVE-SHM-WASM] The C names of the shared native boundary every Osprey Native application
/// exports; a program that defines all three is built as a long-lived module that exports them.
const BOUNDARY: [&str; 3] = ["osprey_app_argument", "osprey_app_open", "osprey_app_event"];
/// The bridge entries a wasm host calls to open the bridge and lease each frame's rows straight
/// from linear memory, and the allocator it lends strings through.
const BRIDGE_EXPORTS: [&str; 10] = [
    "osp_native_open",
    "osp_native_frame_commit",
    "osp_native_frame_discard",
    "osp_native_acquire",
    "osp_native_child",
    "osp_native_length",
    "osp_native_view",
    "osp_native_release",
    "malloc",
    "free",
];
/// [NATIVE-SHM-WASM] The one import the shared boundary has: a host-held slice by key, which the
/// wasm host answers with text the C ABI copies before the call returns. wasm-ld leaves exactly
/// these undefined, as imports; any other undefined symbol still fails the link.
pub(crate) const HOST_IMPORTS: &[&str] = &["native_slice"];
/// What a failed tool spawn suggests installing.
const TOOLCHAIN_HINT: &str = "is the wasm toolchain installed?";

/// Lower `program` to the `.wasm` at `out` with the target's default backend.
/// [WASM-TARGET]
pub(crate) fn build(
    target: &Target,
    path: &str,
    program: &osprey_ast::Program,
    out: &Path,
) -> Result<(), ExitCode> {
    build_with_memory(
        target,
        path,
        program,
        out,
        target.default_memory(),
        &crate::ios_abi::ExportScope::EntryOnly,
    )
}

/// Lower the program with its selected managed backend [WASM-TARGET-MEMORY]
///
/// # Errors
///
/// Returns the CLI failure code if codegen fails, the toolchain (sysroot /
/// runtime archive / `wasm-ld`) is missing, or clang/`wasm-ld` exits non-zero.
pub(crate) fn build_with_memory(
    target: &Target,
    path: &str,
    program: &osprey_ast::Program,
    out: &Path,
    memory: &str,
    scope: &crate::ios_abi::ExportScope,
) -> Result<(), ExitCode> {
    build_with_options(target, path, program, out, memory, scope, None)
}

pub(crate) fn build_with_options(
    target: &Target,
    path: &str,
    program: &osprey_ast::Program,
    out: &Path,
    memory: &str,
    scope: &crate::ios_abi::ExportScope,
    arith_trace_file: Option<String>,
) -> Result<(), ExitCode> {
    crate::target_capabilities::validate(program, target)
        .map_err(|error| fail(&format!("{path}: {error}")))?;
    let web_dispatch = web_dispatch_export(program);
    let shared = shared_boundary(target, path, program, scope).map_err(|e| fail(&e))?;
    let (ir, exports) = match shared {
        Some(ir) => (ir, boundary_exports()),
        None => match program_ir_traced(program, arith_trace_file) {
            Ok(ir) => (
                with_web_dispatch_thunk(&with_entry_thunk(&ir), web_dispatch),
                Vec::new(),
            ),
            Err(e) => return Err(fail(&format!("{path}: {e}"))),
        },
    };
    let sysroot = wasi_sysroot().map_err(|e| fail(&e))?;
    let libdir = lib_dir(&sysroot).map_err(|e| fail(&e))?;
    let lib = match memory {
        "arc" => RUNTIME_LIB_ARC,
        crate::invocation::OWNERSHIP => RUNTIME_LIB_OWNERSHIP,
        other => return Err(fail(&format!("unsupported wasm32 memory backend: {other}"))),
    };
    let archive = find_runtime_lib(lib).ok_or_else(|| {
        fail(&format!(
            "{lib} not found — run `make -C src/toolchain/website wasm` to build it"
        ))
    })?;
    let obj = compile_object(&scratch_stem(path), &ir)?;
    let linked = link(&obj, &archive, &libdir, out, web_dispatch, &exports);
    drop(std::fs::remove_file(&obj));
    linked
}

/// The shared boundary's IR, when the entry file defines `argument`, `open` and `event`
/// ([NATIVE-SHM-WASM]): their C wrappers, and a WASI entry that runs the top level once.
fn shared_boundary(
    target: &Target,
    path: &str,
    program: &osprey_ast::Program,
    scope: &crate::ios_abi::ExportScope,
) -> Result<Option<String>, String> {
    if matches!(scope, crate::ios_abi::ExportScope::EntryOnly) || !names_boundary(program) {
        return Ok(None);
    }
    let (ir, abi) = crate::ios_abi::wasm_source(program, path, target, scope)?;
    let published = |name: &str| abi.exports.iter().any(|export| export.c_name == name);
    Ok(BOUNDARY.iter().all(|name| published(name)).then(|| {
        format!(
            "{ir}\ndefine i32 @__main_void() {{\n  %r = call i32 @{}()\n  ret i32 %r\n}}\n",
            crate::ios_abi::ENTRY
        )
    }))
}

/// Whether the program defines functions named as the boundary's three exports.
fn names_boundary(program: &osprey_ast::Program) -> bool {
    let defined = |source: &str| {
        let mangled = format!("_{}x{}", source.len(), hex(source));
        program.statements.iter().any(|statement| {
            matches!(statement, osprey_ast::Stmt::Function { name, .. } if name == source || name.ends_with(&mangled))
        })
    };
    ["argument", "open", "event"].into_iter().all(defined)
}

fn hex(text: &str) -> String {
    use std::fmt::Write as _;
    text.bytes().fold(String::new(), |mut out, byte| {
        // Writing to a String cannot fail.
        write!(out, "{byte:02x}").unwrap_or_default();
        out
    })
}

/// The boundary and bridge symbols a shared-boundary module exports.
fn boundary_exports() -> Vec<String> {
    BOUNDARY
        .iter()
        .chain(BRIDGE_EXPORTS.iter())
        .map(|name| (*name).to_owned())
        .collect()
}

/// Browser exports continue using module globals after the WASI entry returns.
pub(crate) fn direct_program_ir(program: &osprey_ast::Program) -> osprey_codegen::Result<String> {
    osprey_codegen::compile_direct_wasm(program, web_dispatch_export(program).is_some())
}

pub(crate) fn program_ir_traced(
    program: &osprey_ast::Program,
    arith_trace_file: Option<String>,
) -> osprey_codegen::Result<String> {
    if web_dispatch_export(program).is_some() {
        osprey_codegen::compile_wasm_library(program)
    } else if let Some(file) = arith_trace_file {
        osprey_codegen::compile_wasm_program_arith_trace(program, file)
    } else {
        osprey_codegen::compile_wasm_program(program)
    }
}

/// `--run` for wasm: build to a temp `.wasm`, then execute it under a WASI host.
pub(crate) fn run(
    target: &Target,
    path: &str,
    program: &osprey_ast::Program,
    memory: &str,
    args: &[String],
    arith_trace_file: Option<String>,
) -> ExitCode {
    let wasm = std::env::temp_dir().join(format!("{}.wasm", scratch_stem(path)));
    if let Err(code) = build_with_options(
        target,
        path,
        program,
        &wasm,
        memory,
        &crate::ios_abi::ExportScope::EntryOnly,
        arith_trace_file,
    ) {
        return code;
    }
    let code = run_host(&wasm, args);
    drop(std::fs::remove_file(&wasm));
    code
}

/// Append a `__main_void` thunk that calls Osprey's `i32 @main()`. wasi-libc's
/// `crt1-command.o` `_start` calls `__main_void`; defining it here sidesteps the
/// clang/wasi-libc `main`-mangling skew, so the command module runs identically
/// under wasmtime, Node's WASI and a browser shim. [WASM-ENTRY]
fn with_entry_thunk(ir: &str) -> String {
    format!("{ir}\ndefine i32 @__main_void() {{\n  %r = call i32 @main()\n  ret i32 %r\n}}\n")
}

/// Lower target-neutral IR to a wasm object with clang (`-c`, no link).
/// Implements [WASM-TARGET-IR] and the compile half of [WASM-TARGET-LINK].
fn compile_object(stem: &str, ir: &str) -> Result<PathBuf, ExitCode> {
    let ll = std::env::temp_dir().join(format!("{stem}.wasm.ll"));
    let obj = std::env::temp_dir().join(format!("{stem}.wasm.o"));
    if let Err(e) = std::fs::write(&ll, ir.as_bytes()) {
        return Err(fail(&format!("cannot write IR to {}: {e}", ll.display())));
    }
    let compiled = run_tool(
        &tool("OSPREY_WASM_CC", "clang"),
        &clang_argv(&ll, &obj),
        TOOLCHAIN_HINT,
    );
    drop(std::fs::remove_file(&ll));
    compiled.map(|()| obj)
}

/// Link the wasm object + runtime archive + libc into a command module.
/// Implements [WASM-TARGET-LINK].
fn link(
    obj: &Path,
    archive: &str,
    libdir: &Path,
    out: &Path,
    web_dispatch: Option<&str>,
    exports: &[String],
) -> Result<(), ExitCode> {
    let mut argv = link_argv(obj, archive, libdir, out, web_dispatch);
    argv.extend(exports.iter().map(|name| format!("--export={name}")));
    let imports = obj.with_extension("imports");
    if !exports.is_empty() {
        std::fs::write(&imports, HOST_IMPORTS.join("\n"))
            .map_err(|e| fail(&format!("cannot write {}: {e}", imports.display())))?;
        argv.push(format!("--allow-undefined-file={}", imports.display()));
    }
    let linked = run_tool(&tool("OSPREY_WASM_LD", "wasm-ld"), &argv, TOOLCHAIN_HINT);
    drop(std::fs::remove_file(&imports));
    linked
}

/// clang argv to lower textual IR to an optimized wasm object with multi-value
/// returns (`{ T, i64 }` on the Wasm stack for sealed-`Arith` functions).
fn clang_argv(ll: &Path, obj: &Path) -> Vec<String> {
    crate::desktop::object_argv(
        &[
            format!("--target={TRIPLE}"),
            "-O2".into(),
            "-mmultivalue".into(),
            "-Xclang".into(),
            "-target-abi".into(),
            "-Xclang".into(),
            "experimental-mv".into(),
        ],
        ll,
        obj,
    )
}

/// `wasm-ld` argv: the sysroot's `crt1-command.o` `_start`, the program object,
/// the runtime archive (on-demand), and libc from the sysroot lib dir.
/// Exporting `osp_alloc` and `osp_release` roots the paired allocator symbols
/// so browser hosts can copy UTF-8 request JSON into wasm memory and release
/// each buffer once `osprey_web_dispatch` returns. [WASM-WEB-ABI]
fn link_argv(
    obj: &Path,
    archive: &str,
    libdir: &Path,
    out: &Path,
    web_dispatch: Option<&str>,
) -> Vec<String> {
    let mut argv = base_link_argv(obj, archive, libdir, out);
    argv.extend(
        web_dispatch
            .is_some()
            .then(|| format!("--export={WEB_DISPATCH}")),
    );
    argv
}

/// The wasm shadow stack: wasm-ld's 64 KiB default overflowed on a few hundred
/// nested many requests ([MULTI-WASM-MANY]); this matches a native main thread.
const WASM_STACK_BYTES: u32 = 8 * 1024 * 1024;

/// The host's own stack for compiled wasm frames. wasmtime's 512 KiB default
/// trapped at a few thousand frames, on the main thread and in every fiber,
/// which on wasm32 run on it ([CONCURRENCY-WASM]); this lets a program recurse
/// as deep as natively, inside the 8 MiB a host's main thread has.
/// [WASM-TARGET-NODE]
const WASM_HOST_STACK_BYTES: u32 = 4 * 1024 * 1024;

fn base_link_argv(obj: &Path, archive: &str, libdir: &Path, out: &Path) -> Vec<String> {
    vec![
        libdir.join("crt1-command.o").display().to_string(),
        obj.display().to_string(),
        archive.to_string(),
        format!("-L{}", libdir.display()),
        "-lc".to_string(),
        // The stack sits below the data, so an overflow traps at address 0
        // instead of silently overwriting static data.
        "--stack-first".to_string(),
        "-z".to_string(),
        format!("stack-size={WASM_STACK_BYTES}"),
        "--export=osp_alloc".to_string(),
        "--export=osp_release".to_string(),
        "-o".to_string(),
        out.display().to_string(),
    ]
}

/// Return the actual LLVM/linkage name of the browser dispatcher, if the
/// flattened AST defines it. Single-file programs retain the source spelling;
/// project assembly uses `__osp_<len>x<hex>...` and preserves the source name
/// in the terminal segment. [WASM-WEB-ABI]
fn web_dispatch_export(program: &osprey_ast::Program) -> Option<&str> {
    program.statements.iter().find_map(|statement| {
        let osprey_ast::Stmt::Function { name, .. } = statement else {
            return None;
        };
        (name == WEB_DISPATCH || is_mangled_web_dispatch(name)).then_some(name.as_str())
    })
}

fn is_mangled_web_dispatch(name: &str) -> bool {
    name.starts_with("__osp_") && name.ends_with(WEB_DISPATCH_MANGLED_SUFFIX)
}

/// Add a stable browser ABI symbol in front of a project-mangled dispatcher.
/// The Osprey convention is `fn osprey_web_dispatch(message: string) -> int`;
/// strings are `i8*` and `int` is `i64` in the LLVM ABI. A single-file source
/// already emits the stable name and needs no duplicate definition.
fn with_web_dispatch_thunk(ir: &str, actual: Option<&str>) -> String {
    match actual {
        Some(symbol) if symbol != WEB_DISPATCH => format!(
            "{ir}\ndefine i64 @{WEB_DISPATCH}(i8* %message) {{\n  %r = call i64 @{symbol}(i8* %message)\n  ret i64 %r\n}}\n"
        ),
        _ => ir.to_string(),
    }
}

/// Locate a WASI sysroot: `OSPREY_WASI_SYSROOT` if set, else the first existing
/// of the conventional Homebrew / wasi-sdk / Linux locations.
fn wasi_sysroot() -> Result<PathBuf, String> {
    pick_sysroot(
        crate::environment::var("OSPREY_WASI_SYSROOT"),
        &sysroot_candidates(),
    )
}

/// The default sysroot search path, in priority order.
fn sysroot_candidates() -> Vec<PathBuf> {
    let mut out = vec![
        PathBuf::from("/opt/homebrew/opt/wasi-libc/share/wasi-sysroot"),
        PathBuf::from("/usr/local/opt/wasi-libc/share/wasi-sysroot"),
        PathBuf::from("/opt/wasi-sdk/share/wasi-sysroot"),
        PathBuf::from("/usr/share/wasi-sysroot"),
    ];
    if let Some(sdk) = crate::environment::var("WASI_SDK_PATH") {
        out.push(PathBuf::from(sdk).join("share/wasi-sysroot"));
    }
    if Path::new("/usr/lib/wasm32-wasip1/crt1-command.o").is_file() {
        out.push(PathBuf::from("/usr"));
    }
    out
}

/// Resolve the sysroot: an explicit override (which must exist) wins, else the
/// first existing candidate. Pure given its inputs, so it is unit-tested.
fn pick_sysroot(override_dir: Option<String>, candidates: &[PathBuf]) -> Result<PathBuf, String> {
    if let Some(dir) = override_dir {
        let p = PathBuf::from(dir);
        return if p.is_dir() {
            Ok(p)
        } else {
            Err(format!(
                "OSPREY_WASI_SYSROOT={} is not a directory",
                p.display()
            ))
        };
    }
    candidates
        .iter()
        .find(|p| p.is_dir())
        .cloned()
        .ok_or_else(|| {
            "no WASI sysroot found — install it (e.g. `brew install wasi-libc`) or set \
         OSPREY_WASI_SYSROOT=/path/to/wasi-sysroot"
                .to_string()
        })
}

/// The sysroot's WASI Preview 1 library directory. [WASM-TARGET-LINK]
fn lib_dir(sysroot: &Path) -> Result<PathBuf, String> {
    let dir = sysroot.join("lib").join(TRIPLE);
    if dir.is_dir() {
        Ok(dir)
    } else {
        Err(format!(
            "missing WASI Preview 1 library directory: {}",
            dir.display()
        ))
    }
}

/// The arguments `runner` needs before the module: wasmtime's own stack for
/// compiled frames ([`WASM_HOST_STACK_BYTES`]); nothing for another host.
fn host_args(runner: &str) -> Vec<String> {
    if Path::new(runner)
        .file_name()
        .is_some_and(|name| name == "wasmtime")
    {
        vec![
            "-W".into(),
            format!("max-wasm-stack={WASM_HOST_STACK_BYTES}"),
        ]
    } else {
        Vec::new()
    }
}

/// Run a compiled `.wasm` under the first available WASI host (`wasmtime`, or
/// `OSPREY_WASM_RUN`), propagating its exit code. Without one, point the user at
/// a runtime or the browser loader.
pub(crate) fn run_host(wasm: &Path, args: &[String]) -> ExitCode {
    let runner = tool("OSPREY_WASM_RUN", "wasmtime");
    match Command::new(&runner)
        .args(host_args(&runner))
        .arg(wasm)
        .args(args)
        .status()
    {
        Ok(s) => ExitCode::from(crate::child_exit_code(s)),
        Err(e) => {
            eprintln!("error: could not run {} with {runner}: {e}", wasm.display());
            eprintln!(
                "hint: install wasmtime, or load {} in a browser (see src/osprey/examples/wasm/)",
                wasm.display()
            );
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
