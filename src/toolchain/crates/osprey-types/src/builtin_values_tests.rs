//! [BUILTIN-VALUES], claim by claim, as the program each spelling means.
use super::elaborate;
use osprey_ast::Program;
use std::borrow::Cow;

fn program(source: &str) -> Program {
    let parsed = osprey_syntax::parse_program(source);
    assert!(parsed.errors.is_empty(), "{source}: {:?}", parsed.errors);
    parsed.program
}

/// `written` means what `meant` spells out.
fn assert_means(written: &str, meant: &str) {
    let written = program(written);
    let elaborated = elaborate(Cow::Borrowed(&written));
    assert_eq!(
        osprey_ast::canonical::without_positions(&elaborated),
        osprey_ast::canonical::without_positions(&program(meant)),
        "{written:?}"
    );
}

fn assert_unchanged(source: &str) {
    assert_means(source, source);
}

#[test]
fn a_builtin_in_any_value_position_is_a_function_that_forwards_to_it() {
    assert_means(
        "let fs = [trim, take]\n",
        "let fs = [|value0| => trim(value0), |value0, value1| => take(value0, value1)]\n",
    );
    assert_means(
        "fn twice(f) = f(1)\ntwice(print)\n",
        "fn twice(f) = f(1)\ntwice(|value0| => print(value0))\n",
    );
    assert_means("fn pick() = input\n", "fn pick() = || => input()\n");
    // A list element is not a callback parameter, even in a builtin's call.
    assert_means(
        "listAppend(fs, trim)\n",
        "listAppend(fs, |value0| => trim(value0))\n",
    );
}

#[test]
fn a_plain_second_name_stands_for_the_builtin() {
    assert_means(
        "let say = print\nlet again = say\nfn f() = again(1)\nmapList(xs, say)\n",
        "let say = |value0| => print(value0)\nlet again = |value0| => print(value0)\n\
         fn f() = print(1)\nmapList(xs, print)\n",
    );
    // A name for a C callback registrar leaves nothing to check but its uses.
    assert_means(
        "let run = spawnProcess\nrun(a, f)\n",
        "spawnProcess(a, f)\n",
    );
    assert_means(
        "fn f() {\n    let all = checkAll\n    all(a, [b])\n}\n",
        "fn f() {\n    checkAll(a, [b])\n}\n",
    );
    // One that a use cannot stand for keeps its forwarder.
    assert_means(
        "let run = spawnProcess\nfn f(spawnProcess) = run(a, spawnProcess)\n",
        "let run = |value0, value1| => spawnProcess(value0, value1)\nfn f(spawnProcess) = run(a, spawnProcess)\n",
    );
    // Reassigned or annotated, it is a value of its own.
    assert_means(
        "mut say = print\nsay(1)\n",
        "mut say = |value0| => print(value0)\nsay(1)\n",
    );
    assert_means(
        "let cut: (string) -> string = trim\ncut(a)\n",
        "let cut: (string) -> string = |value0| => trim(value0)\ncut(a)\n",
    );
}

#[test]
fn a_binding_of_a_builtins_name_hides_it_where_it_is_in_scope() {
    for source in [
        "fn trim(text) = text\nlet cut = trim\ncut(1)\n",
        "let cut = trim\nfn trim(text) = text\n",
        "extern fn trim(text: string) -> string\nlet cut = trim\n",
        "fn f(trim) = [trim]\n",
        "let f = |trim| => [trim]\n",
        "fn f(x) = match x { Some { trim } => [trim] _ => [] }\n",
        "fn f() {\n    let trim = 1\n    [trim]\n}\n",
        "print(1)\nxs |> forEach(print)\nmapList(xs, trim)\n",
    ] {
        assert_unchanged(source);
    }
    // The name ends with its scope, and a second name never reaches past a
    // binding of the builtin's own.
    assert_means(
        "fn f(trim) = [trim]\nfn g() = [trim]\n",
        "fn f(trim) = [trim]\nfn g() = [|value0| => trim(value0)]\n",
    );
    assert_means(
        "let cut = trim\nfn f(trim) = cut(trim)\n",
        "let cut = |value0| => trim(value0)\nfn f(trim) = cut(trim)\n",
    );
}

#[test]
fn a_program_without_a_builtin_value_is_not_copied() {
    let plain = program("let n = length(\"a\")\nprint(n)\n");
    assert!(matches!(elaborate(Cow::Borrowed(&plain)), Cow::Borrowed(_)));
}
