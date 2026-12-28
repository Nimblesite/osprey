//! Clojure CST → canonical Osprey AST, with no JVM and no Clojure at run time.
//! Implements [FLAVOR-CLOJURE-BOUNDARY], [FLAVOR-CLOJURE-CST].
use crate::{Flavor, Parsed, SyntaxError};
use osprey_ast::{Position, Program};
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
