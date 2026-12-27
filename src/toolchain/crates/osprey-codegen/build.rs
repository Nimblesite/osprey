//! [MATH-CODE-RUST] [CORRECT-BY-CONSTRUCTION] The compiler's C record arithmetic is generated from the Lean
//! definitions its theorems are about (`src/c_struct/layout_math.lean`). No hand-written copy exists.

fn main() -> Result<(), String> {
    osprey_lean::build_rust("src/c_struct/layout_math.lean")
}
