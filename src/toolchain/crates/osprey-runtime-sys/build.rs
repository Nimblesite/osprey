//! Compile the C runtime with the *same* hardening flags the Makefile uses
//! (`-D_FORTIFY_SOURCE=2 -fstack-protector-strong`, warnings-as-errors) via the
//! `cc` crate. No C is rewritten — the C sources in `src/toolchain/compiler/runtime` stay the
//! single implementation.
//!
//! Only the self-contained, dependency-free units are compiled here (the generic
//! FFI pointer cells). The concurrency/HTTP units (pthreads/OpenSSL) link the
//! same way and are added as their crates come online.

use std::path::{absolute, Path};

fn main() -> std::io::Result<()> {
    // `canonicalize` spells a Windows path in its `\\?\` form, which `cl.exe` cannot open; an
    // absolute path names the same folder on every system.
    let runtime = absolute(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../compiler/runtime"))?;

    let ffi = runtime.join("ffi_runtime.c");
    assert!(ffi.is_file(), "the C runtime is missing: {}", ffi.display());
    println!("cargo:rerun-if-changed={}", ffi.display());

    cc::Build::new()
        .file(&ffi)
        .opt_level(2)
        .define("_FORTIFY_SOURCE", "2")
        .flag_if_supported("-fstack-protector-strong")
        .flag_if_supported("-std=c11")
        .flag_if_supported("-Wunused-macros")
        .warnings(true)
        .warnings_into_errors(true)
        .compile("osprey_runtime_ffi");
    Ok(())
}
