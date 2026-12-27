//! Writes the C generated from a Lean source ([MATH-CODE-C]):
//! `c SOURCE.lean PREFIX QUALIFIER OUT.h`. The runtime's build calls it.

use osprey_lean::{CStyle, Lean};

fn written(args: &[String]) -> Result<(), String> {
    let [source, prefix, qualifier, out] = args else {
        return Err("usage: c SOURCE.lean PREFIX QUALIFIER OUT.h".to_owned());
    };
    let text = std::fs::read_to_string(source).map_err(|error| format!("{source}: {error}"))?;
    let lean = Lean::read(source, &text).map_err(|refusal| format!("{source}: {refusal}"))?;
    let style = CStyle { prefix, qualifier };
    let c = lean
        .c(style)
        .map_err(|refusal| format!("{source}: {refusal}"))?;
    std::fs::write(out, c).map_err(|error| format!("{out}: {error}"))
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match written(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            std::process::ExitCode::FAILURE
        }
    }
}
