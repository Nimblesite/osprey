//! How the Rust target spells a Lean name, and the names it refuses
//! [MATH-CODE-RUST]. Rust style spells `alignedFits` as `aligned_fits`, so two
//! Lean names can meet in one Rust name. Where they do, the later binding
//! would shadow the earlier one and the generated function would compute
//! something Lean never said, so every such pair is refused before a line is
//! written, with the names Rust keeps for itself.

use crate::model::{Def, Module, Tail};
use crate::refusal::{Code, Refusal};

/// What Rust reads as its own syntax, lower-cased as `spelled` leaves a name.
const KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// The functions the generated module may write beside the definitions.
const HELPERS: &[&str] = &[
    "lean_min",
    "lean_max",
    "lean_div",
    "lean_shl",
    "lean_shr",
    "lean_signed",
];

/// A Lean name in Rust's spelling: `alignedFits` is `aligned_fits`.
pub(crate) fn spelled(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for letter in name.chars() {
        if letter.is_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.extend(letter.to_lowercase());
    }
    out
}

/// Refuses `module` when Rust cannot keep its names apart or cannot hold one.
pub(crate) fn check(module: &Module) -> Result<(), Refusal> {
    let mut functions: Vec<(String, &str)> = Vec::with_capacity(module.defs.len());
    for def in &module.defs {
        let rust = holdable(def, &def.name)?;
        if let Some((_, other)) = functions.iter().find(|(taken, _)| *taken == rust) {
            return Err(meet(Code::DuplicateName, def, other, &def.name, &rust));
        }
        functions.push((rust, &def.name));
    }
    module
        .defs
        .iter()
        .try_for_each(|def| bindings(def, &functions))
}

/// Every parameter and `let` of `def` against each other and the functions.
fn bindings(def: &Def, functions: &[(String, &str)]) -> Result<(), Refusal> {
    let mut taken: Vec<(String, &str)> = functions.to_vec();
    let mut names: Vec<&str> = def.params.iter().map(|(name, _)| name.as_str()).collect();
    bound(&def.body, &mut names);
    for name in names {
        let rust = holdable(def, name)?;
        match taken.iter().find(|(spelling, _)| *spelling == rust) {
            Some((_, other)) if *other != name => {
                return Err(meet(Code::ShadowedName, def, other, name, &rust));
            }
            Some(_) => {}
            None => taken.push((rust, name)),
        }
    }
    Ok(())
}

/// The names `tail` binds, in every branch.
pub(crate) fn bound<'a>(tail: &'a Tail, names: &mut Vec<&'a str>) {
    match tail {
        Tail::Expr(_) => {}
        Tail::If(_, yes, no) => {
            bound(yes, names);
            bound(no, names);
        }
        Tail::Let(name, value, body) => {
            names.push(name);
            bound(value, names);
            bound(body, names);
        }
    }
}

/// Why the spelled name `rust` is no name in Rust.
pub(crate) fn unusable(rust: &str) -> Option<(Code, &'static str)> {
    let plain =
        |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_';
    if !rust.chars().all(plain) || rust.chars().all(|letter| letter == '_') {
        Some((Code::UnsupportedName, "Rust cannot spell it"))
    } else if KEYWORDS.contains(&rust) {
        Some((Code::ReservedName, "it is a Rust keyword"))
    } else {
        None
    }
}

/// `name` in Rust's spelling, when Rust can hold it.
fn holdable(def: &Def, name: &str) -> Result<String, Refusal> {
    let rust = spelled(name);
    let why = if let Some(why) = unusable(&rust) {
        why
    } else if HELPERS.contains(&rust.as_str()) {
        (
            Code::ReservedName,
            "the generated module keeps that name for a helper",
        )
    } else {
        return Ok(rust);
    };
    let message = format!(
        "`{}` cannot be Rust: `{name}` would be `{rust}`, and {}. Rename it with ASCII letters, digits and `_`.",
        def.name, why.1
    );
    Err(Refusal::at(why.0, (1, 0), message))
}

fn meet(code: Code, def: &Def, first: &str, second: &str, rust: &str) -> Refusal {
    let message = format!(
        "`{}` cannot be Rust: `{first}` and `{second}` are both `{rust}` there, and one would stand in for the other. Rename one.",
        def.name
    );
    Refusal::at(code, (1, 0), message)
}
