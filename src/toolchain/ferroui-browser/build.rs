//! [FERROUI-WASM] The page's exports of FerroUI's C ABI are generated (scripts/wasm/ferroui-abi.mjs, run by
//! `make ferroui-browser`) into the file `FERROUI_OSPREY_EXPORTS` names; the table grows, for the page's callbacks.
fn main() {
    let exports = std::env::var("FERROUI_OSPREY_EXPORTS").expect("FERROUI_OSPREY_EXPORTS names the generated exports");
    println!("cargo:rerun-if-env-changed=FERROUI_OSPREY_EXPORTS");
    println!("cargo:rerun-if-changed={exports}");
    println!("cargo:rustc-env=FERROUI_OSPREY_EXPORTS={exports}");
    println!("cargo:rustc-link-arg-bins=-sALLOW_TABLE_GROWTH=1");
}
