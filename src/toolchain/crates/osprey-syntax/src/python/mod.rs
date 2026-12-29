//! Python CST → canonical Osprey AST, with no Python execution environment.
//! Implements [FLAVOR-PYTHON-BOUNDARY], [FLAVOR-PYTHON-CST].
use crate::{Flavor, Parsed, SyntaxError};
use osprey_ast::{Position, Program};
use tree_sitter::{Node, Parser, Tree};

mod comprehensions;
mod context;
mod declarations;
mod documents;
mod effects;
mod expressions;
mod intrinsics;
mod joins;
mod keywords;
mod modules;
mod patterns;
mod statements;
mod strings;
mod types;
mod typing;

use context::Lowerer;

pub(crate) fn parse(source: &str) -> Parsed {
    let (program, lowerer) = lower(source);
    Parsed {
        program,
        errors: lowerer.errors,
        flavor: Flavor::Python,
    }
}

pub(crate) fn binding_ranges(source: &str) -> Vec<crate::BindingRange> {
    lower(source).1.bindings
}

pub(crate) fn annotation_edits(source: &str) -> Vec<crate::AnnotationEdit> {
    lower(source).1.annotations
}

/// Parse a Python concrete syntax tree without executing or lowering its source.
///
/// # Errors
/// Returns an initialization/cancellation diagnostic when no tree is available.
/// Syntax recovery nodes remain in the returned tree for authoring tools.
pub fn parse_python_tree(source: &str) -> Result<Tree, SyntaxError> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_python::LANGUAGE.into())
        .map_err(|error| SyntaxError {
            message: format!("Osprey could not load its Python grammar ({error}). Reinstall Osprey, and report it as a compiler bug."),
            position: Position { line: 1, column: 0 },
        })?;
    parser.parse(source, None).ok_or_else(|| SyntaxError {
        message: "Python parser did not produce a concrete syntax tree".into(),
        position: Position { line: 1, column: 0 },
    })
}

fn lower(source: &str) -> (Program, Lowerer<'_>) {
    let mut lowerer = Lowerer::new(source);
    let tree = parse_python_tree(source).and_then(|tree| {
        crate::check_tree_depth(tree.root_node())?;
        Ok(tree)
    });
    let program = match tree {
        Ok(tree) => {
            indentation(source, tree.root_node(), &mut lowerer);
            alignment(source, tree.root_node(), &mut lowerer);
            syntax_errors(tree.root_node(), &mut lowerer);
            lowerer.program(tree.root_node())
        }
        Err(error) => {
            lowerer.errors.push(error);
            Program {
                statements: Vec::new(),
                doc: None,
            }
        }
    };
    (program, lowerer)
}

fn indentation(source: &str, root: Node<'_>, lowerer: &mut Lowerer<'_>) {
    let mut offset = 0;
    for (row, text) in source.split_inclusive('\n').enumerate() {
        for (column, ch) in text.char_indices().take_while(|(_, ch)| ch.is_whitespace()) {
            if ch == '\t' && !inside_string(root, offset + column) {
                lowerer.errors.push(SyntaxError {
                    message: "This line is indented with a tab. Indent it with spaces.".into(),
                    position: crate::default::position_from_point(tree_sitter::Point {
                        row,
                        column,
                    }),
                });
            }
        }
        offset += text.len();
    }
}

/// A misaligned line can still parse, because the grammar only opens and closes
/// suites: it reads a line dedented to no enclosing level as the next statement of
/// an outer suite. So every suite's lines and every clause are checked here.
/// [FLAVOR-PYTHON-CST]
fn alignment(source: &str, node: Node<'_>, lowerer: &mut Lowerer<'_>) {
    let mut cursor = node.walk();
    let children: Vec<_> = node.children(&mut cursor).collect();
    let mut lines = children
        .iter()
        .filter(|child| aligned_with_siblings(node.kind(), child) && starts_line(source, child));
    let expected = match node.kind() {
        "module" => Some(0),
        "block" => lines
            .clone()
            .next()
            .map(|line| line.start_position().column),
        _ => Some(node.start_position().column),
    };
    for line in lines.by_ref() {
        if Some(line.start_position().column) != expected {
            lowerer.errors.push(Lowerer::error(
                *line,
                "This line's indentation matches no enclosing block. Indent it to line up with the block it belongs to.",
            ));
        }
    }
    for child in children {
        alignment(source, child, lowerer);
    }
}

/// Whether `child` of a `parent` must start in the column its layout dictates.
fn aligned_with_siblings(parent: &str, child: &Node<'_>) -> bool {
    match parent {
        "module" | "block" | "decorated_definition" => child.is_named() && !child.is_extra(),
        "if_statement" | "for_statement" | "while_statement" | "try_statement"
        | "match_statement" => child.kind().ends_with("_clause"),
        _ => false,
    }
}

fn starts_line(source: &str, node: &Node<'_>) -> bool {
    source
        .get(..node.start_byte())
        .unwrap_or_default()
        .rsplit('\n')
        .next()
        .is_some_and(|before| before.trim().is_empty())
}

fn inside_string(root: Node<'_>, offset: usize) -> bool {
    let mut node = root.descendant_for_byte_range(offset, offset + 1);
    while let Some(current) = node {
        if current.kind() == "string" {
            return true;
        }
        node = current.parent();
    }
    false
}

fn syntax_errors(node: Node<'_>, lowerer: &mut Lowerer<'_>) {
    if node.is_error() || node.is_missing() {
        lowerer.errors.push(Lowerer::error(
            node,
            if node.is_missing() {
                crate::missing_node(node.kind())
            } else {
                crate::unreadable_near(lowerer.text(node))
            },
        ));
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        syntax_errors(child, lowerer);
    }
}
