//! Functions over trees, lists and strings ([MATH-CODE-TREE]): Lean's
//! inductive types become Rust enums, and structural recursion over them
//! becomes the Rust that walks the same tree.
//!
//! A definition that takes a list apart with `[]` and `x :: rest` becomes one
//! loop over it, so the depth of the Rust stack follows the depth of the tree
//! and never the length of a list. What the target cannot say it refuses.

mod emit;
mod lists;
mod loops;
mod names;
mod operators;
mod owned;
mod read;
mod size;
mod terms;
mod types;
mod values;

use crate::lex;
use crate::refusal::{Code, Refusal};
use std::path::Path;

/// A type of a tree source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ty {
    /// `UInt32`, `Int64` or `Bool`: copied, never borrowed.
    Word,
    Number,
    Bool,
    Text,
    List(Box<Ty>),
    Option(Box<Ty>),
    Pair(Box<Ty>, Box<Ty>),
    /// `Map T none` of `sorted_map.lean`: a `BTreeMap<String, T>`.
    Map(Box<Ty>),
    /// An inductive type of this source.
    Named(String),
    /// A parameter that is a function.
    Function(Vec<Ty>, Box<Ty>),
}

impl Ty {
    /// Whether Rust copies a value of this type.
    fn copied(&self) -> bool {
        matches!(self, Self::Word | Self::Number | Self::Bool)
    }

    /// The value type of a map.
    fn named_values(&self) -> Option<&Self> {
        match self {
            Self::Map(value) => Some(value),
            _ => None,
        }
    }

    /// What a walk along a list or a map meets.
    fn item(&self) -> Option<Self> {
        match self {
            Self::List(item) => Some(item.as_ref().clone()),
            Self::Map(value) => Some(Self::Pair(Box::new(Self::Text), value.clone())),
            _ => None,
        }
    }
}

/// One constructor of an inductive type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Constructor {
    name: String,
    doc: Option<String>,
    fields: Vec<(String, Ty)>,
}

/// An `inductive` type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Inductive {
    name: String,
    doc: Option<String>,
    constructors: Vec<Constructor>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Or,
    And,
    Eq,
    Ne,
    Append,
    Cons,
}

/// A term, as it is written in Lean.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Term {
    Name(String),
    Text(String),
    Word(u32),
    Bool(bool),
    /// `.name a b`: a constructor of the type that is expected here.
    Make(String, Vec<Term>),
    /// A definition, a function parameter or a built-in, and its arguments.
    Call(String, Vec<Term>),
    List(Vec<Term>),
    Pair(Box<Term>, Box<Term>),
    Not(Box<Term>),
    Binary(Op, Box<Term>, Box<Term>),
    If(Box<Term>, Box<Term>, Box<Term>),
    Let(String, Box<Term>, Box<Term>),
    Match(Box<Term>, Vec<(Pattern, Term)>),
    Function(Vec<String>, Box<Term>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Pattern {
    Any,
    Name(String),
    Make(String, Vec<Pattern>),
    Word(u32),
    Text(String),
    Bool(bool),
    Empty,
    Cons(Box<Pattern>, Box<Pattern>),
    Pair(Box<Pattern>, Box<Pattern>),
}

/// How the caller wants the Rust written.
#[derive(Debug, Clone, Copy, Default)]
pub struct TreeStyle<'a> {
    /// The Lean types that have another name in Rust.
    pub names: &'a [(&'a str, &'a str)],
    /// The types and definitions that other crates use. The rest belong to the crate.
    pub public: &'a [&'a str],
    /// The sources this one imports, given to `build_trees` by path. The module that includes the Rust has what they
    /// define in scope.
    pub imports: &'a [&'a str],
}

/// One `def`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Def {
    name: String,
    doc: Option<String>,
    params: Vec<(String, Ty)>,
    result: Ty,
    body: Term,
}

/// Everything one source defines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Module {
    types: Vec<Inductive>,
    defs: Vec<Def>,
    /// How many of each come from other sources, first of all.
    imported: (usize, usize),
}

impl Module {
    fn def(&self, name: &str) -> Option<&Def> {
        self.defs.iter().find(|def| def.name == name)
    }

    fn inductive(&self, name: &str) -> Option<&Inductive> {
        self.types.iter().find(|ty| ty.name == name)
    }

    /// The fields of constructor `name` of `ty`.
    fn constructor(&self, ty: &Ty, name: &str) -> Option<&Constructor> {
        let Ty::Named(ty) = ty else { return None };
        self.inductive(ty)?
            .constructors
            .iter()
            .find(|constructor| constructor.name == name)
    }
}

/// `def` cannot be Rust, and why.
fn refused(def: &Def, why: impl std::fmt::Display) -> Refusal {
    let message = format!("`{}` cannot be Rust: {why}.", def.name);
    Refusal::at(Code::UnsupportedTerm, (1, 0), message)
}

/// Generate the Rust enums and functions of one Lean tree source
/// ([MATH-CODE-TREE]).
///
/// # Errors
/// The first thing the source holds that this target cannot say.
pub fn generate_trees(
    file: impl AsRef<Path>,
    source: &str,
    style: TreeStyle<'_>,
) -> Result<String, Refusal> {
    let file = crate::file_name(file.as_ref());
    let mut module = Module::default();
    for imported in style.imports {
        read::module(&lex::lex(imported)?, &mut module)?;
    }
    module.imported = (module.types.len(), module.defs.len());
    read::module(&lex::lex(source)?, &mut module)?;
    names::check(&module)?;
    size::check(&module)?;
    emit::rust(&file, &module, style)
}
