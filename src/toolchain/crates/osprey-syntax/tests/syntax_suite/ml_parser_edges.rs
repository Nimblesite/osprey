//! Integration coverage for the ML parser's edge and recovery paths: the
//! declaration forms that carry their own delimiter diagnostics (`extern`,
//! `effect`, signatures, effect rows), the literal/postfix expression forms,
//! and every pattern spelling plus the two shapes the flavor deliberately
//! refuses (malformed labelled constructor patterns, clause heads on a lambda).
//!
//! Each malformed case asserts the *message*, not just that something failed,
//! so a recovery path that silently swallows the token is still caught.
#![expect(
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test assertions: a failed match or out-of-bounds index is a test failure, not a production panic"
)]

use osprey_ast::{Expr, Stmt};
use osprey_syntax::{parse_program_with_flavor, Flavor};

/// Parse ML source, asserting a clean parse, and return the statements.
fn ml_ok(src: &str) -> Vec<Stmt> {
    let parsed = parse_program_with_flavor(src, Flavor::Ml);
    assert!(
        parsed.errors.is_empty(),
        "unexpected ml errors: {parsed:#?}"
    );
    parsed.program.statements
}

/// The concatenated diagnostics of a source that must be rejected.
fn ml_errors(src: &str) -> String {
    let parsed = parse_program_with_flavor(src, Flavor::Ml);
    assert!(
        !parsed.errors.is_empty(),
        "expected errors but got none: {:#?}",
        parsed.program
    );
    parsed
        .errors
        .iter()
        .map(|e| e.message.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Assert every listed diagnostic fragment appears among `src`'s errors.
fn rejects(src: &str, expected: &[&str]) {
    let errors = ml_errors(src);
    for fragment in expected {
        assert!(
            errors.contains(fragment),
            "missing {fragment:?} in {errors}"
        );
    }
}

/// The value bound by the single top-level binding in `src`.
fn value(src: &str) -> Expr {
    match ml_ok(src).into_iter().next() {
        Some(Stmt::Let { value, .. } | Stmt::Expr { value, .. }) => value,
        other => panic!("expected a bound value, got {other:?}"),
    }
}

// ─── declaration delimiters ─────────────────────────────────────────────────

#[test]
fn extern_declarations_report_their_missing_delimiters() {
    // A well-formed declaration first, so the diagnostics below are about the
    // delimiter and not about `extern` being unsupported.
    assert_eq!(
        ml_ok("extern puts (s : string) -> int\n").len(),
        1,
        "a well-formed extern must parse"
    );
    assert_eq!(
        ml_ok("extern memset (p : Ptr, value : int32, count : int) -> Ptr\n").len(),
        1,
        "a comma-separated multi-param extern must parse"
    );
    rejects(
        "extern puts (s string) -> int\n",
        &["A `:` is missing in this extern parameter."],
    );
    rejects(
        "extern puts (s : string -> int\n",
        &["A `)` is missing. Add it, or check the code just before it."],
    );
    rejects(
        "extern memset (p : Ptr, value int32, count : int) -> Ptr\n",
        &["A `:` is missing in this extern parameter."],
    );
    rejects(
        "extern memset (p : Ptr, value : int32 -> Ptr\n",
        &["A `)` is missing. Add it, or check the code just before it."],
    );
    rejects(
        "extern memset (p : Ptr value : int32) -> Ptr\n",
        &["A `)` is missing. Add it, or check the code just before it."],
    );
    assert_eq!(
        ml_ok("extern memset (p : Ptr, value : int32,) -> Ptr\n").len(),
        1,
        "a trailing comma matches tree-sitter-osprey-ml commaList"
    );
}

#[test]
fn effect_operations_report_their_missing_delimiters() {
    let stmts = ml_ok("effect State T\n    get : Unit => T\n    set : T => Unit\n");
    match stmts.into_iter().next() {
        Some(Stmt::Effect {
            name,
            type_params,
            operations,
            ..
        }) => {
            assert_eq!(name, "State");
            assert_eq!(type_params.len(), 1);
            assert_eq!(operations.len(), 2);
        }
        other => panic!("expected an effect declaration, got {other:?}"),
    }
    rejects(
        "effect Log\n    write string => Unit\n",
        &["A `:` is missing in this effect operation."],
    );
    rejects(
        "effect Log\n    write : string Unit\n",
        &["A `=>` is missing in this effect operation."],
    );
}

/// A signature is only ever entered through a lookahead that has already seen
/// the `:`, so the colon is never missing; a line without one is an ordinary
/// item and must be dispatched as such ([FLAVOR-ML-GENERICS]).
#[test]
fn a_signature_is_recognised_only_with_its_colon() {
    assert_eq!(
        ml_ok("pick<T, U> : T -> U -> T\npick a b = a\n").len(),
        1,
        "a signature attaches to its binding rather than standing alone"
    );
    assert_eq!(
        ml_ok("inc : int -> int\ninc x = x + 1\n").len(),
        1,
        "the plain signature form attaches too"
    );
    // `less<T` is a comparison, not a binder, so the generic lookahead must
    // decline it rather than commit to a signature.
    assert!(matches!(
        value("flag = less < 3\n"),
        Expr::Binary { ref op, .. } if op == "<"
    ));
}

#[test]
fn a_bracketed_effect_row_needs_its_closing_bracket() {
    assert_eq!(ml_ok("run : Unit -> int ![State, Log]\nrun = 1\n").len(), 1);
    rejects(
        "run : Unit -> int ![State, Log\nrun = 1\n",
        &["A `]` is missing to close the effect row. Add it, or check the code just before it."],
    );
}

/// A `type` block's field and variant lines each recover independently, so one
/// malformed line does not swallow the rest of the block.
#[test]
fn a_type_block_recovers_line_by_line() {
    // The first field's colon is what makes the block a record, so the missing
    // one has to be on a later line.
    rejects(
        "type Point =\n    x : int\n    y int\n",
        &["A `:` is missing in this type field. Add it, or check the code just before it."],
    );
    // A variant line that is not an identifier at all still terminates.
    let recovered = ml_errors("type Choice =\n    1\n    Real\n");
    assert!(
        !recovered.is_empty(),
        "a non-identifier variant must be reported"
    );
}

// ─── literals and postfix forms ─────────────────────────────────────────────

#[test]
fn list_literals_span_empty_populated_and_trailing_comma() {
    // [FLAVOR-ML-LIST]
    // The literal's own position travels with it: inference keys the resolved
    // `List<T>` on it, which is the only element type an EMPTY literal has.
    let at = Some(osprey_ast::Position { line: 1, column: 5 });
    assert_eq!(value("xs = []\n"), Expr::List(vec![], at));
    assert_eq!(
        value("xs = [1, 2, 3]\n"),
        Expr::List(
            vec![Expr::Integer(1), Expr::Integer(2), Expr::Integer(3)],
            at
        )
    );
    assert_eq!(
        value("xs = [1, 2,]\n"),
        Expr::List(vec![Expr::Integer(1), Expr::Integer(2)], at)
    );
    rejects(
        "xs = [1, 2\n",
        &["A `]` is missing. Add it, or check the code just before it."],
    );
}

/// `[=>]` is the empty map; `[k => v]` the populated one ([FLAVOR-ML-MAP]).
#[test]
fn map_literals_span_empty_and_populated() {
    assert!(matches!(value("m = [=>]\n"), Expr::Map(entries) if entries.is_empty()));
    assert!(
        matches!(value("m = [\"a\" => 1, \"b\" => 2]\n"), Expr::Map(entries) if entries.len() == 2)
    );
}

#[test]
fn lambda_arrows_inside_lists_are_not_map_separators() {
    for source in [
        "xs = [\\x => x]\n",
        "xs = [\\x => \\y => x + y, \\x => x]\n",
    ] {
        assert!(matches!(value(source), Expr::List(items, _) if !items.is_empty()));
    }
    assert!(
        matches!(value("m = [\"key\" => \\x => x]\n"), Expr::Map(entries) if entries.len() == 1)
    );
}

/// A bracket glued to its receiver indexes it; a bracket after whitespace
/// starts a fresh list argument ([FLAVOR-ML-INDEX]).
#[test]
fn a_glued_bracket_indexes_its_receiver() {
    assert!(
        matches!(value("first = [10, 20][0]\n"), Expr::Index { .. }),
        "a glued bracket must index"
    );
    rejects(
        "first = [10, 20][0\n",
        &["A `]` is missing. Add it, or check the code just before it."],
    );
}

#[test]
fn floats_bools_and_strings_all_reach_the_ast() {
    assert_eq!(value("x = 1.5\n"), Expr::Float(1.5));
    assert_eq!(value("x = true\n"), Expr::Bool(true));
    assert_eq!(value("x = false\n"), Expr::Bool(false));
    assert_eq!(value("x = \"hi\"\n"), Expr::Str("hi".to_owned()));
}

/// `::` qualification is retained verbatim, and a dangling `::` is reported
/// rather than silently dropped.
#[test]
fn qualified_names_keep_their_written_path() {
    assert!(
        matches!(value("x = Ledger::open\n"), Expr::Path(path) if path.segments.len() == 2),
        "a qualified reference keeps both segments"
    );
    rejects(
        "x = Ledger::\n",
        &["A name is missing after `::`. Add it, or check the code just before it."],
    );
}

/// Trailing commas are tolerated in an argument list, matching the literal
/// forms, so reordering arguments over several edits never fails to parse.
#[test]
fn a_call_tolerates_a_trailing_comma_and_reports_a_missing_paren() {
    assert!(matches!(value("x = max(1, 2,)\n"), Expr::Call { .. }));
    rejects(
        "x = max(1, 2\n",
        &["A `)` is missing. Add it, or check the code just before it."],
    );
}

// ─── patterns ───────────────────────────────────────────────────────────────

/// Every literal pattern spelling, including the negative integer the lexer
/// splits into a sign and a magnitude.
#[test]
fn match_covers_every_literal_pattern_spelling() {
    let src = "describe v = match v\n    -5 => \"neg\"\n    0 => \"zero\"\n    \
               true => \"yes\"\n    false => \"no\"\n    \"x\" => \"letter\"\n    _ => \"other\"\n";
    let arms = match ml_ok(src).into_iter().next() {
        Some(Stmt::Function { body, .. }) => match body {
            Expr::Match { arms, .. } => arms,
            other => panic!("expected a match, got {other:?}"),
        },
        other => panic!("expected a function, got {other:?}"),
    };
    assert_eq!(arms.len(), 6);
    assert_eq!(
        arms[0].pattern,
        osprey_ast::Pattern::Literal(Box::new(Expr::Integer(-5)))
    );
}

#[test]
fn a_match_arm_needs_its_fat_arrow() {
    rejects(
        "describe v = match v\n    0 \"zero\"\n",
        &["A `=>` is missing in this match arm. Add it, or check the code just before it."],
    );
}

/// A slot holds a pattern, nested to any depth, positionally as ML builds
/// the value, or by label as `Ctor(field = p)` ([PATTERN-NESTED]); a labelled
/// list that drops a label is refused.
#[test]
fn nested_constructor_patterns_parse_in_every_slot() {
    drop(ml_ok(
        "type Tree = Leaf | Node Tree Tree\n\
         depth t = match t\n    Node (Node l Leaf) x => 1\n    Node Leaf (Node _ _) => 2\n    _ => 0\n",
    ));
    drop(ml_ok(
        "type E = DivZero | Over(by : int)\n\
         say r = match r\n    Error(message = Over by) => by\n    Error(message = DivZero) => 0\n    Success(value = 3) => 3\n    Success value => value\n",
    ));
    drop(ml_ok(
        "pick p = match p\n    (0, [Success 1, _]) => 1\n    { x = 0, y } => y\n    _ => 2\n",
    ));
    rejects(
        "type E = Over(by : int, at : int)\nsay r = match r\n    Over(by = 1, at) => 1\n    _ => 0\n",
        &["A labelled constructor pattern must write each field as `field = pattern`"],
    );
}

/// A lambda has nowhere to put the alternative arms, so a clause head on one is
/// refused rather than half-supported ([FLAVOR-ML-CLAUSES]).
#[test]
fn a_lambda_head_takes_plain_parameters_only() {
    rejects(
        "f = \\0 => 1\n",
        &["a lambda head takes plain parameters; use 'match' to select on a pattern"],
    );
    rejects(
        "f = \\x x + 1\n",
        &["A `=>` is missing in this lambda. Add it, or check the code just before it."],
    );
}

// ─── containers and the Result default ──────────────────────────────────────

/// An indented `namespace` owns exactly its block; a bare one owns every
/// declaration that follows it in the file ([MODULES-NAMESPACE],
/// [MODULES-FILE-SCOPED-NAMESPACE]).
#[test]
fn a_namespace_owns_a_block_or_the_rest_of_the_file() {
    let blocked = ml_ok("namespace Ledger\n    balance = 1\n\ntotal = 2\n");
    match blocked.first() {
        Some(Stmt::Namespace {
            body, file_scoped, ..
        }) => {
            assert!(!file_scoped, "an indented namespace is not file-scoped");
            assert_eq!(body.len(), 1, "only the indented declaration is owned");
        }
        other => panic!("expected a namespace, got {other:?}"),
    }
    assert_eq!(blocked.len(), 2, "the dedented declaration stays a sibling");

    let file = ml_ok("namespace Ledger\nbalance = 1\ntotal = 2\n");
    match file.as_slice() {
        [Stmt::Namespace {
            body, file_scoped, ..
        }] => {
            assert!(file_scoped, "a bare namespace is file-scoped");
            assert_eq!(body.len(), 2, "every later declaration is owned");
        }
        other => panic!("expected one file-scoped namespace, got {other:?}"),
    }
}

/// [PATTERN-RESULT-DEFAULT]: `e ?: d` lowers to the same exhaustive Result
/// match as the Default flavor. It must bind and return only the Success
/// payload; treating a Result as a boolean would erase Error information.
#[test]
fn the_result_default_lowers_to_an_exhaustive_result_match() {
    match value("r = risky ?: 0\n") {
        Expr::Match { value, arms } => {
            assert_eq!(*value, Expr::Identifier("risky".to_owned()));
            assert_eq!(arms.len(), 2);
            assert_eq!(
                arms[0].pattern,
                osprey_ast::Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec!["$__osprey_result_default".to_owned()],
                    sub_patterns: Vec::new(),
                }
            );
            assert_eq!(
                arms[0].body,
                Expr::Identifier("$__osprey_result_default".to_owned())
            );
            assert_eq!(
                arms[1].pattern,
                osprey_ast::Pattern::Constructor {
                    name: "Error".to_owned(),
                    fields: vec!["message".to_owned()],
                    sub_patterns: vec![osprey_ast::Pattern::Wildcard],
                }
            );
            assert_eq!(arms[1].body, Expr::Integer(0));
        }
        other => panic!("expected an exhaustive Result match, got {other:?}"),
    }
}

/// [LEX-RESULT-DEFAULT-TOKEN]: `?:` is one token in both flavors, so a `?` and a `:`
/// separated by whitespace are not the Result default.
#[test]
fn the_result_default_is_one_token_in_both_flavors() {
    for (flavor, joined, split) in [
        (
            Flavor::Default,
            "let r = risky ?: 0\n",
            "let r = risky ? : 0\n",
        ),
        (Flavor::Ml, "r = risky ?: 0\n", "r = risky ? : 0\n"),
    ] {
        let parsed = parse_program_with_flavor(joined, flavor);
        assert!(
            parsed.errors.is_empty(),
            "{flavor} rejected {joined}: {:?}",
            parsed.errors
        );
        assert!(
            !parse_program_with_flavor(split, flavor).errors.is_empty(),
            "{flavor} accepted {split}"
        );
    }
}

// ─── effects ────────────────────────────────────────────────────────────────

/// `resume ()` resumes with unit and an argument resumes with that value
/// ([FLAVOR-ML-EFFECT]). A bare `resume` names the continuation as a value,
/// which the language does not offer, so it is rejected by name rather than
/// silently read as a unit resumption.
#[test]
fn resume_spans_its_unit_and_valued_forms() {
    let handler = |arm: &str| {
        format!(
            "effect Ask\n    control get : int => int\n\nmain =\n    handle Ask\n        get tag => {arm}\n    perform Ask.get 1\n"
        )
    };
    for arm in ["resume ()", "resume (tag * 10)"] {
        assert_eq!(
            ml_ok(&handler(arm)).len(),
            2,
            "the effect and its handler must both parse for arm {arm:?}"
        );
    }
    assert!(
        ml_errors(&handler("resume")).contains("Call it, as in `resume ()`"),
        "a bare `resume` is an owned continuation, which does not exist"
    );
}

/// [FLAVOR-ML-RECORD-ANON] Brace expressions retain fields, nesting and argument shape.
#[test]
fn anonymous_records_lower_to_objects_in_ml() -> Result<(), String> {
    for source in [
        "box = { x = 42, child = { active = true }, }",
        "box = {\n x = 42,\n child = { active = true }\n}",
    ] {
        let Expr::Object(fields) = value(source) else {
            return Err("expected anonymous object".into());
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["x", "child"]
        );
        assert!(matches!(fields[0].value, Expr::Integer(42)));
        assert!(
            matches!(&fields[1].value, Expr::Object(fields) if fields.len() == 1 && fields[0].name == "active" && matches!(fields[0].value, Expr::Bool(true)))
        );
    }
    assert!(matches!(value("empty = {}"), Expr::Map(entries) if entries.is_empty()));
    assert!(
        matches!(value("answer = take { x = 42 }"), Expr::Call { arguments, .. } if matches!(arguments.first(), Some(Expr::Object(fields)) if fields.len() == 1))
    );
    Ok(())
}

/// [FLAVOR-ML-RECORD-ANON] A valid opener does not forgive malformed fields or closure.
#[test]
fn anonymous_records_reject_malformed_fields_and_delimiters() {
    rejects(
        "broken = { x: 1 }",
        &["A `=` is missing. Add it, or check the code just before it."],
    );
    rejects("broken = { x = 1", &["A `}` is missing"]);
    rejects(
        "broken = { 42, x = 2 }",
        &["A name is missing here. Add it, or check the code just before it."],
    );
    rejects(
        "broken = { x = }",
        &["in this expression. Remove it, or check the code just before it."],
    );
    rejects("broken = { x = 1 y = 2 }", &["A `}` is missing"]);
}

/// [FLAVOR-ML-MATCH] A constructor declared in another namespace or module is
/// matched by its qualified path: `lib::Done result` is the constructor
/// `lib::Done` binding `result`, not a binding named `lib::Done` (issue #282).
#[test]
fn qualified_constructor_patterns_bind_their_payload() {
    let Expr::Match { arms, .. } = value(
        "r = match outcome\n    lib::Done result => result\n    lib::Failed reason => reason\n",
    ) else {
        panic!("expected a match");
    };
    let names: Vec<_> = arms
        .iter()
        .map(|arm| match &arm.pattern {
            osprey_ast::Pattern::Constructor {
                name,
                fields,
                sub_patterns,
            } => {
                assert!(fields.is_empty(), "ML binders are positional: {fields:?}");
                (name.as_str(), sub_patterns.clone())
            }
            other => panic!("expected a constructor pattern, got {other:?}"),
        })
        .collect();
    let binding = |name: &str| osprey_ast::Pattern::Binding(name.to_owned());
    assert_eq!(
        names,
        [
            ("lib::Done", vec![binding("result")]),
            ("lib::Failed", vec![binding("reason")]),
        ]
    );
}
