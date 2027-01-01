//! [FERROUI-WASM] FerroUI's C library in a page: every function of @osprey/ferroui's abi_*.osp is a
//! wasm-bindgen export named `capi_<function>` (generated, see build.rs) for the host
//! (src/osprey/examples/wasm/ferroui-host.mjs), which calls `osprey_ferroui_face` before hosted startup
//! and `osprey_ferroui_fonts` once its view exists, and copies strings through `osprey_ferroui_alloc`.
#![cfg_attr(target_os = "emscripten", no_main)]

use ferroui_capi as _;

use std::alloc::{alloc, dealloc, Layout};
use std::rc::Rc;

use ferroui_base::media::{FontManager, FontManagerOptions};
use ferroui_base::FerroLocator;
use ferroui_fonts_inter::InterFontCollection;
use wasm_bindgen::prelude::*;

include!(env!("FERROUI_OSPREY_EXPORTS"));

/// The embedded face a page draws words in: a browser shows no module the system's fonts.
const FACE: &str = "fonts:Inter#Inter";

/// Names the page's default face, before `ferro_app_init_hosted`.
#[wasm_bindgen]
pub fn osprey_ferroui_face() {
    let options = FontManagerOptions { default_family_name: Some(FACE.to_owned()), ..FontManagerOptions::default() };
    FerroLocator::current_mutable().bind::<FontManagerOptions>().to_constant(Rc::new(options));
}

/// Adds the face once the page's view exists.
#[wasm_bindgen]
pub fn osprey_ferroui_fonts() {
    FontManager::current().add_font_collection(Rc::new(InterFontCollection::new()));
}

/// `size` bytes of FerroUI's memory for the page to copy a string or a buffer into (0 for none).
#[wasm_bindgen]
pub fn osprey_ferroui_alloc(size: u32) -> u32 {
    Layout::from_size_align(size.max(1) as usize, 1).map_or(0, |layout| unsafe { alloc(layout) } as u32)
}

/// Frees what `osprey_ferroui_alloc(size)` returned, once.
#[wasm_bindgen]
pub fn osprey_ferroui_free(at: u32, size: u32) {
    if at == 0 {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(size.max(1) as usize, 1) {
        unsafe { dealloc(at as *mut u8, layout) };
    }
}

/// FerroUI's function table, through which it calls a function pointer: the page adds the program's
/// callbacks to it. Emscripten publishes only wasm-bindgen exports, and wasm-bindgen's own table holds
/// JavaScript values, not functions.
#[wasm_bindgen]
pub fn osprey_ferroui_table() -> JsValue {
    wasm_bindgen::function_table()
}
