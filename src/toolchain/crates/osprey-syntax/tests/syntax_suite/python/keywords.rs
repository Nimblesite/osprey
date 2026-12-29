//! Keyword arguments run as they are written and bind by name.
//! Implements [FLAVOR-PYTHON-FUNCTIONS].
use super::{parsed, rejects_containing, same_ast};

/// [FLAVOR-PYTHON-FUNCTIONS] A lambda's keywords go to the parameters they name.
#[test]
fn python_binds_keywords_of_a_lambda_by_name() {
    for (call, by_place) in [
        ("f(b=1, a=2)", "f(2, 1)"),
        ("f(a=1, b=2)", "f(1, 2)"),
        ("f(1, b=2)", "f(1, 2)"),
    ] {
        let [named, placed] = [call, by_place].map(|call| {
            let program = format!("def go() -> None:\n    f = lambda a, b: a\n    print({call})\n");
            parsed(&program).program
        });
        same_ast(&named, &placed);
    }
}

/// [CALL-ARGUMENTS] The value of a function doesn't carry the names of its
/// parameters, so they are put in place where the file says what they are.
#[test]
fn python_binds_keywords_through_a_second_name() {
    for bound in ["g = f", "h = f\ng = h"] {
        let [named, placed] = ["g(b=1, a=2)", "g(2, 1)"].map(|call| {
            let program = format!("def f(a, b) -> int:\n    return a\n{bound}\nprint({call})\n");
            parsed(&program).program
        });
        same_ast(&named, &placed);
    }
    let builtin = format!("{:?}", parsed("g = take\nprint(g(n=1, s=x))\n").program);
    assert!(builtin.contains("NamedArgument { name: \"n\""), "{builtin}");
}

/// Calls of the lambda `f(a, b)` that name a wrong set of its parameters.
const WRONG_NAMES: [(&str, &str); 4] = [
    ("f(b=1, c=2)", "`f` has no parameter `c`"),
    ("f(b=1)", "passes no `a` to `f`"),
    ("f(1, a=2)", "passes `a` to `f` twice"),
    (
        "f(1, 2, z=3)",
        "`f` has no parameter `z`. Its parameters are `a`, `b`.",
    ),
];

/// Calls where nothing says what the parameters are called.
const NO_NAMES: [(&str, &str); 4] = [
    (
        "from shapes import area\nf = area\nprint(f(w=1, h=2))\n",
        "`f` is a function value",
    ),
    (
        "def go(f) -> str:\n    return f(b=1, a=2)\n",
        "`f` is a function value",
    ),
    (
        "f = lambda a: a\nf = lambda b: b\nprint(f(b=1))\n",
        "`f` is a function value",
    ),
    ("print(make()(b=1))\n", "`make()` is a function value"),
];

/// [FLAVOR-PYTHON-FUNCTIONS] Where nothing says what a function value's
/// parameters are called, a keyword is refused: Osprey would pass it by place (#913).
#[test]
fn python_refuses_keywords_that_name_no_parameter() {
    for (call, message) in WRONG_NAMES {
        let source = format!("def go() -> None:\n    f = lambda a, b: a\n    print({call})\n");
        rejects_containing(message, &[&source]);
    }
    for (source, message) in NO_NAMES {
        rejects_containing(message, &[source]);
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
