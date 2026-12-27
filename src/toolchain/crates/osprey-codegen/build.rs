//! [MATH-CODE-RUST] [CORRECT-BY-CONSTRUCTION] The compiler's C record arithmetic is generated from the Lean
//! definitions its theorems are about (`src/c_struct/layout_math.lean`). `c_struct.rs` runs these for a
//! record handed to C. Still hand-written elsewhere and not proved: the rounding of Osprey's own record
//! layouts (`meta.rs`, `builder/debug_types.rs`), which is other code for other layouts.

fn main() -> Result<(), String> {
    osprey_lean::build_rust("src/c_struct/layout_math.lean")?;
    osprey_lean::build_rust("src/arithmetic/divisor_math.lean")?;
    osprey_lean::build_llvm("src/list_cursor/cursor_math.lean")?;
    osprey_lean::build_llvm("src/arithmetic/checked_math.lean")?;
    osprey_lean::build_llvm("src/arithmetic/wide_math.lean")
}
