//! A compiler installed in a folder of its own, away from the checkout.

use std::path::Path;

/// A runtime archive's stamp for the release `version` [FFI-LINK-OWN-RUNTIME].
pub(crate) fn runtime_of(version: &str) -> String {
    format!("runtime fixture osprey-runtime-version={version}\n")
}

/// The release the compiler under test was built as.
pub(crate) fn own_version() -> &'static str {
    option_env!("OSPREY_VERSION").unwrap_or("0.0.0-dev")
}

/// Put the compiler under test at `path`: linked, or copied to another disk.
pub(crate) fn install(path: &Path) -> std::io::Result<()> {
    let compiler = env!("CARGO_BIN_EXE_osprey");
    std::fs::hard_link(compiler, path).or_else(|_| std::fs::copy(compiler, path).map(|_| ()))
}
