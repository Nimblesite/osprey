//! [TYPE-BINDING-MUT]: every use of one `mut` shares one type (#620, #621).

use crate::testutil::{accepts, typecheck};
use osprey_syntax::Flavor;

/// `source` is refused, and only for the two types its one `mut` is used at.
fn one_type_only(flavor: Flavor, source: &str) {
    let errors = typecheck(flavor, source);
    assert!(!errors.is_empty(), "accepted:\n{source}");
    for error in &errors {
        let message = &error.message;
        let both = message.contains("`int`") && message.contains("`string`");
        assert!(both, "{message}\n{source}");
    }
}

/// `empty` filled with `stored`s by a handler arm and then read by `read`.
fn native(empty: &str, fill: &str, stored: &str, read: &str) -> String {
    format!(
        "effect Log {{ add: fn({stored}) -> int }}\n\
         fn intAt(xs: List<int>) -> int = listGet(xs, 0) ?: -1\n\
         fn textAt(xs: List<string>) -> string = listGet(xs, 0) ?: \"-\"\n\
         fn run(item: {stored}) -> string = {{\n\
             mut xs = {empty}\n\
             handle Log {{ add line => {{\n xs = {fill}\n 0\n}} }}\n\
             let n = perform Log.add(item)\n\
             \"${{n}} ${{{read}}}\"\n\
         }}\n"
    )
}

fn ml(empty: &str, read: &str) -> String {
    format!(
        "effect Log\n    add : string => int\n\n\
         intAt : List int -> int\n\
         intAt xs = listGet (xs, 0) ?: 0\n\n\
         run () =\n    mut xs = {empty}\n    handle Log\n        add line =>\n            \
         xs := listAppend (xs, line)\n            0\n    n = perform Log.add \"a\"\n    {read}\n"
    )
}

#[test]
fn a_mut_filled_at_one_type_is_never_read_at_another() {
    for (empty, fill, stored, read) in [
        ("List()", "listAppend(xs, line)", "string", "intAt(xs)"),
        ("[]", "listAppend(xs, line)", "string", "intAt(xs)"),
        ("List()", "listPrepend(xs, line)", "int", "textAt(xs)"),
        ("[]", "[line]", "int", "textAt(xs)"),
        (
            "Map()",
            "mapSet(xs, \"k\", line)",
            "string",
            "satAdd(1, mapGet(xs, \"k\") ?: 0)",
        ),
    ] {
        let source = native(empty, fill, stored, read);
        one_type_only(Flavor::Default, &source);
    }
    for empty in ["List ()", "[]"] {
        let source = ml(empty, "intAt xs");
        one_type_only(Flavor::Ml, &source);
    }
}

#[test]
fn a_file_scope_mut_shares_one_type_across_functions() {
    let shared = |read: &str| {
        format!(
            "effect Log {{ add: fn(string) -> int }}\n\
             mut xs = List()\n\
             fn fill() -> int = {{\n\
                 handle Log {{ add line => {{\n xs = listAppend(xs, line)\n 0\n}} }}\n\
                 perform Log.add(\"a\")\n\
             }}\n\
             fn intAt(ys: List<int>) -> int = listGet(ys, 0) ?: -1\n\
             let filled = fill()\n\
             print(\"${{filled}} ${{{read}}}\")\n"
        )
    };
    let wrong = shared("intAt(xs)");
    one_type_only(Flavor::Default, &wrong);
    accepts(Flavor::Default, shared("listGet(xs, 0) ?: \"-\""));
}

#[test]
fn a_mut_used_at_one_type_needs_no_annotation() {
    for (empty, fill, stored, read) in [
        ("List()", "listAppend(xs, line)", "string", "textAt(xs)"),
        ("[]", "listAppend(xs, line)", "int", "intAt(xs)"),
        (
            "Map()",
            "mapSet(xs, \"k\", line)",
            "string",
            "mapGet(xs, \"k\") ?: \"-\"",
        ),
    ] {
        accepts(Flavor::Default, native(empty, fill, stored, read));
    }
    accepts(Flavor::Ml, ml("[]", "listGet (xs, 0) ?: \"-\""));
}

#[test]
fn an_immutable_empty_list_still_serves_every_type() {
    accepts(
        Flavor::Default,
        "let none = List()\nlet ints = listAppend(none, 1)\nlet texts = listAppend(none, \"a\")\n\
         print(\"${length(ints)} ${length(texts)}\")\n",
    );
}
