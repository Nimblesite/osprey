//! Keyword arguments run as they are written and bind by name.
//! Implements [FLAVOR-PYTHON-FUNCTIONS].
use super::{parsed, rejects_containing, same_ast};

/// [FLAVOR-PYTHON-FUNCTIONS] A lambda's keywords go to the parameters they name.
/// Where nothing says what a function value's parameters are called, a keyword
/// is refused: Osprey would pass it by place (#913).
#[test]
fn python_binds_keywords_of_a_lambda_by_name_or_refuses_them() {
    for (call, by_place) in [
        ("f(b=1, a=2)", "f(2, 1)"),
        ("f(a=1, b=2)", "f(1, 2)"),
        ("f(1, b=2)", "f(1, 2)"),
    ] {
        let program =
            |call: &str| format!("def go() -> None:\n    f = lambda a, b: a\n    print({call})\n");
        same_ast(
            &parsed(&program(call)).program,
            &parsed(&program(by_place)).program,
        );
    }
    let local = "def go() -> None:\n    f = lambda a, b: a\n    print(";
    for (source, message) in [
        (format!("{local}f(b=1, c=2))\n"), "passes no `a` to `f`"),
        (format!("{local}f(1, a=2))\n"), "passes `a` to `f` twice"),
        (
            format!("{local}f(1, 2, z=3))\n"),
            "`f` has no parameter `z`. Its parameters are `a`, `b`.",
        ),
        (
            "def go(f) -> str:\n    return f(b=1, a=2)\n".to_owned(),
            "`f` is a function value",
        ),
        (
            "f = lambda a: a\nf = lambda b: b\nprint(f(b=1))\n".to_owned(),
            "`f` is a function value",
        ),
        (
            "print(make()(b=1))\n".to_owned(),
            "`make()` is a function value",
        ),
    ] {
        rejects_containing(message, &[&source]);
    }
}

/// [FLAVOR-PYTHON-FUNCTIONS] Only calls written out of the parameters' order are
/// bound first, and what calls nothing stays where it is.
#[test]
fn python_binds_only_the_keywords_that_would_run_out_of_order() {
    let program = |call: &str| format!("def f(a, b, c) -> int:\n    return a\nprint({call})\n");
    let bound = |call: &str| {
        format!("{:?}", parsed(&program(call)))
            .matches("Let")
            .count()
    };
    for (call, lets) in [
        ("f(a=g(1), b=g(2), c=g(3))", 0),
        ("f(g(1), b=g(2), c=g(3))", 0),
        ("f(c=1, b=2, a=3)", 0),
        ("f(c=g(1), b=2, a=3)", 0),
        ("f(c=g(1), b=lambda: g(2), a=3)", 0),
        ("f(c=g(1), b=2, a=g(3))", 1),
        ("f(g(1), c=g(2), b=g(3))", 2),
    ] {
        assert_eq!(bound(call), lets, "{call}");
    }
}
