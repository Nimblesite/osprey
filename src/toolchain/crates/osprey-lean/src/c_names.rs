//! How the C target spells a Lean name, and the names it refuses
//! [MATH-CODE-C]. C spells `nextCap` as `next_cap`, as the Rust target does,
//! so the Rust target's check that no two names meet applies first; this adds
//! the words C keeps for itself.

use crate::model::{Def, Module};
use crate::refusal::{Code, Refusal};

pub(crate) use crate::rust_names::spelled;

/// What C, its standard headers and the common compilers read as their own.
const KEYWORDS: &[&str] = &[
    "alignas",
    "alignof",
    "asm",
    "auto",
    "bool",
    "break",
    "case",
    "char",
    "const",
    "constexpr",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extern",
    "false",
    "float",
    "for",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "nullptr",
    "register",
    "restrict",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "struct",
    "switch",
    "true",
    "typedef",
    "typeof",
    "union",
    "unsigned",
    "void",
    "volatile",
    "while",
];

/// Refuses `module` when C cannot keep its names apart or cannot hold one.
pub(crate) fn check(module: &Module) -> Result<(), Refusal> {
    crate::rust_names::check(module)?;
    module.defs.iter().try_for_each(|def| {
        let mut names: Vec<&str> = def.params.iter().map(|(name, _)| name.as_str()).collect();
        crate::rust_names::bound(&def.body, &mut names);
        names.into_iter().try_for_each(|name| holdable(def, name))
    })
}

/// A parameter or `let` name stands bare in C: a function name has the prefix.
fn holdable(def: &Def, name: &str) -> Result<(), Refusal> {
    let c = spelled(name);
    let taken = KEYWORDS.contains(&c.as_str()) || c.starts_with('_') || c.ends_with("_t");
    if !taken {
        return Ok(());
    }
    let message = format!(
        "`{}` cannot be C: `{name}` would be `{c}`, which C keeps for itself. Rename it.",
        def.name
    );
    Err(Refusal::at(Code::ReservedName, (1, 0), message))
}
