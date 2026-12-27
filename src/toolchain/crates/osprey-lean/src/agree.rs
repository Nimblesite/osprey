//! [MATH-CODE-RUST-AGREES] Two programs that print every definition of one
//! Lean source on the same inputs: one runs the definitions in Lean itself,
//! the other runs the Rust generated from them. `rust-agrees-with-lean.sh`
//! runs both and fails on the first line that differs, so "the generated Rust
//! says what Lean says" is checked by Lean, not taken from the generator.
//!
//! The inputs are the words where 64-bit arithmetic changes its mind: both
//! ends, both sides of zero, and powers of two. A test of some inputs is not
//! a proof for all of them: it is here to catch a translation that changed a
//! definition's meaning.

use crate::model::{Def, Module, Ty};
use crate::refusal::{Code, Refusal};
use crate::rust_names::spelled;

const SIGNED: &[&str] = &[
    "-9223372036854775808",
    "-9223372036854775807",
    "-4294967296",
    "-65536",
    "-3",
    "-2",
    "-1",
    "0",
    "1",
    "2",
    "3",
    "7",
    "8",
    "65536",
    "4294967296",
    "9223372036854775806",
    "9223372036854775807",
];
const UNSIGNED: &[&str] = &[
    "0",
    "1",
    "2",
    "3",
    "7",
    "8",
    "16",
    "4096",
    "4294967296",
    "9223372036854775807",
    "9223372036854775808",
    "18446744073709551614",
    "18446744073709551615",
];
const FLAGS: &[&str] = &["false", "true"];
/// A definition of more parameters than this is printed on every third word.
const WIDE: usize = 3;

/// The two programs for one source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agreement {
    /// A Lean file that imports the source and prints each definition's answers.
    pub lean: String,
    /// A Rust program that holds the generated module and prints the same.
    pub rust: String,
}

/// The words a parameter of type `ty` is given, and the Rust and Lean types of the list.
fn grid(
    def: &Def,
    ty: Ty,
) -> Result<(&'static str, &'static str, &'static [&'static str]), Refusal> {
    match ty {
        Ty::Int64 => Ok(("i64", "Int64", SIGNED)),
        Ty::UInt64 => Ok(("u64", "UInt64", UNSIGNED)),
        Ty::Bool => Ok(("bool", "Bool", FLAGS)),
        Ty::Float | Ty::Record(_) | Ty::Cells => {
            let message = format!(
                "`{}` holds a `Float` or a `structure`: only integer definitions are compared.",
                def.name
            );
            Err(Refusal::at(Code::UnsupportedType, (1, 0), message))
        }
    }
}

/// How Lean prints a word of type `ty` the way Rust's `{}` does.
fn shown(ty: Ty, term: &str) -> String {
    match ty {
        Ty::Int64 => format!("{{({term}).toInt}}"),
        Ty::UInt64 => format!("{{({term}).toNat}}"),
        Ty::Bool | Ty::Float | Ty::Record(_) | Ty::Cells => format!("{{{term}}}"),
    }
}

/// The words of one parameter: every word, or every third for a wide definition.
fn words(def: &Def, all: &'static [&'static str]) -> Vec<&'static str> {
    let step = if def.params.len() > WIDE { 3 } else { 1 };
    all.iter().copied().step_by(step).collect()
}

fn lean_loops(namespace: Option<&str>, def: &Def) -> Result<String, Refusal> {
    let mut out = String::new();
    let mut inputs = String::new();
    let mut call =
        namespace.map_or_else(|| def.name.clone(), |space| format!("{space}.{}", def.name));
    for (index, (_, ty)) in def.params.iter().enumerate() {
        let (_, lean, all) = grid(def, *ty)?;
        let pad = "  ".repeat(index + 1);
        let list = words(def, all).join(", ");
        out.extend([format!(
            "{pad}for p{index} in ([{list}] : List {lean}) do\n"
        )]);
        inputs.extend([format!(" {}", shown(*ty, &format!("p{index}")))]);
        call.extend([format!(" p{index}")]);
    }
    let pad = "  ".repeat(def.params.len() + 1);
    let answer = shown(def.result, &call);
    out.extend([format!(
        "{pad}IO.println s!\"{}{inputs} = {answer}\"\n",
        def.name
    )]);
    Ok(out)
}

fn rust_loops(def: &Def) -> Result<String, Refusal> {
    let mut out = String::new();
    let mut names = Vec::with_capacity(def.params.len());
    for (index, (_, ty)) in def.params.iter().enumerate() {
        let (rust, _, all) = grid(def, *ty)?;
        let list = words(def, all);
        out.extend([format!(
            "    for p{index} in [{}] as [{rust}; {}] {{\n",
            list.join(", "),
            list.len()
        )]);
        names.push(format!("p{index}"));
    }
    let holes = " {}".repeat(names.len());
    let args = names.join(", ");
    let comma = if names.is_empty() { "" } else { ", " };
    out.extend([format!(
        "    println!(\"{}{holes} = {{}}\"{comma}{args}, generated::{}({args}));\n",
        def.name,
        spelled(&def.name)
    )]);
    out.push_str(&"    }\n".repeat(names.len()));
    Ok(out)
}

/// The two programs for `module`, whose generated Rust is `rust` and whose Lean file is `stem`.
pub(crate) fn programs(stem: &str, module: &Module, rust: &str) -> Result<Agreement, Refusal> {
    let mut lean = format!("import {stem}\n\ndef main : IO Unit := do\n");
    let mut body = String::new();
    // A source with no `namespace` is named after its file, and its definitions stand at Lean's root.
    let space = match &module.namespace {
        Some(outer) => Some(format!("{outer}.{}", module.name)),
        None => (module.name != stem).then(|| module.name.clone()),
    };
    for def in &module.defs {
        lean.push_str(&lean_loops(space.as_deref(), def)?);
        body.push_str(&rust_loops(def)?);
    }
    let inner = rust.replace('\n', "\n    ");
    let rust = format!(
        "#![deny(warnings)]\n\nmod generated {{\n    {}\n}}\n\nfn main() {{\n{body}}}\n",
        inner.trim_end()
    );
    Ok(Agreement { lean, rust })
}
