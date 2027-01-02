//! Clojure CST → canonical Osprey AST, with no JVM and no Clojure at run time.
//! Implements [FLAVOR-CLOJURE-BOUNDARY], [FLAVOR-CLOJURE-CST].
use crate::{Flavor, Parsed, SyntaxError};
use osprey_ast::{Position, Program, Stmt};
use tree_sitter::{Parser, Tree};

mod destructure;
mod emit;
mod form;
mod functions;
mod kernel;
mod library;
mod lower;
mod macros;
mod program;
mod reader;
mod scope;
mod special;

use form::Form;

/// The namespace of the runtime and the library every program is bundled with.
pub(crate) const BUNDLED_NAMESPACE: &str = "clojure_core";

/// The runtime function that holds a literal of the program.
const HOLDS_LITERAL: &str = "held";

/// Whether the texts given to `function` are the lowering's own, such as the
/// name of a keyword or of a function, and no string of the program.
#[must_use]
pub fn takes_compiler_words(function: &str) -> bool {
    osprey_ast::symbol::demangle(function).is_some_and(|source| {
        source
            .split_once("::")
            .is_some_and(|(space, name)| space == BUNDLED_NAMESPACE && name != HOLDS_LITERAL)
    })
}

/// The namespace a program's own functions live in.
const PROGRAM_NAMESPACE: &str = "clojure";

pub(crate) fn parse(source: &str) -> Parsed {
    let library = library::Library::new();
    let (forms, mut errors) = read(source);
    let mut lowerer = lower::Lowerer::new(Some(&library), "user");
    for form in &forms {
        lowerer.top_level(form);
    }
    lowerer.finish();
    errors.extend(lowerer.errors);
    errors.sort_by_key(|error| (error.position.line, error.position.column));
    let runtime = crate::parse_program_with_flavor(&kernel::source(), Flavor::Default);
    debug_assert!(runtime.errors.is_empty(), "{:?}", runtime.errors);
    let mut statements = runtime.program.statements;
    statements.extend(library.functions_for(&lowerer.uses));
    statements.extend(lowerer.statements);
    Parsed {
        program: Program {
            statements,
            doc: None,
        },
        errors,
        flavor: Flavor::Clojure,
    }
}

/// The name a Clojure program gave the declaration `linkage`: `area` for the
/// body `clojure::area/2`. `None` where nobody wrote one, as for a body lifted
/// out of a `fn` or a step of the file ([FLAVOR-CLOJURE-RUNTIME]).
pub(crate) fn written_name(linkage: &str) -> Option<String> {
    let source = osprey_ast::symbol::demangle(linkage)?;
    let own = source.strip_prefix(PROGRAM_NAMESPACE)?.strip_prefix("::")?;
    let name = own.rsplit_once('/').map_or(own, |(name, _)| name);
    let lifted = [".fn__", ".loop__"].iter().any(|kind| name.contains(kind));
    (!lifted && !name.starts_with("_step__")).then(|| name.to_owned())
}

/// Whether `program` is a lowered Clojure file: the only kind that holds its
/// runtime side by side with its own declarations.
pub(crate) fn is_lowered(program: &Program) -> bool {
    program.statements.iter().any(|statement| match statement {
        Stmt::Function { name, .. } => osprey_ast::symbol::demangle(name)
            .is_some_and(|name| name.starts_with(&format!("{BUNDLED_NAMESPACE}::"))),
        _ => false,
    })
}

/// Parse a Clojure concrete syntax tree without reading or running its source.
///
/// # Errors
/// Returns a diagnostic when no tree is available. Syntax recovery nodes stay
/// in the returned tree.
pub(crate) fn parse_clojure_tree(source: &str) -> Result<Tree, SyntaxError> {
    let start = Position { line: 1, column: 0 };
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_clojure_orchard::LANGUAGE.into())
        .map_err(|error| SyntaxError {
            message: format!("Osprey could not load its Clojure grammar ({error}). Reinstall Osprey, and report it as a compiler bug."),
            position: start,
        })?;
    parser.parse(source, None).ok_or_else(|| SyntaxError {
        message: "Clojure parser did not produce a concrete syntax tree".into(),
        position: start,
    })
}

/// The forms of `source`, and what in it cannot be read.
fn read(source: &str) -> (Vec<Form>, Vec<SyntaxError>) {
    let tree = parse_clojure_tree(source).and_then(|tree| {
        crate::check_tree_depth(tree.root_node())?;
        Ok(tree)
    });
    match tree {
        Ok(tree) => {
            let mut reader = reader::Reader {
                source,
                errors: Vec::new(),
            };
            (reader.forms(tree.root_node()), reader.errors)
        }
        Err(error) => (Vec::new(), vec![error]),
    }
}
