//! [MATH-CODE-LLVM] Prints the Rust that holds the LLVM IR generated from one
//! Lean source, for `scripts/proof/llvm-agrees-with-lean.sh` to run.
//!   llvm <source.lean>
fn main() -> Result<(), String> {
    let source = std::env::args().nth(1);
    let source = source.ok_or("usage: llvm <source.lean>")?;
    let text = std::fs::read_to_string(&source).map_err(|error| format!("{source}: {error}"))?;
    let rust = osprey_lean::generate_llvm(&source, &text)
        .map_err(|refusal| format!("{source}: {refusal}"))?;
    println!("{rust}");
    Ok(())
}
