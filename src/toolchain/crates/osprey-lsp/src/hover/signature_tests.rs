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

/// Anywhere on a `@bound` guarantee line, the hover says what it promises in
/// plain words and what checks it, never more than is enforced
/// ([LSP-HOVER-GUARANTEE], #604).
#[test]
fn a_guarantee_line_hovers_with_its_promise_in_plain_words() {
    let checked = "// osprey: types=bounded\n\nnamespace demo\n\nmodule Percent\n    // @bound p in 0..100\n    export scale (p, total) = intDiv (total * p, 100)\n";
    for column in [7, 14, 16, 19, 21] {
        let answer = hover(checked, "file:///p.ospml", 5, column, U16).expect("a guarantee hover");
        shows(
            &answer,
            &[
                "`p` must be from 0 to 100.",
                "Only the `bounded` type discipline this file selects checks it",
                "Only the `bounded` type discipline this file selects checks it",
            ],
        );
        assert!(!answer.contains("contravariant"), "{answer}");
    }
    let unchecked = checked.replace("// osprey: types=bounded\n", "");
    let answer = hover(&unchecked, "file:///p.ospml", 4, 9, U16).expect("a guarantee hover");
    shows(&answer, &["`p` must be from 0 to 100.", "This file selects no type discipline (`// osprey: types=<name>`), so nothing checks this guarantee."]);
    for (range, words) in [
        ("0..9223372036854775807", "`n` must be 0 or more."),
        ("-5..9223372036854775807", "`n` must be -5 or more."),
        ("-9223372036854775808..7", "`n` must be 7 or less."),
        ("-3..-3", "`n` must be from -3 to -3."),
    ] {
        let src = format!(
            "// osprey: types=bounded\nmodule M\n    // @BOUND n in {range}\n    export f n = n\n"
        );
        let answer = hover(&src, "file:///m.ospml", 2, 10, U16).expect("a guarantee hover");
        shows(&answer, &[words]);
    }
    for bad in [
        "// @bound p in 100..0",
        "// @bound p 0..100",
        "// @bound p in 0..x",
        "// @bound in 0..100",
    ] {
        let src = format!("module M\n    {bad}\n    export f p = p\n");
        let answer =
            hover(&src, "file:///m.ospml", 1, 8, U16).expect("an unreadable guarantee hover");
        shows(
            &answer,
            &["This guarantee cannot be read. Write `@bound <parameter> in <lo>..<hi>`"],
        );
    }
    let python = "# osprey: flavor=python\n# osprey: types=bounded\n# @bound p in 1..9\ndef f(p):\n    return p\n";
    let answer = hover(python, "file:///p.py", 2, 4, U16).expect("a Python guarantee hover");
    shows(&answer, &["`p` must be from 1 to 9."]);
    let py_bad = "# osprey: flavor=python\n# @bound p 0..100\ndef f(p):\n    return p\n";
    let py_answer = hover(py_bad, "file:///p.py", 1, 4, U16).expect("Python bad guarantee hover");
    shows(
        &py_answer,
        &["`# @bound p in 0..100`", "`# osprey: types=<name>`"],
    );
    assert!(hover(
        "// a plain comment\nlet x = 1\n",
        "file:///a.osp",
        0,
        5,
        U16
    )
    .is_none_or(|h| !h.contains("Guarantee")));
}

/// A function's hover lists the guarantees written above it, at its
/// declaration and at a call, with what checks them (#604).
#[test]
fn a_function_hover_lists_its_guarantees() {
    let src = "// osprey: types=bounded\n\nnamespace demo\n\nmodule Percent\n    (** `p` percent of `total`. *)\n    // @bound p in 0..100\n    // @bound total in 0..9223372036854775807\n    export scale (p, total) = intDiv (total * p, 100)\n\n    export half total = scale (50, total)\n";
    for (line, column) in [(8, 12), (10, 24)] {
        let answer = hover(src, "file:///p.ospml", line, column, U16).expect("a hover on scale");
        shows(
            &answer,
            &[
                "**Guarantees**",
                "- `p` must be from 0 to 100.",
                "- `total` must be 0 or more.",
                "Only the `bounded` type discipline this file selects checks it",
                "percent of",
            ],
        );
    }
    let plain = hover(src, "file:///p.ospml", 10, 12, U16).expect("a hover on half");
    assert!(!plain.contains("Guarantees"), "half has none: {plain}");
}

/// A bounded parameter's hover shows its range, in the parameter list and in
/// the body; an unbounded one shows none (#604).
#[test]
fn a_bounded_parameter_hovers_with_its_range() {
    let src = "// osprey: types=bounded\n\nnamespace demo\n\nmodule Percent\n    // @bound p in 0..100\n    export scale (p, total) = intDiv (total * p, 100)\n";
    let line = src.lines().nth(6).expect("the declaration");
    for column in [
        line.find("(p").expect("param") + 1,
        line.rfind("* p").expect("body") + 2,
    ] {
        let column = u32::try_from(column).expect("column");
        let answer = hover(src, "file:///p.ospml", 6, column, U16).expect("a hover on p");
        shows(&answer, &["p", "`p` must be from 0 to 100."]);
    }
    let column = u32::try_from(line.find("total)").expect("total")).expect("column");
    let total = hover(src, "file:///p.ospml", 6, column, U16).unwrap_or_default();
    assert!(!total.contains("must be"), "total is unbounded: {total}");
}

/// A function and its parameters hover with their inferred types wherever the
/// function is declared: top level, namespace, module and nested module, in ML
/// and Default (#696).
#[test]
fn functions_hover_with_inferred_types_in_every_scope() {
    for (uri, src) in [
        ("file:///a.ospml", "scale (p, total) = total * p\n"),
        ("file:///b.ospml", "namespace demo\n\nscale (p, total) = total * p\n"),
        ("file:///c.ospml", "namespace demo\n\nmodule Percent\n    export scale (p, total) = total * p\n"),
        ("file:///d.ospml", "module Outer\n    module Percent\n        export scale (p, total) = total * p\n"),
        ("file:///e.osp", "namespace demo {\n    module Percent {\n        export fn scale(p, total) = total * p\n    }\n}\n"),
    ] {
        let line = src.lines().position(|l| l.contains("scale")).expect("declaration");
        let text = src.lines().nth(line).expect("line");
        let at = |needle: &str| u32::try_from(text.find(needle).expect("needle")).expect("column");
        let line = u32::try_from(line).expect("line");
        let total = hover(src, uri, line, at("total)"), U16).unwrap_or_default();
        assert!(total.contains("total") && total.contains("int"), "{uri}: total: {total}");
        let scale = hover(src, uri, line, at("scale"), U16).unwrap_or_default();
        assert!(scale.contains("int") && !scale.contains('_'), "{uri}: scale: {scale}");
    }
    // A same-named function elsewhere in the file never lends its types: a
    // document checked alone cannot tell the two apart, so neither borrows.
    let src = "namespace demo\n\nmodule Percent\n    export scale (p, total) = total * p\n\nmodule Words\n    export scale (s) = s + \"!\"\n";
    for (line, needle, other) in [(3, "scale", "string"), (6, "scale", "int")] {
        let text = src.lines().nth(line).expect("line");
        let column = u32::try_from(text.find(needle).expect("needle")).expect("column");
        let answer = hover(
            src,
            "file:///f.ospml",
            u32::try_from(line).expect("line"),
            column,
            U16,
        )
        .unwrap_or_default();
        assert!(
            answer.contains("scale") && !answer.contains(other),
            "line {line}: {answer}"
        );
    }
}

/// A function that calls a module function by its qualified name hovers with
/// the types the checker inferred, as do its parameters, in every scope and
/// call shape, in ML and Default (#700).
#[test]
fn callers_of_a_qualified_module_function_hover_with_inferred_types() {
    let module = "namespace demo\n\nmodule Percent\n    export scale (p, total) = total * p\n\n";
    let default = "namespace demo {\n    module Percent {\n        export fn scale(p, total) = total * p\n    }\n";
    for (uri, src) in [
        (
            "file:///a.ospml",
            format!("{module}caller x = Percent::scale (x, 50)\n"),
        ),
        (
            "file:///b.ospml",
            format!("{module}caller x = demo::Percent::scale (x, 50)\n"),
        ),
        (
            "file:///c.ospml",
            format!("{module}caller x = x |> Percent::scale 50\n"),
        ),
        (
            "file:///d.ospml",
            format!("{module}module Use\n    export caller x = Percent::scale (x, 50)\n"),
        ),
        (
            "file:///e.ospml",
            format!("{module}caller x = (\\y => Percent::scale (y, 50)) x\n"),
        ),
        (
            "file:///f.osp",
            format!("{default}    fn caller(x) = Percent::scale(x, 50)\n}}\n"),
        ),
    ] {
        let line = src
            .lines()
            .position(|l| l.contains("caller"))
            .expect("caller");
        let text = src.lines().nth(line).expect("line");
        let at = |needle: &str| u32::try_from(text.find(needle).expect("needle")).expect("column");
        let line = u32::try_from(line).expect("line");
        let caller = hover(&src, uri, line, at("caller"), U16).unwrap_or_default();
        let typed =
            caller.contains("caller : int -> int") || caller.contains("caller(x: int) -> int");
        assert!(typed && !caller.contains('_'), "{uri}: caller: {caller}");
        let param = if text.contains("fn caller(") {
            "x)"
        } else {
            "x ="
        };
        let x = hover(&src, uri, line, at(param), U16).unwrap_or_default();
        assert!(
            x.contains("x : int") || x.contains("x: int"),
            "{uri}: x: {x}"
        );
    }
}

/// A call from another file of the project hovers with the callee's
/// guarantees, and says that such calls are not checked yet (#604).
#[test]
fn a_call_from_another_file_hovers_with_the_callees_guarantees() -> std::io::Result<()> {
    let fixture = crate::test_support::ProjectFixture::new("ospml")?;
    let declaring = "// osprey: types=bounded\n\nnamespace demo\n\nmodule Percent\n    // @bound p in 0..100\n    export scale (p, total) = intDiv (total * p, 100)\n";
    let using = "namespace demo\n\nhalf total = Percent::scale (50, total)\n";
    let _declared = fixture.write("percent", declaring)?;
    let uri = fixture.write("main", using)?;
    let column = u32::try_from(
        using
            .lines()
            .nth(2)
            .and_then(|l| l.find("scale"))
            .unwrap_or(0),
    )
    .unwrap_or(0);
    let shown = hover(using, &uri, 2, column, U16).expect("hover across the project");
    shows(
        &shown,
        &[
            "**Guarantees**",
            "- `p` must be from 0 to 100.",
            "Only the `bounded` type discipline this file selects checks it",
        ],
    );
    Ok(())
}

/// `@requires` and `@ensures` lines on an effect operation hover with what
/// they promise and what checks them, in plain words (#604).
#[test]
fn effect_contract_lines_hover_with_their_promise() {
    let src = "// osprey: types=bounded\n\nnamespace demo\n\neffect Ledger\n    // @requires amount in 0..100\n    // @ensures result in 0..10\n    withdraw : int -> int\n";
    let requires = hover(src, "file:///l.ospml", 5, 9, U16).expect("a requires hover");
    shows(
        &requires,
        &[
            "**Guarantee**",
            "`amount` must be from 0 to 100.",
            "Only the `bounded` type discipline this file selects checks it",
        ],
    );
    let ensures = hover(src, "file:///l.ospml", 6, 20, U16).expect("an ensures hover");
    shows(
        &ensures,
        &[
            "**Guarantee**",
            "The result must be from 0 to 10.",
            "Only the `bounded` type discipline this file selects checks it",
        ],
    );
    let unchecked = src.replace("// osprey: types=bounded\n", "");
    let plain = hover(&unchecked, "file:///l.ospml", 4, 9, U16).expect("a requires hover");
    shows(&plain, &["nothing checks this guarantee"]);
    let bad = hover(
        "effect E\n    // @ENSURES total in 0..10\n    op : int -> int\n",
        "file:///e.ospml",
        1,
        10,
        U16,
    )
    .expect("a bad ensures hover");
    shows(&bad, &["This guarantee cannot be read."]);
}

/// An effect operation's own hover lists its `@requires` and `@ensures`
/// guarantees, with what checks each (#604).
#[test]
fn an_effect_operation_hover_lists_its_contracts() {
    let src = "// osprey: types=bounded\n\nnamespace demo\n\neffect Ledger\n    // @requires amount in 0..100\n    // @ensures result in 0..10\n    withdraw : int -> int\n\nspend n = perform Ledger.withdraw n\n";
    for (line, needle) in [(7, "withdraw"), (9, "withdraw")] {
        let text = src.lines().nth(line).expect("line");
        let column = u32::try_from(text.find(needle).expect("needle")).expect("column");
        let answer = hover(
            src,
            "file:///l.ospml",
            u32::try_from(line).expect("line"),
            column,
            U16,
        )
        .expect("an operation hover");
        shows(
            &answer,
            &[
                "withdraw",
                "**Guarantees**",
                "- `amount` must be from 0 to 100.",
                "- The result must be from 0 to 10.",
                "Only the `bounded` type discipline this file selects checks it",
                "Only the `bounded` type discipline this file selects checks it",
            ],
        );
    }
}

/// Signature help for a call shows the callee's guarantees beside its effect
/// requirements, in the same words as hover (#604).
#[test]
fn signature_help_shows_the_callees_guarantees() {
    let src = "// osprey: types=bounded\n\nnamespace demo\n\nmodule Percent\n    // @bound p in 0..100\n    export scale (p, total) = intDiv (total * p, 100)\n\n    export half total = scale (50, total)\n";
    let line = src.lines().nth(8).expect("call line");
    let column = u32::try_from(line.find("(50").expect("call") + 1).expect("column");
    let sig = crate::test_support::signature_help(src, "file:///p.ospml", 8, column, U16)
        .expect("signature help");
    let documentation = sig.documentation.unwrap_or_default();
    shows(
        &documentation,
        &[
            "**Guarantees**",
            "- `p` must be from 0 to 100.",
            "Only the `bounded` type discipline this file selects checks it",
        ],
    );
}

/// A completion item for a function shows its guarantees (#604).
#[test]
fn a_completion_item_shows_the_functions_guarantees() {
    let src = "// osprey: types=bounded\n\nnamespace demo\n\nmodule Percent\n    // @bound p in 0..100\n    export scale (p, total) = intDiv (total * p, 100)\n\n    export half total = sc\n";
    let items = crate::test_support::completion(src, "file:///p.ospml", 8, 26, U16);
    let scale = items
        .iter()
        .find(|item| item.label.ends_with("scale"))
        .expect("a scale item");
    shows(
        scale.documentation.as_deref().unwrap_or_default(),
        &["**Guarantees**", "- `p` must be from 0 to 100."],
    );
    let half = items
        .iter()
        .find(|item| item.label.ends_with("half"))
        .expect("a half item");
    assert!(
        !half
            .documentation
            .as_deref()
            .unwrap_or_default()
            .contains("Guarantees"),
        "{half:?}"
    );
}
