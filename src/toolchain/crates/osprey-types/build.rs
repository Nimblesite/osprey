//! [MATH-CODE-RUST] [CORRECT-BY-CONSTRUCTION] The type checker's constant arithmetic is generated from the Lean
//! definitions its theorems are about (`src/arithmetic/fold_math.lean`). No hand-written copy exists.

fn main() -> Result<(), String> {
    osprey_lean::build_rust("src/arithmetic/fold_math.lean")
}
