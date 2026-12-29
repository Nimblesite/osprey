//! The Lean side of math to code ([MATH-CODE], `docs/specs/tooling/MathToCode.md`).
//!
//! Definitions are written as Lean 4; this crate reads a fragment of Lean and
//! writes the code that computes the same values: an Osprey module for a
//! package, or a Rust module for the compiler itself ([MATH-CODE-RUST]). It
//! refuses what it knows it cannot translate. The translation itself is not
//! proved: `make _test_rust_agrees_with_lean` runs Lean and the generated Rust
//! on the same chosen inputs and compares every answer. It depends on no
//! compiler crate, so every compiler crate can build its generated code with it.

mod agree;
mod c;
mod c_lazy;
mod c_names;
mod c_types;
mod cells;
mod emit;
mod lex;
mod literal;
mod llvm;
mod model;
mod names;
mod operators;
mod read;
mod reader;
mod records;
mod refusal;
mod rust;
mod rust_names;
mod term;
mod tree;

use std::collections::BTreeSet;
use std::path::Path;

pub use agree::Agreement;
pub use c::CStyle;
pub use llvm::generate_llvm;
pub use refusal::{Code, Refusal};
pub use tree::{generate_trees, TreeStyle};

/// The extension of a math source.
pub const EXTENSION: &str = "lean";

/// What one generated Osprey definition writes beyond its bare parameter names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Written {
    /// Parameters annotated inline, by position.
    pub annotated: BTreeSet<usize>,
    /// Whether the definition keeps its whole signature as a header.
    pub header: bool,
}

/// One definition's types as Osprey spells them: `float`, `int` or `bool`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    /// The definition's name.
    pub name: String,
    /// The type of each parameter, in order.
    pub params: Vec<&'static str>,
    /// The type of the result.
    pub result: &'static str,
}

/// One Lean math source, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lean {
    file: String,
    module: model::Module,
}

fn file_name(file: &Path) -> String {
    file.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

impl Lean {
    /// Read one Lean math source. The file's name is quoted in generated
    /// headers and names the module of a source with no `namespace`.
    ///
    /// # Errors
    /// The first refusal of [MATH-CODE-REFUSALS].
    pub fn read(file: impl AsRef<Path>, source: &str) -> Result<Self, Refusal> {
        let file = file_name(file.as_ref());
        let tokens = lex::lex(source)?;
        let stem = file.strip_suffix(".lean").unwrap_or(&file);
        let module = read::read(stem, &tokens)?;
        Ok(Self { file, module })
    }

    /// The namespace the source opens, if any.
    #[must_use]
    pub fn namespace(&self) -> Option<&str> {
        self.module.namespace.as_deref()
    }

    /// The name of the module the source generates.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.module.name
    }

    /// Every definition's types, in order.
    #[must_use]
    pub fn signatures(&self) -> Vec<Signature> {
        let signature = |def: &model::Def| Signature {
            name: def.name.clone(),
            params: def.params.iter().map(|(_, ty)| ty.osprey()).collect(),
            result: def.result.osprey(),
        };
        self.module.defs.iter().map(signature).collect()
    }

    /// The Osprey module, with the annotations `written` gives each definition.
    ///
    /// # Errors
    /// A definition that holds a `UInt64`, which Osprey has no word for, or a
    /// `structure`.
    pub fn osprey(&self, written: &[Written]) -> Result<String, Refusal> {
        self.module.without_records("Osprey")?;
        self.module.without_cells("Osprey")?;
        rust::osprey_can_hold(&self.module)?;
        Ok(emit::emit(&self.file, &self.module, written))
    }

    /// The Rust module: the compiler's own code, written from the definitions
    /// its theorems are about ([MATH-CODE-RUST]).
    ///
    /// # Errors
    /// A definition the Rust target cannot hold, such as one with a `Float`,
    /// or a `structure`.
    pub fn rust(&self) -> Result<String, Refusal> {
        self.module.without_records("Rust")?;
        self.module.without_cells("Rust")?;
        rust::emit(&self.file, &self.module)
    }

    /// The C definitions: the runtime's own code, written from the
    /// definitions its theorems are about ([MATH-CODE-C]).
    ///
    /// # Errors
    /// A definition the C target cannot hold, such as one with a `Float`.
    pub fn c(&self, style: CStyle<'_>) -> Result<String, Refusal> {
        c::emit(&self.file, &self.module, style)
    }

    /// A Lean program and a Rust program that print every definition on the
    /// same inputs, for comparing what Lean computes with what the generated
    /// Rust computes ([MATH-CODE-RUST-AGREES]).
    ///
    /// # Errors
    /// A definition the Rust target cannot hold.
    pub fn agreement(&self) -> Result<Agreement, Refusal> {
        let stem = self.file.strip_suffix(".lean").unwrap_or(&self.file);
        agree::programs(stem, &self.module, &self.rust()?)
    }
}

/// Generate the Rust module for one Lean math source ([MATH-CODE-RUST]).
///
/// # Errors
/// The first refusal of [MATH-CODE-REFUSALS], or a definition the Rust target
/// cannot hold; nothing is generated.
pub fn generate_rust(file: impl AsRef<Path>, source: &str) -> Result<String, Refusal> {
    Lean::read(file, source)?.rust()
}

/// For a build script: write the Rust generated from the Lean file `source`
/// (a path from the crate's root) to `OUT_DIR/<stem>.rs`, and build again when
/// the source changes ([CORRECT-BY-CONSTRUCTION]).
///
/// # Errors
/// The source cannot be read, is refused, or the output cannot be written.
pub fn build_rust(source: &str) -> Result<(), String> {
    build(source, |lean| generate_rust(source, lean))
}

/// [`build_rust`] for a source that becomes LLVM IR ([MATH-CODE-LLVM]): the
/// Rust written holds the IR of every definition.
///
/// # Errors
/// The source cannot be read, is refused, or the output cannot be written.
pub fn build_llvm(source: &str) -> Result<(), String> {
    build(source, |lean| generate_llvm(source, lean))
}

/// [`build_rust`] for a source over trees, lists and strings ([MATH-CODE-TREE]).
///
/// # Errors
/// The source cannot be read, is refused, or the output cannot be written.
pub fn build_trees(source: &str, style: TreeStyle<'_>) -> Result<(), String> {
    let read = |path: &&str| {
        println!("cargo::rerun-if-changed={path}");
        std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))
    };
    let imports = style.imports.iter().map(read);
    let imports = imports.collect::<Result<Vec<_>, _>>()?;
    let imports: Vec<&str> = imports.iter().map(String::as_str).collect();
    let style = TreeStyle {
        imports: &imports,
        ..style
    };
    build(source, |lean| generate_trees(source, lean, style))
}

fn build(source: &str, generate: impl Fn(&str) -> Result<String, Refusal>) -> Result<(), String> {
    println!("cargo::rerun-if-changed={source}");
    let lean = std::fs::read_to_string(source).map_err(|error| format!("{source}: {error}"))?;
    let rust = generate(&lean).map_err(|refusal| format!("{source}: {refusal}"))?;
    let out = std::env::var("OUT_DIR").map_err(|error| format!("OUT_DIR: {error}"))?;
    let stem = file_name(Path::new(source));
    let stem = stem.strip_suffix(".lean").unwrap_or(&stem);
    let target = Path::new(&out).join(format!("{stem}.rs"));
    std::fs::write(&target, rust).map_err(|error| format!("{}: {error}", target.display()))
}
