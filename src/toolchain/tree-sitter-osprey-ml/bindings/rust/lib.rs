//! Native tree-sitter grammar for Osprey's ML source flavor.
use tree_sitter_language::LanguageFn;

// SAFETY: the generated C parser defines this symbol with exactly this
// signature: no arguments, a pointer to its static language table.
#[expect(
    unsafe_code,
    reason = "sealed FFI boundary: the C parser's language function is the grammar"
)]
unsafe extern "C" {
    fn tree_sitter_osprey_ml() -> *const ();
}

/// Native parser entry point, retaining original ML source byte ranges.
#[expect(
    unsafe_code,
    reason = "sealed FFI boundary: the C parser's language function is the grammar"
)]
// SAFETY: `tree_sitter_osprey_ml` is the generated C parser's language
// function; it takes no arguments and returns a static language table.
pub const LANGUAGE: LanguageFn = unsafe { LanguageFn::from_raw(tree_sitter_osprey_ml) };

/// The grammar's fixtures and helpers, measured with the crate as the Default
/// grammar's inline tests are; the cases live in `tests/cases.rs`.
#[cfg(test)]
mod tests {
    use tree_sitter::{InputEdit, Node, Parser, Point, Tree};

    const BINDINGS: &str = "double x = x * 2\ndescribe value = \"π${value + 1}\"\n";
    const LAYOUT: &str = "effect Clock\n    now : Unit => int\nread () =\n    handle Clock\n        now => 42\n    perform Clock.now ()\n";
    const NESTED: &str =
        "work () =\n    value = (\\() =>\n        first = 3\n        first + 1)\n    value ()\n";
    const INVALID: &str = "describe x = \"${x + }\"\n";
    const ORIGINAL: &str = "sum value = \"${value + 1}\"\n";
    const CHANGED: &str = "sum value = \"${value - 1}\"\n";
    const OPERATOR_BYTE: usize = 21;
    const OPERATOR_END: usize = OPERATOR_BYTE + 1;
    const MALFORMED: [&str; 6] = [
        "construct = Box(item =)\n",
        "double x =\n    x +\n",
        "describe x = \"${}\"\n",
        "describe x = \"${f(}\"\n",
        "type Amount\n",
        "type Amount =\n",
    ];

    fn parser() -> Parser {
        let mut parser = Parser::new();
        parser
            .set_language(&super::LANGUAGE.into())
            .expect("ML grammar loads");
        parser
    }

    #[track_caller]
    fn assert_has_error(tree: &Tree, source: &str) {
        assert!(
            tree.root_node().has_error(),
            "{source}: {}",
            tree.root_node().to_sexp()
        );
    }

    fn parse(source: &str) -> Tree {
        let tree = parser().parse(source, None).expect("native ML tree");
        assert!(
            !tree.root_node().has_error(),
            "{}",
            tree.root_node().to_sexp()
        );
        tree
    }

    fn nodes<'tree>(node: Node<'tree>, kind: &str) -> Vec<Node<'tree>> {
        let mut found = Vec::new();
        if kind.is_empty() || node.kind() == kind {
            found.push(node);
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            found.extend(nodes(child, kind));
        }
        found
    }

    #[track_caller]
    fn count(root: Node<'_>, kind: &str, expected: usize) {
        assert_eq!(nodes(root, kind).len(), expected, "unexpected {kind} count");
    }

    /// The source text `node` spans.
    #[track_caller]
    fn text<'a>(source: &'a str, node: &Node<'_>) -> &'a str {
        source
            .get(node.byte_range())
            .expect("node spans its source")
    }

    #[track_caller]
    fn counted<'tree>(root: Node<'tree>, kind: &str, expected: usize) -> Vec<Node<'tree>> {
        let found = nodes(root, kind);
        assert_eq!(found.len(), expected, "unexpected {kind} count");
        found
    }

    #[track_caller]
    fn sole_slice<'a>(source: &'a str, kind: &str) -> &'a str {
        let tree = parse(source);
        let node = counted(tree.root_node(), kind, 1)
            .first()
            .copied()
            .expect("one node");
        text(source, &node)
    }

    fn replace(
        tree: &mut Tree,
        byte: usize,
        old_len: usize,
        new_len: usize,
        row: usize,
        col: usize,
    ) {
        tree.edit(&InputEdit {
            start_byte: byte,
            old_end_byte: byte + old_len,
            new_end_byte: byte + new_len,
            start_position: Point::new(row, col),
            old_end_position: Point::new(row, col + old_len),
            new_end_position: Point::new(row, col + new_len),
        });
    }

    mod cases;
}
