//! [FERROUI-WASM] Joins the files of `@osprey/ferroui` that declare `FerroUI`'s C ABI, for `src/host.rs` to embed.

use std::{env, fs, io, path::Path};

const PACKAGE: &str = "../../../osprey/packages/ferroui/src";

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed={PACKAGE}");
    let mut files = fs::read_dir(PACKAGE)?
        .map(|entry| entry.map(|found| found.path()))
        .collect::<io::Result<Vec<_>>>()?;
    files.retain(|path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("abi_") || name == "core.osp")
    });
    files.sort();
    let texts = files
        .iter()
        .map(fs::read_to_string)
        .collect::<io::Result<String>>()?;
    let out = env::var("OUT_DIR").map_err(io::Error::other)?;
    fs::write(Path::new(&out).join("ferroui.osp"), texts)
}
