//! Native tree-sitter grammar for Osprey's ML source flavor.
use tree_sitter_language::LanguageFn;

// SAFETY: the generated C parser defines this symbol with exactly this
// signature: no arguments, a pointer to its static language table.
#[expect(
    unsafe_code,
    reason = "sealed FFI boundary: the C parser's language function is the grammar"
)]
unsafe extern "C" {
    fn tree_sitter_osprey_ml() -> *const ();
}

/// Native parser entry point, retaining original ML source byte ranges.
#[expect(
    unsafe_code,
    reason = "sealed FFI boundary: the C parser's language function is the grammar"
)]
// SAFETY: `tree_sitter_osprey_ml` is the generated C parser's language
// function; it takes no arguments and returns a static language table.
pub const LANGUAGE: LanguageFn = unsafe { LanguageFn::from_raw(tree_sitter_osprey_ml) };

/// Tree-sitter's native node inventory.
pub const NODE_TYPES: &str = include_str!("../../src/node-types.json");

#[cfg(test)]
mod tests;
