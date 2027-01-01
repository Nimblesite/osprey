//! The children of a syntax node that belong to the program.
//!
//! A grammar's extras, such as a comment or Python's `\` line join, may stand
//! between any two tokens and are named children too. Code that takes a child
//! by its place asks here, so that no comment is read as code.

use tree_sitter::Node;

/// The named children of `node` without the extras, in source order.
pub(crate) fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .collect()
}

/// The first of [`children`].
pub(crate) fn first(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .find(|child| !child.is_extra())
}

/// Whether `node` itself is written with `token`.
pub(crate) fn has_token(node: Node<'_>, token: &str) -> bool {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .any(|child| child.kind() == token)
}

/// The source of `node` on one line, without the extras inside it and with no
/// blank where one says nothing: `fn (int)` is `fn(int)`, `List< int >` is `List<int>`.
pub(crate) fn code(node: Node<'_>, source: &[u8]) -> String {
    let mut pieces = Vec::new();
    let mut from = node.start_byte();
    for extra in extras(node) {
        pieces.push(from..extra.start_byte());
        from = extra.end_byte();
    }
    pieces.push(from..node.end_byte());
    pieces
        .into_iter()
        .filter_map(|piece| std::str::from_utf8(source.get(piece)?).ok())
        .flat_map(str::split_whitespace)
        .fold(String::new(), with_word)
}

/// `line` and then `word`, with a blank between them only where it separates.
fn with_word(mut line: String, word: &str) -> String {
    if let (Some(before), Some(after)) = (line.chars().last(), word.chars().next())
        && !is_glued(before, after)
    {
        line.push(' ');
    }
    line.push_str(word);
    line
}

fn is_glued(before: char, after: char) -> bool {
    let opens_after_a_name = matches!(after, '(' | '<') && before.is_alphanumeric();
    opens_after_a_name
        || matches!(before, '(' | '<' | '[')
        || matches!(after, ')' | '>' | ']' | ',' | ':')
}

/// Every named child of `node`, the last one first.
fn inner(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    let mut children: Vec<_> = node.named_children(&mut cursor).collect();
    children.reverse();
    children
}

/// The named extras under `node`, in source order.
fn extras(node: Node<'_>) -> Vec<Node<'_>> {
    let mut found = Vec::new();
    let mut open = inner(node);
    while let Some(next) = open.pop() {
        if next.is_extra() {
            found.push(next);
        } else {
            open.extend(inner(next));
        }
    }
    found
}
