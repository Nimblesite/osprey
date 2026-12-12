//! A handler needs no `in`/`do` in either flavor: it can handle the rest of its
//! block ([EFFECTS-HANDLE-REST]) or be a value ([EFFECTS-HANDLER-VALUE]). Both
//! spellings lower to the canonical AST the `in` form already produced, so the
//! checker, the discharge pass and codegen see nothing new.

use super::common;

use common::canonical;
use osprey_syntax::{parse_program_with_flavor, Flavor};

const EFFECT_DEFAULT: &str = "effect Log { info: fn(string) -> Unit }\n";
const EFFECT_ML: &str = "effect Log\n    info : string => Unit\n";

#[test]
fn a_handler_over_the_rest_of_a_block_is_accepted_in_both_flavors() {
    // `handle E { arms }` governs the statements that follow it in its block.
    // There is no second spelling: an explicit computation is written by
    // applying a handler VALUE. [EFFECTS-HANDLE-REST]
    let default = concat!(
        "fn run() = {\n",
        "    handle Log {\n",
        "        info m => print(m)\n",
        "    }\n",
        "    perform Log.info(\"one\")\n",
        "    perform Log.info(\"two\")\n",
        "}\n",
    );
    let ml = concat!(
        "run () =\n",
        "    handle Log\n",
        "        info m => print m\n",
        "    perform Log.info \"one\"\n",
        "    perform Log.info \"two\"\n",
    );
    drop(canonical(
        &format!("{EFFECT_DEFAULT}{default}"),
        Flavor::Default,
    ));
    drop(canonical(&format!("{EFFECT_ML}{ml}"), Flavor::Ml));
}

#[test]
fn in_and_do_handler_forms_are_rejected_in_both_flavors() {
    // "Handler forms with `in` or `do` are rejected in both flavors; there are
    // no compatibility aliases." [EFFECTS-HANDLE-REST]
    for (flavor, source) in [
        (
            Flavor::Default,
            format!(
                "{EFFECT_DEFAULT}fn run() = handle Log {{\n info m => print(m)\n}} do perform Log.info(\"one\")\n"
            ),
        ),
        (
            Flavor::Default,
            format!(
                "{EFFECT_DEFAULT}fn run() = handle Log\n info m => print(m)\nin perform Log.info(\"one\")\n"
            ),
        ),
        (
            Flavor::Ml,
            format!(
                "{EFFECT_ML}run () =\n    handle Log\n        info m => print m\n    in\n        perform Log.info \"one\"\n"
            ),
        ),
    ] {
        let parsed = parse_program_with_flavor(&source, flavor);
        assert!(
            !parsed.errors.is_empty(),
            "{flavor} still accepts an `in`/`do` handler form: {source}"
        );
    }
}

#[test]
fn both_flavors_build_the_same_handler_value() {
    let default = concat!(
        "let quiet = handler Log { info m => print(m) }\n",
        "fn run() = quiet(fn() => perform Log.info(\"one\"))\n",
    );
    let ml = concat!(
        "quiet = handler Log\n",
        "    info m => print m\n",
        "run () = quiet (\\() => perform Log.info \"one\")\n",
    );
    assert_eq!(
        canonical(&format!("{EFFECT_DEFAULT}{default}"), Flavor::Default),
        canonical(&format!("{EFFECT_ML}{ml}"), Flavor::Ml)
    );
}

#[test]
fn a_handler_that_names_no_body_and_handles_nothing_is_rejected() {
    for (flavor, source) in [
        (
            Flavor::Default,
            format!(
                "{EFFECT_DEFAULT}fn run() = {{\n    handle Log {{\n        info m => print(m)\n    }}\n}}\n"
            ),
        ),
        (
            Flavor::Ml,
            format!("{EFFECT_ML}run () =\n    handle Log\n        info m => print m\n"),
        ),
    ] {
        let parsed = parse_program_with_flavor(&source, flavor);
        assert!(
            parsed
                .errors
                .iter()
                .any(|error| error.message.contains("This `handle` has no code after it to handle. Put the statements it handles after it.")),
            "{flavor} accepted a handler with nothing to handle: {:?}",
            parsed.errors
        );
    }
}

#[test]
fn a_file_scope_handler_is_rejected_by_name_in_both_flavors() {
    // `handle` governs the rest of its containing BLOCK; at file scope there
    // is none, and both frontends say exactly that — once — instead of
    // tripping over the arm that follows. [EFFECTS-HANDLE-REST]
    for (flavor, source) in [
        (
            Flavor::Default,
            format!(
                "{EFFECT_DEFAULT}handle Log {{
    info m => print(m)
}}
perform Log.info(\"top\")\n"
            ),
        ),
        (
            Flavor::Ml,
            format!("{EFFECT_ML}handle Log\n    info m => print m\nperform Log.info \"top\"\n"),
        ),
    ] {
        let parsed = parse_program_with_flavor(&source, flavor);
        let messages: Vec<&str> = parsed
            .errors
            .iter()
            .map(|error| error.message.as_str())
            .collect();
        assert_eq!(
            messages,
            ["This `handle` is not inside a block, so there is no code for it to handle. Put it in a block before the code it handles, or use `handler` to build a handler value."],
            "{flavor} did not reject the file-scope handler by name"
        );
    }
}

#[test]
fn ml_resume_takes_one_argument_not_the_rest_of_the_expression() {
    // `resume cap + 1` is `(resume cap) + 1`: ML application binds tighter than
    // any operator, and `resume` is an application like every other. Reading
    // the rest of the line as the resumed value made the ML twin of
    // `resume(cap) + 1` compute `resume(cap + 1)` — the same source, a
    // different program, which [FLAVOR-IR-EQUIV] forbids.
    let ml = concat!(
        "effect Ctl\n",
        "    control pick : Unit => int\n",
        "bounded cap =\n",
        "    handler Ctl\n",
        "        pick => resume cap + 1 ?: 0\n",
    );
    let grouped = ml.replace("resume cap + 1", "(resume cap) + 1");
    assert_eq!(
        canonical(ml, Flavor::Ml),
        canonical(&grouped, Flavor::Ml),
        "`resume cap + 1` must group as `(resume cap) + 1`"
    );
}

#[test]
fn try_covers_comparison_and_leaves_result_default_outside() {
    let default = "let outcome = try 1 + 4 == 5 ?: false\n";
    let ml = "outcome = try 1 + 4 == 5 ?: false\n";
    let grouped = "let outcome = (try (1 + 4 == 5)) ?: false\n";
    assert_eq!(
        canonical(default, Flavor::Default),
        canonical(grouped, Flavor::Default)
    );
    assert_eq!(
        canonical(default, Flavor::Default),
        canonical(ml, Flavor::Ml)
    );
}

#[test]
fn try_finally_uses_one_shared_handler_in_default_and_ml() {
    use osprey_ast::{Expr, Stmt};
    let default = "let outcome = try { work() } finally { close() }\n";
    let ml = "outcome =\n    try\n        work ()\n    finally\n        close ()\n";
    assert_eq!(
        canonical(default, Flavor::Default),
        canonical(ml, Flavor::Ml)
    );
    let program = parse_program_with_flavor(default, Flavor::Default).program;
    assert!(matches!(
        program.statements.as_slice(),
        [Stmt::Let {
            value: Expr::Handler { effect, return_clause: Some(_), finally: Some(_), .. }, ..
        }] if effect == osprey_ast::ARITH_EFFECT
    ));
}

#[test]
fn attempt_reuses_the_try_handler_in_each_thunk_surface() {
    let expected = checked_body("let outcome = try 7", Flavor::Default);
    assert!(expected.is_some(), "default try should bind outcome");
    for (flavor, source) in [
        (Flavor::Python, "outcome = attempt(lambda: 7)"),
        (Flavor::TypeScript, "const outcome = attempt(() => 7);"),
        (Flavor::Dart, "final outcome = attempt(() => 7);"),
    ] {
        assert_eq!(checked_body(source, flavor), expected, "{flavor:?}");
    }
    // A hoisted TypeScript `function attempt(...)` shadows ambient `attempt`.
    let shadowed = parse_program_with_flavor(
        "function route(x: int) { return attempt(x, 1); }\nfunction attempt(a: int, b: int) { return a + b; }\n",
        Flavor::TypeScript,
    );
    assert!(shadowed.errors.is_empty(), "{:?}", shadowed.errors);
}

#[test]
fn attempt_arity_errors_use_uniform_issue_and_remedy_across_flavors() {
    let expected =
        "`attempt` expects one zero-argument function. Pass a single thunk to `attempt`.";
    for (flavor, source, line) in [
        (Flavor::Python, "x = 1\noutcome = attempt()\n", 2),
        (
            Flavor::Python,
            "outcome = attempt(lambda: 1, lambda: 2)\n",
            1,
        ),
        (Flavor::Python, "outcome = attempt(work=lambda: 1)\n", 1),
        (
            Flavor::TypeScript,
            "const x = 1;\nconst outcome = attempt();\n",
            2,
        ),
        (
            Flavor::TypeScript,
            "const outcome = attempt(() => 1, () => 2);\n",
            1,
        ),
        (
            Flavor::Dart,
            "void main() {\n  final outcome = attempt();\n}\n",
            2,
        ),
        (
            Flavor::Dart,
            "void main() {\n  final outcome = attempt(() => 1, () => 2);\n}\n",
            2,
        ),
        (
            Flavor::Dart,
            "void main() {\n  final outcome = attempt(work: () => 1);\n}\n",
            2,
        ),
    ] {
        let parsed = parse_program_with_flavor(source, flavor);
        let [error] = parsed.errors.as_slice() else {
            panic!("{flavor:?} {source}: {:?}", parsed.errors);
        };
        assert_eq!(error.message, expected, "{flavor:?} {source}");
        assert_eq!(error.position.line, line, "{flavor:?} {source}");
    }
}

#[test]
fn try_block_form_matches_between_default_and_ml() {
    let default = "let outcome = try {\n    let y = 1 + 2\n    y\n}\n";
    let ml = "outcome =\n    try\n        y = 1 + 2\n        y\n";
    assert_eq!(
        canonical(default, Flavor::Default),
        canonical(ml, Flavor::Ml)
    );
}

fn checked_body(source: &str, flavor: Flavor) -> Option<String> {
    use osprey_ast::{Program, Stmt};
    let parsed = parse_program_with_flavor(source, flavor);
    assert!(parsed.errors.is_empty(), "{flavor:?}: {:?}", parsed.errors);
    let value = parsed
        .program
        .statements
        .into_iter()
        .find_map(|statement| match statement {
            Stmt::Let { name, value, .. }
            | Stmt::Function {
                name, body: value, ..
            } if name == "outcome" => Some(value),
            _ => None,
        })?;
    Some(osprey_ast::canonical::without_positions(&Program {
        statements: vec![Stmt::Expr {
            value,
            doc: None,
            position: None,
        }],
        doc: None,
    }))
}
