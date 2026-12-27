//! [MATH-CODE-TREE-AGREES] Prints the Rust generated from one tree source, for
//! `scripts/proof/trees-agree-with-lean.sh` to run against Lean.
//!   trees <Lean=Rust,...|-> <source.lean> [imported.lean...]
use osprey_lean::{generate_trees, TreeStyle};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [names, source, imports @ ..] = args.as_slice() else {
        return Err("usage: trees <Lean=Rust,...|-> <source.lean> [imported.lean...]".to_owned());
    };
    let read = |path: &String| {
        std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))
    };
    let names: Vec<(&str, &str)> = names
        .split(',')
        .filter_map(|pair| pair.split_once('='))
        .collect();
    let imports = imports.iter().map(read).collect::<Result<Vec<_>, _>>()?;
    let imports: Vec<&str> = imports.iter().map(String::as_str).collect();
    let style = TreeStyle {
        names: &names,
        public: &[],
        imports: &imports,
    };
    let rust = generate_trees(source, &read(source)?, style)
        .map_err(|refusal| format!("{source}: {refusal}"))?;
    println!("{rust}");
    Ok(())
}
