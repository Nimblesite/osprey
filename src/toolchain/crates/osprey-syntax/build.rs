//! [MATH-CODE-RUST] [CORRECT-BY-CONSTRUCTION] The number a sign and written digits stand for is generated
//! from the Lean definitions in `src/literal_math.lean`. `signed_int` in `lib.rs` runs them.

fn main() -> Result<(), String> {
    osprey_lean::build_rust("src/literal_math.lean")
}
