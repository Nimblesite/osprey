//! [MATH-CODE-RUST] [CORRECT-BY-CONSTRUCTION] The type checker's constant arithmetic is generated from the Lean
//! definitions its theorems are about (`src/arithmetic/fold_math.lean`). The checker's own folding
//! (`arithmetic.rs`) and its recursion bounds (`effect_rows/bounded.rs`) run these. Still hand-written
//! elsewhere and not proved: the parser negates an integer literal with `checked_neg`
//! (`osprey-ast/src/expr.rs`), a crate this one depends on.

fn main() -> Result<(), String> {
    osprey_lean::build_rust("src/arithmetic/fold_math.lean")
}
