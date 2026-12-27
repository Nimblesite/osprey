//! [MATH-CODE-RUST] [CORRECT-BY-CONSTRUCTION] The compiler's C record arithmetic is generated from the Lean
//! definitions its theorems are about (`src/c_struct/layout_math.lean`). No hand-written copy exists.

use std::path::Path;

const SOURCE: &str = "src/c_struct/layout_math.lean";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed={SOURCE}");
    let lean = std::fs::read_to_string(SOURCE)?;
    let rust = osprey_math::generate_rust(SOURCE, &lean).map_err(|refusal| refusal.to_string())?;
    let out = std::env::var("OUT_DIR")?;
    std::fs::write(Path::new(&out).join("layout_math.rs"), rust)?;
    Ok(())
}
