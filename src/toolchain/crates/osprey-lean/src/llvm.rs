//! The generated LLVM IR of [MATH-CODE-LLVM]: functions the compiler puts in
//! the programs it builds, written from the Lean definitions their theorems
//! are about.
//!
//! The source is written over `BitVec w`, Lean's machine word. A definition over
//! `w` becomes one function for each of [`WIDTHS`]; one over `BitVec 64` becomes
//! that one. Each operation is the LLVM instruction that Lean's name for it
//! stands for. The divisions are those of `llvm_ops.lean`, which Lean accepts only
//! with a proof that LLVM defines them, and the overflow tests become LLVM's own
//! `with.overflow` intrinsics.

mod emit;
mod read;

use crate::lex;
use crate::refusal::Refusal;

/// The widths a definition over `BitVec w` is written at.
const WIDTHS: &[u32] = &[8, 16, 32, 64];

/// A machine word of the definition's width, or a truth value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ty {
    Word,
    Bool,
}

/// An operation on two words, and the text of its instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    /// A word from two words.
    Word(&'static str),
    /// A truth value from two words.
    Test(&'static str),
    /// Both truth values.
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Term {
    Int(i64),
    /// `BitVec.intMin w`.
    Least,
    Bool(bool),
    Name(String, Ty),
    Binary(Op, Box<Term>, Box<Term>),
    /// A definition read earlier, by its place in the module.
    Call(usize, Vec<Term>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Body {
    /// The answers, in order.
    Values(Vec<Term>),
    /// `(a + b, a.saddOverflow b)`: the pair one `with.overflow` intrinsic answers.
    Checked(&'static str, Term, Term),
    If(Term, Box<Body>, Box<Body>),
    Let(String, Term, Box<Body>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Def {
    pub(crate) name: String,
    pub(crate) doc: String,
    /// `@[noinline]`: a cold function of its own. Otherwise it is always inlined.
    pub(crate) outlined: bool,
    /// The one width of a definition that is not over `w`.
    pub(crate) width: Option<u32>,
    pub(crate) params: Vec<(String, Ty)>,
    pub(crate) results: Vec<Ty>,
    pub(crate) body: Body,
}

impl Def {
    pub(crate) fn widths(&self) -> Vec<u32> {
        self.width
            .map_or_else(|| WIDTHS.to_vec(), |width| vec![width])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Module {
    pub(crate) name: String,
    pub(crate) defs: Vec<Def>,
}

/// The Rust module that holds the LLVM IR of every definition of `source`
/// ([MATH-CODE-LLVM]): a constant for each, listing one function per width.
///
/// # Errors
/// The first thing the fragment does not read, or a literal a width cannot hold;
/// nothing is generated.
pub fn generate_llvm(file: &str, source: &str) -> Result<String, Refusal> {
    let tokens = lex::lex(source)?;
    let module = read::module(&tokens)?;
    emit::rust(file, &module)
}
