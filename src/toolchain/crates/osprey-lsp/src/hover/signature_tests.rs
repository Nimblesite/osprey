//! Inferred signatures on hover: resolved slots, holes and built-in
//! constraints [LSP-HOVER-INFERRED-SIGNATURE] [TYPE-CONSTRAINTS].

use crate::test_support::hover;
use crate::testkit::shows;
use lspkit::vfs::PositionEncoding;
const U16: PositionEncoding = PositionEncoding::Utf16;

#[test]
fn an_inferred_signature_fills_resolved_slots_and_holes_the_unsolved_ones() {
    // Implements [LSP-HOVER-INFERRED-SIGNATURE]. `r` resolves to a concrete
    // `int`, so the reader gets it.
    let concrete = hover(
        "fn area(r) = r * r\nlet a = area(5)\n",
        "file:///a.osp",
        0,
        3,
        U16,
    )
    .expect("hover over `area`");
    shows(&concrete, &["fn area(r: int)"]);
    // `xs` is proven to be a LIST; only its element type stays open. The
    // choice used to be `List<t5>` or nothing, and nothing won, because
    // `t5` is an inference artefact whose number shifts when an unrelated
    // line moves. A hole is neither: it keeps everything the checker proved
    // and names nothing it did not ([`osprey_types::render_with_holes`]).
    let generic = hover(
            "fn classify(xs) = match xs {\n  [] => 0\n  [head, ...tail] => 1\n}\nlet e = classify([])\n",
            "file:///b.osp",
            0,
            3,
            U16,
        )
        .expect("hover over `classify`");
    shows(&generic, &["fn classify(xs: List<_>) -> int"]);
    // The artefact itself stays banned, which is what the bare rendering
    // was really protecting.
    assert!(
        !generic.contains("t5") && !generic.contains("<t"),
        "an inference artefact must never reach a reader: {generic}"
    );
    // [TYPE-CONSTRAINTS]: a variable a built-in constrains is shown as its
    // constraint, through every generic level, and never as a bare hole.
    let constrained = "fn show(x) = toString(x)\nfn twice(x) = show(x)\nfn size(xs) = length(xs)\nfn sorted(xs) = listSort(xs)\nfn same(a, b) = a < b\n";
    for (line, expected) in [
        (0, "fn show(x: printable) -> string"),
        (1, "fn twice(x: printable) -> string"),
        (2, "fn size(xs: sized) -> int"),
        (3, "fn sorted(xs: List<sortable>) -> List<sortable>"),
        (4, "fn same(a: comparable, b: comparable) -> bool"),
    ] {
        let md = hover(constrained, "file:///c.osp", line, 3, U16).expect("hover a constrained fn");

        shows(&md, &[expected]);
    }
    let ml = hover(
        "show x = toString x\ntwice x = show x\n",
        "file:///c.ospml",
        1,
        0,
        U16,
    )
    .expect("hover an ML constrained fn");
    crate::testkit::contents(&ml, &["twice : printable -> string"], &["_"]);
}

/// A keyword's word inside a comment or a string is prose: it shows no
/// keyword help, in any flavor, while the same keyword in code still does
/// ([LSP-HOVER-KEYWORD], #604: `in` on a `// @bound p in 0..100` line showed
/// the contravariant-parameter help).
#[test]
fn keyword_help_never_answers_inside_a_comment_or_a_string() {
    let at = |src: &str, needle: &str| -> (u32, u32) {
        let before = src.split(needle).next().expect("needle in source");
        let line = before.matches('\n').count();
        let column = before.rsplit('\n').next().map_or(0, str::len);
        (
            u32::try_from(line).expect("line"),
            u32::try_from(column).expect("column"),
        )
    };
    let cases = [
        (
            "file:///a.osp",
            "let k = match 1 { _ => 2 }\n// in a match comment\nlet s = \"in a match string\"\n",
        ),
        (
            "file:///a.ospml",
            "// @bound p in 0..100\nscale (p, total) = total * p\nk = match 1 with\n  _ -> 2\n",
        ),
        (
            "file:///a.py",
            "# a match in a comment\nk = 1\ns = \"in a match string\"\n",
        ),
        (
            "file:///a.ts",
            "// in a match comment\n/* in a block */\nconst s = \"in a match string\";\nconst t = `a ${s} in a match string`;\n",
        ),
        (
            "file:///a.dart",
            "// in a match comment\n/* in a block */\nvar s = 'in a match string';\n",
        ),
    ];
    for (uri, src) in cases {
        for needle in [
            "in a match comment",
            "in 0..100",
            "match in a comment",
            "in a block",
            "in */",
        ] {
            if src.contains(needle) {
                let (line, column) = at(src, needle);
                let answer = hover(src, uri, line, column, U16).unwrap_or_default();
                assert!(
                    !answer.contains("contravariant"),
                    "{uri}: `{needle}` is a comment: {answer}"
                );
            }
        }
        for needle in ["match comment", "match string", "match in a comment"] {
            if src.contains(needle) {
                let (line, column) = at(src, needle);
                let answer = hover(src, uri, line, column, U16).unwrap_or_default();
                assert!(
                    answer.is_empty(),
                    "{uri}: `{needle}` is prose, not the `match` keyword: {answer}"
                );
            }
        }
    }
    for (uri, src, needle) in [
        ("file:///a.osp", "let k = match 1 { _ => 2 }\n", "match 1"),
        ("file:///a.ospml", "k = match 1 with\n  _ -> 2\n", "match 1"),
    ] {
        let (line, column) = at(src, needle);
        let answer = hover(src, uri, line, column, U16).expect("the keyword in code still answers");
        assert!(answer.contains("match"), "{uri}: {answer}");
    }
}
