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

fn replace(tree: &mut Tree, byte: usize, old_len: usize, new_len: usize, row: usize, col: usize) {
    tree.edit(&InputEdit {
        start_byte: byte,
        old_end_byte: byte + old_len,
        new_end_byte: byte + new_len,
        start_position: Point::new(row, col),
        old_end_position: Point::new(row, col + old_len),
        new_end_position: Point::new(row, col + new_len),
    });
}

#[test]
fn interpolation_retains_native_operators_and_unicode_byte_ranges() {
    let tree = parse(BINDINGS);
    let root = tree.root_node();
    count(root, "function_declaration", 2);
    count(root, "interpolation", 1);
    let expressions = counted(root, "binary_expression", 2);
    let slices: Vec<_> = expressions
        .iter()
        .map(|node| text(BINDINGS, node))
        .collect();
    assert_eq!(slices, ["x * 2", "value + 1"]);
    let operator = expressions
        .get(1)
        .copied()
        .expect("element 1")
        .child_by_field_name("operator")
        .expect("operator");
    assert_eq!(text(BINDINGS, &operator), "+");
    assert_eq!(operator.start_position().row, 1);
}

#[test]
fn layout_effects_handlers_and_nested_bracket_regions_are_native_nodes() {
    let tree = parse(LAYOUT);
    count(tree.root_node(), "effect_declaration", 1);
    count(tree.root_node(), "handler_arm", 1);
    count(tree.root_node(), "perform_expression", 1);
    let nested = parse(NESTED);
    count(nested.root_node(), "block", 2);
    count(nested.root_node(), "function_declaration", 3);
    count(nested.root_node(), "lambda_expression", 1);
}

#[test]
fn invalid_interpolation_is_a_visible_parse_error() {
    let tree = parser().parse(INVALID, None).expect("error tree");
    assert_has_error(&tree, INVALID);
}

#[test]
fn malformed_fields_bodies_and_interpolation_never_parse_cleanly() {
    for source in MALFORMED {
        let tree = parser().parse(source, None).expect("visible recovery tree");
        assert_has_error(&tree, source);
    }
}

#[test]
fn incremental_operator_edit_matches_fresh_parse_and_ranges() {
    let mut parser = parser();
    let mut original = parse(ORIGINAL);
    replace(&mut original, OPERATOR_BYTE, 1, 1, 0, OPERATOR_BYTE);
    let changed = parser
        .parse(CHANGED, Some(&original))
        .expect("incremental parse");
    assert!(!changed.root_node().has_error());
    assert_eq!(
        changed.root_node().to_sexp(),
        parse(CHANGED).root_node().to_sexp()
    );
    let binaries = counted(changed.root_node(), "binary_expression", 1);
    let operator = binaries
        .first()
        .copied()
        .expect("element 0")
        .child_by_field_name("operator")
        .expect("operator field");
    assert_eq!(operator.byte_range(), OPERATOR_BYTE..OPERATOR_END);
    assert_eq!(text(CHANGED, &operator), "-");
}

fn ml_sources(directory: &std::path::Path) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut sources = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        if path
            .file_name()
            .is_some_and(|name| name == "failscompilation")
        {
            continue;
        }
        if path.is_dir() {
            sources.extend(ml_sources(&path)?);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "ospml")
        {
            sources.push(path);
        }
    }
    sources.sort();
    Ok(sources)
}

#[test]
fn abstract_signature_types_preserve_the_following_members() {
    let source = "signature MoneyApi\n    type Amount\n    fromCents : int -> Amount\n";
    assert_eq!(sole_slice(source, "signature_type"), "type Amount");
    assert_eq!(
        sole_slice(source, "ml_signature"),
        "fromCents : int -> Amount"
    );
}

#[test]
fn empty_maps_and_function_lists_remain_distinct_collections() {
    let source = "empty = [=>]\ncallbacks = [(\\x => x + 1)]\nvalues = [\"key\" => 3]\nbare = [\\x => x + 1]\n";
    let tree = parse(source);
    let maps = counted(tree.root_node(), "map_literal", 2);
    assert_eq!(
        text(source, &maps.first().copied().expect("element 0")),
        "[=>]"
    );
    let lists = counted(tree.root_node(), "list_literal", 2);
    for list in lists {
        count(list, "lambda_expression", 1);
    }
    count(maps.get(1).copied().expect("element 1"), "map_entry", 1);
}

#[test]
fn layout_types_and_effect_rows_retain_structural_nodes() {
    let source = "type Envelope T U =\n    payload : T\n    metadata : U\ntype Tree T =\n    Leaf\n    Node\n        value : T\nread : Unit -> List<int> ! [Clock]\n";
    let tree = parse(source);
    let root = tree.root_node();
    count(root, "type_declaration", 2);
    count(root, "type_parameter", 3);
    count(root, "field_declaration", 3);
    count(root, "ml_variant", 2);
    count(root, "ml_effect_row", 1);
    count(root, "generic_type", 1);
    let module = "module Numbers\n    export extern twice (n : int) -> int\n";
    assert_eq!(
        sole_slice(module, "extern_declaration"),
        "extern twice (n : int) -> int"
    );
    let arms = "pick r = match r\n    { n = Digit (0 | 1) } | { n = Blank } => 1\n    _ => 0\n";
    let patterns = parse(arms);
    count(patterns.root_node(), "or_pattern", 2);
    count(patterns.root_node(), "field_slot", 2);
}

#[test]
fn multiargument_type_application_stays_one_signature_statement() {
    let source = "value : Result string string\n";
    let tree = parse(source);
    count(tree.root_node(), "statement", 1);
    count(tree.root_node(), "type_identifier", 3);
    assert_eq!(sole_slice(source, "ml_signature"), source.trim_end());
}

#[test]
fn tupled_and_curried_parameter_shapes_remain_distinct() {
    let source = "flat (x, y) = x + y\ncurried x y = x + y\n";
    let tree = parse(source);
    let functions = counted(tree.root_node(), "function_declaration", 2);
    count(
        functions.first().copied().expect("element 0"),
        "tuple_parameters",
        1,
    );
    count(
        functions.get(1).copied().expect("element 1"),
        "tuple_parameters",
        0,
    );
    for function in functions {
        count(function, "parameter", 2);
    }
}

#[test]
fn concurrency_keywords_have_native_operation_nodes() {
    let source = "work ch =\n    worker = spawn\n        send ch 7\n        yield 1\n        9\n    seen = recv ch\n    await worker\n";
    let tree = parse(source);
    for kind in [
        "spawn_expression",
        "await_expression",
        "send_expression",
        "recv_expression",
        "yield_expression",
    ] {
        count(tree.root_node(), kind, 1);
    }
    // [CONCURRENCY-SELECT] The editor exposes each selectable operation and its binder.
    let selection = "pick ch = select\n    n = recv ch => n\n    recv ch => 1\n    send ch 7 => 2\n    timeout 5 => 3\n    _ => 4\n";
    let tree = parse(selection);
    let arms = counted(tree.root_node(), "select_arm", 5);
    let operations: Vec<_> = arms
        .iter()
        .map(|arm| arm.child_by_field_name("operation").map(|node| node.kind()))
        .collect();
    assert_eq!(
        operations,
        [
            Some("recv_expression"),
            Some("recv_expression"),
            Some("send_expression"),
            Some("select_timeout"),
            None
        ]
    );
    assert_eq!(
        arms.iter()
            .filter(|arm| arm.child_by_field_name("binding").is_some())
            .count(),
        1
    );
}

#[test]
fn negative_argument_spacing_preserves_calls_and_subtraction() {
    let source = "applied = f -3\ntight = f-3\nspaced = f - 3\n";
    let tree = parse(source);
    let functions = counted(tree.root_node(), "function_declaration", 3);
    count(
        functions.first().copied().expect("element 0"),
        "call_expression",
        1,
    );
    count(
        functions.first().copied().expect("element 0"),
        "binary_expression",
        0,
    );
    for function in functions.iter().skip(1) {
        let binary = counted(*function, "binary_expression", 1);
        let operator = binary
            .first()
            .copied()
            .expect("element 0")
            .child_by_field_name("operator")
            .expect("subtraction operator");
        assert_eq!(text(source, &operator), "-");
        count(*function, "call_expression", 0);
    }
}

#[test]
fn block_use_keeps_binders_and_tight_comparisons_distinct() {
    let source = "work x =\n    use a, b <- both (x, x)\n    use <- scoped a\n    use _ <- guard b\n    x<-1\nvalue = identity<int> 5\n";
    let tree = parse(source);
    let uses = counted(tree.root_node(), "use_statement", 3);
    assert_eq!(
        uses.iter()
            .map(|node| node
                .child_by_field_name("binders")
                .map(|n| text(source, &n)))
            .collect::<Vec<_>>(),
        [Some("a, b"), None, Some("_")]
    );
    assert_eq!(sole_slice(source, "binary_expression"), "x<-1");
    assert_eq!(sole_slice(source, "unary_expression"), "-1");
    assert!(nodes(tree.root_node(), "call_expression")
        .iter()
        .any(|node| text(source, node) == "identity<int> 5"));
}

fn ranges(tree: &Tree) -> Vec<(String, std::ops::Range<usize>, Point, Point)> {
    nodes(tree.root_node(), "")
        .into_iter()
        .map(|node| {
            (
                node.kind().to_owned(),
                node.byte_range(),
                node.start_position(),
                node.end_position(),
            )
        })
        .collect()
}

#[test]
fn incremental_nested_layout_edit_preserves_every_node_range(
) -> Result<(), Box<dyn std::error::Error>> {
    let start = NESTED.find('3').ok_or("nested literal")?;
    let changed = NESTED.replacen('3', "30", 1);
    let mut original = parse(NESTED);
    replace(&mut original, start, 1, 2, 2, 16);
    let mut parser = parser();
    let incremental = parser
        .parse(&changed, Some(&original))
        .ok_or("incremental tree")?;
    let fresh = parse(&changed);
    assert!(!incremental.root_node().has_error());
    assert_eq!(
        incremental.root_node().to_sexp(),
        fresh.root_node().to_sexp()
    );
    assert_eq!(ranges(&incremental), ranges(&fresh));
    Ok(())
}

#[test]
fn real_ml_programs_parse_without_errors() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../osprey");
    let files = [
        ml_sources(&root.join("tests"))?,
        ml_sources(&root.join("examples"))?,
    ]
    .concat();
    assert!(
        files.len() >= 203,
        "the real-program corpus must not shrink"
    );
    let mut parser = parser();
    let mut failures = Vec::new();
    for path in &files {
        let source = std::fs::read_to_string(path)?;
        let tree = parser.parse(&source, None).ok_or("missing parse tree")?;
        if tree.root_node().has_error() {
            failures.push(path.strip_prefix(&root)?.display().to_string());
        }
    }
    assert!(
        failures.is_empty(),
        "{}/{} native ML files failed:\n{}",
        failures.len(),
        files.len(),
        failures.join("\n")
    );
    Ok(())
}

/// The top-level declarations of `source`, each read through its node's byte range.
fn declarations(source: &str) -> Vec<&str> {
    let tree = parser().parse(source, None).expect("tree");
    let mut cursor = tree.root_node().walk();
    let ranges: Vec<_> = tree
        .root_node()
        .named_children(&mut cursor)
        .map(|node| node.byte_range())
        .collect();
    ranges
        .into_iter()
        .map(|range| source.get(range).expect("range inside source"))
        .collect()
}

const BLOCK: &str = "double x =\n    x * 2\n";
const NESTED_BLOCK: &str = "pick x =\n    match x\n        0 => \"zero\"\n        _ => \"many\"\n";
const RECORD: &str = "type Point =\n    x : int\n    y : int\n";
const EFFECT: &str = "effect Clock\n    now : Unit => int\n";
const UNFINISHED: &str = "unfinished value =\n    if value > then\n        value +\n";

/// [FLAVOR-ML-LAYOUT] Nimblesite/osprey#374: a declaration that ends in an indented block
/// ends at the end of its own last line. The blank lines, spaces and line breaks before
/// the next declaration belong to no declaration, on every separator and at end of file.
#[test]
fn a_block_declaration_ends_at_its_own_last_line_whatever_follows() {
    for block in [BLOCK, NESTED_BLOCK, RECORD, EFFECT] {
        assert_eq!(declarations(block), [block], "at end of file");
        for gap in ["", "\n", "\n\n\n", "   \n", "\n    \n\t\n", "\r\n"] {
            for next in ["next y = y\n", "next y =\n    y\n", BLOCK] {
                let source = format!("{block}{gap}{next}");
                let found = declarations(&source);
                assert_eq!(found.first(), Some(&block), "{source:?}");
                assert_eq!(found.len(), 2, "{source:?}");
                let next_found = found.get(1).copied().unwrap_or_default();
                assert!(
                    next.starts_with(next_found) && !next_found.is_empty(),
                    "{source:?}: {next_found:?}"
                );
            }
        }
    }
}

/// The byte-exact repro from #374: an 84-byte function, a blank line, then an unfinished
/// declaration. The function ends at byte 84 and the broken neighbour stays its own error.
#[test]
fn an_unfinished_neighbour_never_extends_the_declaration_before_it() {
    let function =
        "sums items =\n    counted = length items\n    summed = sum items\n    summed + counted\n";
    assert_eq!(function.len(), 84);
    let source = format!("{function}\n{UNFINISHED}");
    let tree = parser().parse(&source, None).expect("tree");
    let first = tree.root_node().named_child(0).expect("the function");
    assert_eq!(first.byte_range(), 0..84);
    assert!(!first.has_error());
    assert!(tree.root_node().has_error());
    assert_eq!(declarations(function), [function]);
}

/// One-line declarations keep their ranges: the line's own text, with no line break.
#[test]
fn one_line_declarations_keep_their_ranges() {
    for gap in ["", "\n", "\n\n  \n"] {
        let source = format!("one x = x\n{gap}next y = y\n");
        assert_eq!(
            declarations(&source),
            ["one x = x", "next y = y"],
            "{source:?}"
        );
    }
}
