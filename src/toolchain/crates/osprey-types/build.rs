//! [MATH-CODE-RUST] [CORRECT-BY-CONSTRUCTION] The type checker's constant arithmetic is generated from the Lean
//! definitions its theorems are about (`src/arithmetic/fold_math.lean`), its bounded-recursion guard and step
//! decisions from `src/effect_rows/bounded_rules.lean`, and so are its `Type`, the walks over a type's variables
//! (`src/type_rules.lean`) and the search for types that can hand themselves to a function they store
//! (`src/effect_rows/positivity.lean`). The checker's own folding (`arithmetic.rs`) and its recursion bounds
//! (`effect_rows/bounded.rs`) run these. Still hand-written elsewhere and not proved: the parser negates an
//! integer literal with `checked_neg` (`osprey-ast/src/expr.rs`), a crate this one depends on.

use std::{collections::BTreeSet, env, fs};

fn main() -> Result<(), String> {
    ownership_names()?;
    osprey_lean::build_rust("src/arithmetic/fold_math.lean")?;
    osprey_lean::build_rust("src/effect_rows/bounded_rules.lean")?;
    let style = osprey_lean::TreeStyle {
        names: &[("Ty", "Type")],
        public: &["Ty", "mapTypeVars", "anyTypeVar", "hasTypeVar"],
        imports: &[],
    };
    osprey_lean::build_trees("src/type_rules.lean", style)?;
    let style = osprey_lean::TreeStyle {
        public: &[],
        imports: &["src/type_rules.lean"],
        ..style
    };
    osprey_lean::build_trees("src/effect_rows/positivity.lean", style)
}

/// [FFI-OWNERSHIP] Lists every name the runtime's headers mark `OSP_OWNERSHIP`,
/// for the checker to refuse as an `extern fn`.
fn ownership_names() -> Result<(), String> {
    let headers = "../../compiler/runtime";
    println!("cargo:rerun-if-changed={headers}");
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(headers).map_err(|e| format!("{headers}: {e}"))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|extension| extension == "h") {
            let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            for line in text.lines() {
                if let Some(declaration) = line.strip_prefix("OSP_OWNERSHIP ") {
                    let _ = names.insert(marked_name(declaration)?);
                }
            }
        }
    }
    if names.is_empty() {
        return Err(format!("{headers}: no declaration is marked OSP_OWNERSHIP"));
    }
    let out = env::var("OUT_DIR").map_err(|e| e.to_string())?;
    let list = format!(
        "const RUNTIME_OWNERSHIP: &[&str] = &{:?};\n",
        Vec::from_iter(names)
    );
    fs::write(format!("{out}/ownership_names.rs"), list).map_err(|e| e.to_string())
}

/// The function name in a one-line C declaration.
fn marked_name(declaration: &str) -> Result<String, String> {
    declaration
        .split_once('(')
        .and_then(|(head, _)| head.rsplit([' ', '*']).next())
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("OSP_OWNERSHIP needs a name and `(` on one line: {declaration}"))
}
