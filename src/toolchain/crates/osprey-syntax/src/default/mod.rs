//! The **Default flavor** frontend: C-style braces, parens-and-named-argument
//! calls, explicit currying — the language of specs 0001–0022. It parses with
//! the embedded **tree-sitter** grammar and lowers that CST to the canonical
//! [`osprey_ast::Program`] with an explicit recursive descent over named nodes
//! (no visitor plumbing, exhaustive matching).
//!
//! This is one of the sibling flavor folders; all
//! converge on the same AST, after which nothing may tell them apart
//! ([FLAVOR-BOUNDARY], docs/specs/language/0023-LanguageFlavors.md). Errors are
//! collected, never fatal: the frontend never panics on bad input and always
//! produces a best-effort tree.

use crate::{Flavor, Parsed, SyntaxError};
use osprey_ast::{Position, Program};
use tree_sitter::{Node, Parser, Point, Tree};

pub(crate) mod binding_ranges;
mod expr;
mod handle_rest;
mod handlers;
mod inner_doc;
mod kernel;
mod lower;
mod modules;
pub(crate) mod use_rest;

fn is_i64_min_magnitude_text(text: &str) -> bool {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != '(' && *c != ')')
        .eq(crate::I64_MIN_MAGNITUDE.chars())
}

pub(crate) use lower::Lowerer;

pub(crate) fn binding_ranges(source: &str) -> Vec<crate::BindingRange> {
    binding_ranges::collect(source)
}

/// The Default (brace) frontend: tree-sitter CST + [`Lowerer`] → [`Program`].
pub(crate) fn parse(source: &str) -> Parsed {
    let Some(tree) = parse_tree(source) else {
        return Parsed {
            program: Program {
                statements: Vec::new(),
                doc: None,
            },
            errors: vec![SyntaxError {
                message: "Osprey could not load its own grammar. Reinstall Osprey, and report it as a compiler bug.".to_owned(),
                position: Position { line: 1, column: 0 },
            }],
            flavor: Flavor::Default,
        };
    };
    let root = tree.root_node();
    if let Err(error) = crate::check_tree_depth(root) {
        return Parsed {
            program: Program {
                statements: Vec::new(),
                doc: None,
            },
            errors: vec![error],
            flavor: Flavor::Default,
        };
    }
    let lowerer = Lowerer::new(source.as_bytes());
    let program = lowerer.lower_program(root);
    let mut errors = Vec::new();
    collect_errors(root, source.as_bytes(), &mut errors);
    inner_doc::reclassify(root, source.as_bytes(), &mut errors);
    handle_rest::check(root, &mut errors);
    use_rest::check(root, &mut errors);
    Parsed {
        program,
        errors,
        flavor: Flavor::Default,
    }
}

/// Run only the tree-sitter parse (used by tooling that wants the raw CST).
///
/// Returns [`None`] if the embedded Osprey grammar cannot be loaded or
/// tree-sitter declines to produce a tree (neither happens for a valid build).
#[must_use]
pub(crate) fn parse_tree(source: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_osprey::LANGUAGE.into())
        .ok()?;
    parser.parse(source, None)
}

fn collect_errors(node: Node<'_>, src: &[u8], out: &mut Vec<SyntaxError>) {
    if let Some(name) = node.child_by_field_name("budget_name")
        && name.utf8_text(src) != Ok("deadline")
    {
        out.push(SyntaxError {
            message: "Use `deadline:` to give this `spawn` a time budget.".to_owned(),
            position: position_from_point(name.start_position()),
        });
    }
    if let Some(error) = call_variance_error(node, src) {
        out.push(error);
        return;
    }
    if let Some(error) = mixed_argument_list_error(node, src) {
        out.push(error);
    }
    if node.is_error() {
        out.push(error_node_message(node, src));
    } else if node.is_missing() {
        out.push(SyntaxError {
            message: crate::missing_node(node.kind()),
            position: position_from_point(node.start_position()),
        });
    } else if node.kind() == "identifier"
        && node
            .utf8_text(src)
            .is_ok_and(|word| MODULE_KEYWORDS.contains(&word))
    {
        let p = node.start_position();
        let word = node.utf8_text(src).unwrap_or_default();
        out.push(SyntaxError {
            message: format!("`{word}` is reserved for the module system, so it cannot be a name here. Choose another name."),
            position: position_from_point(p),
        });
    } else if node.kind() == "integer" {
        let text = node.utf8_text(src).unwrap_or_default();
        if crate::signed_int(is_negative_numeric(node, src), text).is_none() {
            out.push(SyntaxError {
                message: crate::int_out_of_range(text),
                position: position_from_point(node.start_position()),
            });
        }
    } else if node.kind() == "float" {
        // [FLOAT-LITERAL-RANGE] Match the ML lexer's finite-literal contract.
        let text = node.utf8_text(src).unwrap_or_default();
        if !text.parse::<f64>().is_ok_and(f64::is_finite) {
            out.push(SyntaxError {
                message: crate::float_out_of_range(text),
                position: position_from_point(node.start_position()),
            });
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_errors(child, src, out);
    }
}

/// Variance declares a binder; it cannot decorate a call's type argument.
/// Characters of the offending text an error quotes: enough to find it, never
/// a whole block of escaped source.
const SNIPPET_CHARS: usize = 40;

/// What a tree-sitter ERROR node means, pointed at the token to change: a `;`
/// is a C-style terminator Osprey does not have; anything else quotes the
/// first line of the text the parser could not place.
fn error_node_message(node: Node<'_>, src: &[u8]) -> SyntaxError {
    if let Some(error) = exponent_error(node, src) {
        return error;
    }
    match semicolon_in(node) {
        Some(semicolon) => SyntaxError {
            message: "This `;` is not needed, because Osprey ends a statement at the line break. Delete it."
                .to_string(),
            position: position_from_point(semicolon.start_position()),
        },
        None => SyntaxError {
            message: crate::unreadable_near(&snippet(node.utf8_text(src).unwrap_or(""))),
            position: position_from_point(node.start_position()),
        },
    }
}

/// The length of a sign and the blanks after it, where `text` starts with one:
/// a pattern's sign is part of the ERROR node, a value's is not.
fn sign_len(text: &[u8]) -> usize {
    match text {
        [b'+' | b'-', rest @ ..] => {
            1 + rest
                .iter()
                .take_while(|b| matches!(b, b' ' | b'\t'))
                .count()
        }
        _ => 0,
    }
}

/// Where the number that `at` stands in or after starts, unless it is the tail
/// of a name.
fn number_start(src: &[u8], at: usize) -> Option<usize> {
    let digits = src
        .get(..at)?
        .iter()
        .rev()
        .take_while(|b| b.is_ascii_digit() || **b == b'.')
        .count();
    let start = at - digits;
    let before = start.checked_sub(1).and_then(|i| src.get(i));
    let named = before.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
    (!named).then_some(start)
}

/// An ERROR node that starts inside an exponent-notation literal is that
/// literal, refused by name ([LEX-NUMBER-EXPONENT]).
fn exponent_error(node: Node<'_>, src: &[u8]) -> Option<SyntaxError> {
    let at = node.start_byte() + sign_len(src.get(node.byte_range())?);
    let start = number_start(src, at)?;
    let len = crate::exponent_literal_len(src.get(start..)?)?;
    let literal = std::str::from_utf8(src.get(start..start + len)?).ok()?;
    let mut position = position_from_point(node.start_position());
    let column = usize::try_from(position.column).ok()? + start;
    position.column = u32::try_from(column.checked_sub(node.start_byte())?).ok()?;
    Some(SyntaxError {
        message: crate::exponent_not_accepted(literal),
        position,
    })
}

/// The first `;` token inside an ERROR node, at any depth.
fn semicolon_in(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
    children.into_iter().find_map(|child| {
        if child.kind() == ";" {
            Some(child)
        } else {
            semicolon_in(child)
        }
    })
}

/// The first line of `text`, trimmed, cut to [`SNIPPET_CHARS`] with an ellipsis.
fn snippet(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    if line.chars().count() > SNIPPET_CHARS {
        format!("{}…", line.chars().take(SNIPPET_CHARS).collect::<String>())
    } else {
        line.to_string()
    }
}

/// The type argument right after a variance marker.
fn marked_argument(args: Node<'_>) -> Option<Node<'_>> {
    let list = crate::nodes::first(args)?;
    let marker = list.child_by_field_name("variance")?;
    crate::nodes::children(list)
        .into_iter()
        .find(|child| child.start_byte() > marker.start_byte())
}

fn call_variance_error(node: Node<'_>, src: &[u8]) -> Option<SyntaxError> {
    if node.kind() != "call_expression" {
        return None;
    }
    let args = node.child_by_field_name("type_arguments")?;
    let argument = marked_argument(args)?.utf8_text(src).ok()?;
    let callee = node.child_by_field_name("callee")?.utf8_text(src).ok()?;
    Some(SyntaxError {
        message: format!(
            "Variance markers belong only on type and effect declarations, not on the call to `{callee}`. Remove the marker from `{argument}`."
        ),
        position: position_from_point(node.start_position()),
    })
}

/// Only `httpListen(server, handle, deadline: ms)` permits a trailing named
/// budget after positional arguments ([CALL-ARGUMENTS], [ERR-FIBER-SERVER-DEADLINE]).
fn mixed_argument_list_error(node: Node<'_>, src: &[u8]) -> Option<SyntaxError> {
    if node.kind() != "argument_list" {
        return None;
    }
    let mut cursor = node.walk();
    let mut has_positional = false;
    let mut named_list = None;
    for child in node.named_children(&mut cursor) {
        has_positional |= child.kind() == "expression";
        if child.kind() == "named_argument_list" {
            named_list = Some(child);
        }
    }
    let nal = named_list.filter(|_| has_positional)?;
    let callee = node
        .parent()
        .filter(|p| p.kind() == "call_expression")
        .and_then(|p| p.child_by_field_name("callee"))
        .and_then(|c| c.utf8_text(src).ok());
    if callee != Some("httpListen") {
        return Some(SyntaxError {
            message: "Positional and named arguments cannot be mixed in one argument list."
                .to_owned(),
            position: position_from_point(nal.start_position()),
        });
    }
    let ok = matches!(crate::nodes::children(nal).as_slice(), [only] if only
        .child_by_field_name("name")
        .and_then(|name| name.utf8_text(src).ok())
        == Some("deadline"));
    (!ok).then(|| SyntaxError {
        message: "Use `deadline:` to give `httpListen` a per-request time budget.".to_owned(),
        position: position_from_point(nal.start_position()),
    })
}

fn is_negative_numeric(node: Node<'_>, src: &[u8]) -> bool {
    let mut ancestor = node.parent();
    while let Some(parent) = ancestor {
        let is_negative = parent
            .child_by_field_name("operator")
            .and_then(|op| op.utf8_text(src).ok())
            == Some("-");
        if parent.kind() == "unary_expression" && is_negative {
            return parent
                .child_by_field_name("operand")
                .is_some_and(|n| is_i64_min_magnitude_text(&crate::nodes::code(n, src)));
        }
        if parent.kind() == "pattern" && is_negative {
            return true;
        }
        if matches!(parent.kind(), "statement" | "source_file") {
            break;
        }
        ancestor = parent.parent();
    }
    false
}

/// Tree-sitter keywords are contextual at identifier-only parse states. The
/// language contract reserves module words globally, so reject an identifier
/// node carrying one even when the CST could otherwise accept it.
///
/// Exactly the words [LEX-RESERVED] lists, and no others. `extra` is NOT one:
/// the grammar uses it only in signature-ascription position (`: Sig + extra`),
/// where it is read from its own CST field, so reserving the bare word globally
/// rejected an ordinary binding the spec allows — and rejected it in Default
/// only, splitting the flavors on a name ML accepts.
const MODULE_KEYWORDS: &[&str] = &["namespace", "signature", "export", "opaque", "state", "as"];

/// Convert a tree-sitter point to Osprey's one-based-line source position.
pub(crate) fn position_from_point(point: Point) -> Position {
    Position {
        line: u32::try_from(point.row)
            .unwrap_or(u32::MAX)
            .saturating_add(1),
        column: u32::try_from(point.column).unwrap_or(u32::MAX),
    }
}

pub(crate) fn string_literals(source: &str) -> Vec<crate::fragment_ranges::Literal> {
    binding_ranges::literals(source)
}

#[cfg(test)]
mod tests;

/// Every Default leaf token as the closing-run counter sees it. Zero-width
/// scanner tokens (statement breaks, call gaps) are whitespace; strings and
/// comments are single leaves, so brackets inside them never count.
/// Implements [LINT-NESTING-LAMBDA].
pub(crate) fn bracket_tokens(source: &str) -> Vec<crate::closing_runs::BracketToken> {
    use crate::closing_runs::BracketToken;
    let Some(tree) = parse_tree(source) else {
        return Vec::new();
    };
    let mut leaves = Vec::new();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        if node.child_count() > 0 && !matches!(node.kind(), "comment" | "string_content") {
            let mut cursor = node.walk();
            let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
            stack.extend(children.into_iter().rev());
        } else if node.start_byte() < node.end_byte() {
            leaves.push(match node.kind() {
                ")" | "}" | "]" => BracketToken::Closer(position_from_point(node.start_position())),
                _ => BracketToken::Other,
            });
        }
    }
    leaves
}
