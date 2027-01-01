//! Default-flavor parser tests.
#![expect(
    clippy::indexing_slicing,
    reason = "test assertions: an out-of-bounds index is a test failure, not a production panic"
)]

use crate::parse_program;
use crate::test_support::one_stmt;
use osprey_ast::{Expr, Pattern, Stmt};

#[test]
fn lowers_doc_comments_on_let_and_function() {
    // A `///` block above a binding is captured as its `doc`, stripped of the
    // markers, and the recorded position stays on the declaration keyword/name
    // (line 3 here), not the comment lines. Implements [LSP-HOVER-DOCS]
    match one_stmt(
        "/// The retry budget.\n/// Bounded above by `maxRetries`.\nlet retries: int = 3\n",
    ) {
        Stmt::Let {
            name,
            doc,
            position,
            ..
        } => {
            assert_eq!(name, "retries");
            // The multi-line doc is one paragraph → the whole summary.
            let d = doc.as_ref().expect("doc present");
            assert_eq!(
                d.summary,
                "The retry budget. Bounded above by `maxRetries`."
            );
            assert_eq!(position.map(|p| p.line), Some(3));
        }
        s => panic!("expected let, got {s:?}"),
    }
    match one_stmt("/// Adds two ints.\nfn add(a: int, b: int) -> int = a + b\n") {
        Stmt::Function { doc, position, .. } => {
            assert_eq!(
                doc.as_ref().map(|d| d.summary.clone()).as_deref(),
                Some("Adds two ints.")
            );
            assert_eq!(position.map(|p| p.line), Some(2));
        }
        s => panic!("expected function, got {s:?}"),
    }
    // An undocumented binding carries no doc.
    match one_stmt("let x = 1\n") {
        Stmt::Let { doc, .. } => assert_eq!(doc, None),
        s => panic!("expected let, got {s:?}"),
    }
}

#[test]
fn lowers_let() {
    match one_stmt("let x = 42\n") {
        Stmt::Let {
            name,
            value,
            mutable,
            ..
        } => {
            assert_eq!(name, "x");
            assert!(!mutable);
            assert_eq!(value, Expr::Integer(42));
        }
        s => panic!("expected let, got {s:?}"),
    }
}

#[test]
fn lowers_function_with_binary_body() {
    match one_stmt("fn add(a: int, b: int) -> int = a + b\n") {
        Stmt::Function {
            name,
            parameters,
            return_type,
            body,
            ..
        } => {
            assert_eq!(name, "add");
            assert_eq!(parameters.len(), 2);
            assert_eq!(parameters[0].name, "a");
            assert_eq!(return_type.unwrap().name, "int");
            match body {
                Expr::Binary { op, .. } => assert_eq!(op, "+"),
                b => panic!("expected binary, got {b:?}"),
            }
        }
        s => panic!("expected function, got {s:?}"),
    }
}

#[test]
fn lowers_union_type() {
    match one_stmt("type Color = Red | Green | Blue\n") {
        Stmt::Type { name, variants, .. } => {
            assert_eq!(name, "Color");
            assert_eq!(variants.len(), 3);
            assert_eq!(variants[2].name, "Blue");
        }
        s => panic!("expected type, got {s:?}"),
    }
}

#[test]
fn lowers_extern_with_ptr() {
    match one_stmt("extern fn sqlite3_open(filename: string, ppDb: Ptr) -> int\n") {
        Stmt::Extern {
            name,
            parameters,
            return_type,
            ..
        } => {
            assert_eq!(name, "sqlite3_open");
            assert_eq!(parameters.len(), 2);
            assert_eq!(parameters[1].ty.name, "Ptr");
            assert_eq!(return_type.unwrap().name, "int");
        }
        s => panic!("expected extern, got {s:?}"),
    }
}

#[test]
fn lowers_match() {
    match one_stmt("let r = match x {\n  Ok { value } => value\n  _ => 0\n}\n") {
        Stmt::Let {
            value: Expr::Match { arms, .. },
            ..
        } => {
            assert_eq!(arms.len(), 2);
            assert!(matches!(arms[1].pattern, Pattern::Wildcard));
        }
        s => panic!("expected let-match, got {s:?}"),
    }
}

#[test]
fn lowers_effect_and_perform() {
    let parsed = parse_program(
        "effect Log { info: fn(string) -> Unit }\nfn go() = perform Log.info(msg: \"hi\")\n",
    );
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert!(matches!(parsed.program.statements[0], Stmt::Effect { .. }));
}

#[test]
fn reports_syntax_error() {
    let parsed = parse_program("fn (= \n");
    assert_ne!(parsed.errors, Vec::<crate::SyntaxError>::new());
}

#[test]
fn reports_missing_node_error() {
    // An arm with no body forces tree-sitter to insert a MISSING
    // identifier; collect_errors reports it via the is_missing format branch.
    let parsed = parse_program("fn f() = match v { 1 => }\n");
    assert!(
        parsed.errors.iter().any(|e| e
            .message
            .ends_with(" is missing here. Add it, or check the code just before it.")),
        "expected a missing-node error, got {:?}",
        parsed.errors
    );
    // The error carries a 1-based line.
    assert!(parsed.errors[0].position.line >= 1);
}

#[test]
fn rejects_out_of_range_integer_literals_without_substituting_zero() {
    let too_large = parse_program("let n = 9223372036854775808\n");
    assert!(too_large
        .errors
        .iter()
        .any(|e| e.message.contains("does not fit in a 64-bit `int`")));

    let minimum = parse_program("let n = -9223372036854775808\n");
    assert!(minimum.errors.is_empty(), "errors: {:?}", minimum.errors);
    assert!(matches!(
        minimum.program.statements.first(),
        Some(Stmt::Let {
            value: Expr::Integer(i64::MIN),
            ..
        })
    ));
}

/// SECOND ROOT. A block is `'{' repeat(statement) optional(expression) '}'`
/// (`src/toolchain/tree-sitter-osprey/grammar.js`), and that trailing `optional`
/// expression will ABSORB an orphan left behind when a juxtaposed
/// application is split.
///
/// `let r = double 5` inside a block does not parse as a call — Default has
/// no application production — so it becomes `let r = double` with the
/// block's TAIL set to `5`. The block's value is therefore the ARGUMENT the
/// author wrote, and `go()` returns 5 where the source says 10.
///
/// This is a distinct root from the discard guard in
/// `osprey-types::check::infer_block_stmt`, and it is why fixing that guard
/// alone is not enough: here NOTHING is discarded. Exactly one statement
/// survives (`let r = double`), the tail is well-typed, the return type
/// matches, and the program type-checks with zero errors. No discard rule,
/// however general, can reach a value that is being RETURNED.
///
/// Each source below is a whole program that must be REJECTED.
const BLOCK_TAIL_ABSORBS_JUXTAPOSED_ARGUMENT: &[(&str, &str)] = &[
    (
        "integer argument",
        "fn double(x) = x * 2\n\
         fn go() -> int = {\n\
           let r = double 5\n\
         }\n",
    ),
    (
        "string argument",
        "fn greet(s) = s\n\
         fn go() -> string = {\n\
           let r = greet \"hi\"\n\
         }\n",
    ),
    (
        "identifier argument",
        "fn double(x) = x * 2\n\
         fn go(n) -> int = {\n\
           let r = double n\n\
         }\n",
    ),
    (
        "two arguments, the last absorbed",
        "fn add(a, b) = a + b\n\
         fn go() -> int = {\n\
           let r = add 2 3\n\
         }\n",
    ),
    (
        "nested block tail",
        "fn double(x) = x * 2\n\
         fn go() -> int = {\n\
           let inner = {\n\
             let r = double 5\n\
           }\n\
           inner\n\
         }\n",
    ),
    (
        "lambda body block tail",
        "fn double(x) = x * 2\n\
         fn go() -> int = {\n\
           let f = |n| => {\n\
             let r = double n\n\
           }\n\
           f(1)\n\
         }\n",
    ),
];

#[test]
fn a_block_tail_does_not_absorb_a_juxtaposed_argument() {
    for (label, src) in BLOCK_TAIL_ABSORBS_JUXTAPOSED_ARGUMENT {
        let parsed = parse_program(src);
        assert!(
            !parsed.errors.is_empty(),
            "a block tail absorbing a juxtaposed {label} must be rejected; \
             parsed clean into {:?} for:\n{src}",
            parsed.program.statements
        );
    }
}

#[test]
fn a_juxtaposed_argument_never_becomes_the_blocks_value() {
    // The shape assertion, stated positively so it cannot be satisfied by
    // an unrelated parse error: whatever `let r = double 5` means, the
    // block's VALUE must never be the literal `5` the author wrote as the
    // argument. Today it is exactly that, which is how `go()` returns 5.
    let parsed = parse_program(
        "fn double(x) = x * 2\n\
         fn go() -> int = {\n\
           let r = double 5\n\
         }\n",
    );
    let Some(Stmt::Function { body, .. }) = parsed.program.statements.get(1) else {
        panic!(
            "expected a second function statement, got {:?}",
            parsed.program.statements
        );
    };
    if let Expr::Block { value, .. } = body {
        assert_ne!(
            value.as_deref(),
            Some(&Expr::Integer(5)),
            "the block's value is the argument `5`, so `go()` returns the \
             ARGUMENT instead of applying `double` to it"
        );
    }
}

/// [ARITH-CHECKED] [ERR-MODEL-GAPS-FINALLY] `try` binds above `?:` and below
/// every other binary operator, desugars to the sealed `Arith` handler with no
/// AST node, and `try { body } finally { cleanup }` in Default matches ML
/// indented `try` / `finally` while keeping neighboring forms distinct.
#[test]
fn try_precedence_finally_and_attempt_diagnostics() {
    use crate::{parse_program_with_flavor, Flavor};
    let strip_pos = |expr: &Expr| -> (bool, bool) {
        match expr {
            Expr::Handler {
                stage,
                effect,
                arms,
                return_clause,
                finally,
                ..
            } => (
                osprey_ast::is_sealed_arith_try(*stage, effect, arms, return_clause.as_deref()),
                finally.is_some(),
            ),
            _ => (false, false),
        }
    };
    let fn_body = |src: &str, flavor: Flavor| -> Expr {
        let parsed = parse_program_with_flavor(src, flavor);
        assert!(parsed.errors.is_empty(), "{src}: {:?}", parsed.errors);
        match parsed.program.statements.into_iter().next() {
            Some(Stmt::Function { body, .. }) => body,
            other => panic!("expected function in {src}, got {other:?}"),
        }
    };
    // Precedence: `try a + b == c ?: false` parses as `(try ((a + b) == c)) ?: false`.
    for (flavor, src) in [
        (Flavor::Default, "fn f(a, b, c) = try a + b == c ?: false\n"),
        (Flavor::Ml, "f (a, b, c) = try a + b == c ?: false\n"),
    ] {
        let Expr::Match { value, .. } = fn_body(src, flavor) else {
            panic!("expected ?: match around try in {src}");
        };
        assert_eq!(strip_pos(&value), (true, false), "{src}");
        if let Expr::Handler { body, .. } = *value {
            assert!(
                matches!(*body, Expr::Binary { ref op, .. } if op == "=="),
                "{src}: {body:?}"
            );
        }
    }
    // `try { body } finally { cleanup }` (Default) and indented `try` / `finally` (ML)
    // plus neighboring forms (`?:`, `match`, plain `try` followed by next stmt).
    let def_tf = fn_body(
        "fn f(a, b) = try { a + b } finally { print(\"c\") }\n",
        Flavor::Default,
    );
    let ml_tf = fn_body(
        "f (a, b) =\n  try\n    a + b\n  finally\n    print \"c\"\n",
        Flavor::Ml,
    );
    assert_eq!(strip_pos(&def_tf), (true, true));
    assert_eq!(strip_pos(&ml_tf), (true, true));
    for (flavor, src) in [
        (Flavor::Default, "fn f(a) = try { a + 1 } finally { print(\"c\") } ?: 0\n"),
        (Flavor::Default, "fn f(a) = match try { a + 1 } finally { print(\"c\") } { Success { value } => value  Error { message: _ } => 0 }\n"),
        (Flavor::Default, "fn f(a) = {\n  let r = try { a + 1 }\n  let y = 2\n  r\n}\n"),
        (Flavor::Ml, "f a =\n  r = try a + 1\n  finally = 2\n  r\n"),
    ] {
        let parsed = parse_program_with_flavor(src, flavor);
        assert!(parsed.errors.is_empty(), "{src}: {:?}", parsed.errors);
    }
    // Python & TypeScript `attempt(...)` uniform issue+remedy diagnostics.
    for (flavor, bad_src) in [
        (Flavor::Python, "def main():\n    return attempt()\n"),
        (
            Flavor::Python,
            "def main():\n    return attempt(lambda: 1, lambda: 2)\n",
        ),
        (
            Flavor::TypeScript,
            "function main() { return attempt(); }\n",
        ),
        (
            Flavor::TypeScript,
            "function main() { return attempt(() => 1, () => 2); }\n",
        ),
    ] {
        let parsed = parse_program_with_flavor(bad_src, flavor);
        assert!(
            parsed
                .errors
                .iter()
                .any(|e| e.message == crate::desugar::ATTEMPT_ARITY_MESSAGE),
            "{bad_src}: {:?}",
            parsed.errors
        );
    }
}

/// [PATTERN-LITERAL-SIGN] The sign belongs to the next
/// pattern even when the previous body could continue as arithmetic.
#[test]
fn signed_patterns_after_an_expression_keep_their_sign() {
    for (literal, expected) in [
        ("-1", Expr::Integer(-1)),
        ("+1", Expr::Integer(1)),
        ("-9223372036854775808", Expr::Integer(i64::MIN)),
        ("+9223372036854775807", Expr::Integer(i64::MAX)),
        ("-1.5", Expr::Float(-1.5)),
        ("+1.5", Expr::Float(1.5)),
    ] {
        assert_second_arm(literal, &Pattern::Literal(Box::new(expected)));
    }
}

fn assert_second_arm(literal: &str, pattern: &Pattern) {
    for gap in [" ", "\n", "\r\n\t", " // next arm\n"] {
        let src = format!("let r = match x {{ 0 => 5{gap}{literal} => 7 _ => 9 }}\n");
        let arms = match_arms(&src);
        assert_eq!(arms.len(), 3, "{src}");
        assert_arm_value(&arms[0].body, 5);
        assert_eq!(&arms[1].pattern, pattern, "{src}");
        assert_arm_value(&arms[1].body, 7);
    }
}

fn assert_arm_value(body: &Expr, expected: i64) {
    let Expr::Block {
        statements, value, ..
    } = body
    else {
        panic!("expected positioned arm")
    };
    assert_eq!(statements.as_slice(), []);
    assert_eq!(value.as_deref(), Some(&Expr::Integer(expected)));
}

fn match_arms(src: &str) -> Vec<osprey_ast::MatchArm> {
    let Stmt::Let {
        value: Expr::Match { arms, .. },
        ..
    } = one_stmt(src)
    else {
        panic!("expected a match in {src}");
    };
    arms
}

/// [PATTERN-OR-SYNTAX] A lone bar separates patterns. A pipe or a
/// comparison after the number must leave ordinary arithmetic intact.
#[test]
fn signed_arms_preserve_multiline_arithmetic() {
    for sign in ["+", "-"] {
        for tail in ["", " * 2", " == 4", " |> f", " 2 => 3"] {
            let src = format!("let r = match x {{ 0 => 5\n{sign}1{tail} _ => 0 }}\n");
            let inline = src.replace('\n', " ");
            let canonical = |text: &str| {
                let parsed = parse_program(text);
                assert!(parsed.errors.is_empty(), "{text}: {:?}", parsed.errors);
                osprey_ast::canonical::without_positions(&parsed.program)
            };
            assert_eq!(canonical(&src), canonical(&inline), "{src}");
        }
    }
}

/// [PATTERN-OR-SYNTAX] Keep the entire alternative in one arm.
#[test]
fn signed_alternatives_and_consecutive_signed_arms() {
    let arms = match_arms("let r = match x { 0 => 5 -1 | +1 => 7 -2 => 8 _ => 9 }\n");
    assert_eq!(arms.len(), 4);
    assert!(matches!(&arms[1].pattern, Pattern::Or(xs) if xs.len() == 2));
}

/// [PATTERN-LITERAL-SIGN] Extras cannot replace the magnitude with a wildcard.
#[test]
fn signed_patterns_keep_comments_out_of_the_literal() {
    for spelling in ["- // sign\n1", "- 1 // arrow\n", "-\t1", "-1"] {
        let arms = match_arms(&format!(
            "let r = match x {{ 0 => f(2) {spelling} => 7 _ => 9 }}\n"
        ));
        assert_eq!(arms.len(), 3);
        assert_eq!(
            arms[1].pattern,
            Pattern::Literal(Box::new(Expr::Integer(-1)))
        );
    }
}

/// [PATTERN-LITERAL-SIGN] A sign cannot hide an out-of-range magnitude.
#[test]
fn signed_pattern_errors_still_point_at_the_magnitude() {
    for (sign, digits) in [("-", "9223372036854775809"), ("+", "9223372036854775808")] {
        let src = format!("fn choose(n) = match n {{ 0 => 10 {sign}{digits} => 20 _ => 30 }}\n");
        let errors = parse_program(&src).errors;
        assert_eq!(errors.len(), 1, "{src}: {errors:?}");
        let at = &errors[0].position;
        assert_eq!((at.line, at.column), (1, 34));
        assert_eq!(errors[0].message, crate::int_out_of_range(digits));
    }
}
