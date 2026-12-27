//! [MATH-CODE-RUST-AGREES] Writes the two programs that
//! `scripts/proof/rust-agrees-with-lean.sh` runs against each other.
//!   agree <source.lean> <folder>
use std::path::Path;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (Some(source), Some(folder)) = (args.next(), args.next()) else {
        return Err("usage: agree <source.lean> <folder>".to_owned());
    };
    let text = std::fs::read_to_string(&source).map_err(|error| format!("{source}: {error}"))?;
    let programs = osprey_lean::Lean::read(&source, &text)
        .and_then(|lean| lean.agreement())
        .map_err(|refusal| format!("{source}: {refusal}"))?;
    let write = |name: &str, body: &str| {
        let target = Path::new(&folder).join(name);
        std::fs::write(&target, body).map_err(|error| format!("{}: {error}", target.display()))
    };
    write("agree.lean", &programs.lean)?;
    write("agree.rs", &programs.rust)
}
