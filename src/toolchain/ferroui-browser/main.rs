//! [FERROUI-WASM] FerroUI's C library in a page: the module exports every function of `ferroui.h`
//! (build.rs) for the host (src/osprey/examples/wasm/ferroui-host.mjs), which calls
//! `osprey_ferroui_face` before hosted startup and `osprey_ferroui_fonts` once its view exists.
#![cfg_attr(target_os = "emscripten", no_main)]

use ferroui_capi as _;

use std::rc::Rc;

use ferroui_base::media::{FontManager, FontManagerOptions};
use ferroui_base::FerroLocator;
use ferroui_fonts_inter::InterFontCollection;

include!(concat!(env!("OUT_DIR"), "/keep.rs"));

/// The embedded face a page draws words in: a browser shows no module the system's fonts.
const FACE: &str = "fonts:Inter#Inter";

/// Names the page's default face, before `ferro_app_init_hosted`.
#[no_mangle]
pub extern "C" fn osprey_ferroui_face() {
    let options = FontManagerOptions { default_family_name: Some(FACE.to_owned()), ..FontManagerOptions::default() };
    FerroLocator::current_mutable().bind::<FontManagerOptions>().to_constant(Rc::new(options));
    let _ = &KEEP;
}

/// Adds the face once the page's view exists.
#[no_mangle]
pub extern "C" fn osprey_ferroui_fonts() {
    FontManager::current().add_font_collection(Rc::new(InterFontCollection::new()));
}
