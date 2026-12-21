//! [FERROUI-WASM] Every function of FerroUI's C ABI stays in the module and is exported to the page:
//! `keep.rs` references each one (the linker otherwise drops what no Rust code calls), and the
//! Emscripten link exports each, with the allocator and a growable table for callbacks.
use std::fmt::Write as _;
use std::path::Path;

fn main() {
    let prefix = std::env::var("FERROUI_CAPI_PREFIX").expect("FERROUI_CAPI_PREFIX names FerroUI.CApi");
    let header = Path::new(&prefix).join("include/ferroui.h");
    println!("cargo:rerun-if-changed={}", header.display());
    let text = std::fs::read_to_string(&header).expect("ferroui.h");
    let mut names: Vec<&str> = text
        .lines()
        .filter(|line| !line.starts_with([' ', '#', '/', '*', '}', '{']))
        .filter_map(|line| line.split('(').next()?.rsplit([' ', '*']).next())
        .filter(|name| name.starts_with("ferro_"))
        .collect();
    names.sort_unstable();
    names.dedup();
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    let mut keep = String::from("extern \"C\" {\n");
    for name in &names {
        let _ = writeln!(keep, "    fn {name}();");
    }
    let _ = writeln!(keep, "}}\n#[used]\nstatic KEEP: [unsafe extern \"C\" fn(); {}] = [", names.len());
    for name in &names {
        let _ = writeln!(keep, "    {name},");
    }
    keep.push_str("];\n");
    std::fs::write(Path::new(&out).join("keep.rs"), keep).expect("keep.rs");
    let exports: Vec<String> = names.iter().map(|name| format!("_{name}")).chain(["_malloc", "_free", "_osprey_ferroui_face", "_osprey_ferroui_fonts"].map(String::from)).collect();
    let list = Path::new(&out).join("exports.txt");
    std::fs::write(&list, exports.join("\n")).expect("exports.txt");
    println!("cargo:rustc-link-arg-bins=-sEXPORTED_FUNCTIONS=@{}", list.display());
    println!("cargo:rustc-link-arg-bins=-sALLOW_TABLE_GROWTH=1");
    println!("cargo:warning={} FerroUI C ABI functions exported", names.len());
}
