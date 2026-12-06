//! Whole-program checks over the public `check_program` surface.

#![expect(
    unused_results,
    reason = "tests drive checking for its side effects and discard the returned diagnostics"
)]

use crate::check_program;
use crate::testutil::{accepts, bad, bad_with, ok, rejects_with};
use osprey_syntax::{parse_program_with_flavor, Flavor};

#[test]
fn replay_state_follows_both_local_callable_forms_to_the_captured_cell() {
    let fixture = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../osprey/examples/failscompilation/multi_many_indirect_mut.ospo"
    ));
    for source in [
        fixture.to_owned(),
        fixture.replace("let note = fn(t) => {", "fn note(t) = {"),
    ] {
        rejects_with(
            Flavor::Default,
            source,
            "The handler arm for `Choice.pick` uses the mutable variable `log`, but a `many` arm cannot keep state between resumptions. Combine the results through the value `resume` returns.",
        );
    }
}

#[test]
fn checks_arithmetic_and_let() {
    // A constant initializer folds at file scope; a fallible call runs
    // inside the region that installs its policy ([ARITH-EFFECT-CONST]).
    ok("fn inc(x) = x + 1\n\
        let base = 40 + 1\n\
        fn main() = {\n\
          handle Arith { overflow _ _ _ wrapped => wrapped }\n\
          let y = inc(base)\n\
        }\n");
}

#[test]
fn interpolation_rejects_unprintable_aggregates() {
    let direct = "`List<(int) -> int>` values cannot be put inside a string. Interpolate a field that can be, such as a number, string or bool.";
    let carried = format!("{direct} (`render` needs a printable argument.)");
    for (flavor, source, message) in [
        (
            Flavor::Default,
            "let xs = [fn(n) => n + 1]\nprint(\"[${xs}]\")\n",
            direct.to_owned(),
        ),
        (
            Flavor::Ml,
            "xs = [\\n => n + 1]\nprint \"[${xs}]\"\n",
            direct.to_owned(),
        ),
        (
            Flavor::Default,
            "fn render(x) = \"[${x}]\"\nprint(render([fn(n) => n + 1]))\n",
            carried.clone(),
        ),
        (
            Flavor::Ml,
            "render x = \"[${x}]\"\nprint (render [\\n => n + 1])\n",
            carried.clone(),
        ),
    ] {
        let parsed = parse_program_with_flavor(source, flavor);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        let errors = check_program(&parsed.program);
        // [TYPE-CONSTRAINTS]: reported on line 2, where the value is decided.
        assert!(
            errors
                .iter()
                .any(|e| e.message == message && e.position.is_some_and(|p| p.line == 2)),
            "{flavor}: {errors:?}"
        );
    }
}

#[test]
fn numeric_operand_errors_retain_the_operator_position() {
    for (flavor, source, column) in [
        (
            Flavor::Default,
            "\nfn scale(x) = x * 1.0\nprint(scale(\"bad\"))\n",
            16,
        ),
        (
            Flavor::Ml,
            "\nscale x = x * 1.0\nprint (scale \"bad\")\n",
            12,
        ),
        (Flavor::Default, "\nprint(\"\\t${true * 1.0}\")\n", 16),
        (Flavor::Ml, "\nprint \"\\t${true * 1.0}\"\n", 16),
    ] {
        let parsed = parse_program_with_flavor(source, flavor);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        let errors = check_program(&parsed.program);
        let error = errors
            .iter()
            .find(|e| e.message.contains("works only on `int` or `float`"));
        assert!(error.is_some(), "{errors:?}");
        assert_eq!(
            error.and_then(|e| e.position),
            Some(osprey_ast::Position { line: 2, column }),
            "{flavor}: {errors:?}"
        );
    }
}

/// [FLOAT-OPERANDS] Numeric obligations survive generalization in both flavors.
#[test]
fn float_helpers_reject_non_numeric_arguments_before_codegen() {
    for flavor in [Flavor::Default, Flavor::Ml] {
        for op in ["+", "-", "*", "/", "%"] {
            for body in [format!("x {op} 1.5"), format!("1.5 {op} x")] {
                for value in ["\"text\"", "true", "[1]"] {
                    let source = numeric_helper_source(flavor, &body, value);
                    rejects_with(
                        flavor,
                        source,
                        format!("operator `{op}` works only on `int` or `float`"),
                    );
                }
            }
        }
    }
}

fn numeric_helper_source(flavor: Flavor, body: &str, value: &str) -> String {
    match flavor {
        Flavor::TypeScript | Flavor::Dart => crate::testutil::no_typescript_fixture(),
        Flavor::Default => format!("fn scale(x) = {body}\nlet result = scale({value})\n"),
        Flavor::Ml => format!("scale x = {body}\nresult = scale ({value})\n"),
        Flavor::Python => {
            format!("def scale(x):\n    return {body}\nresult = scale({value})\n")
        }
    }
}

/// [FLOAT-OPERANDS] The same helper must retain int/float polymorphism.
#[test]
fn float_helpers_accept_both_numeric_types() {
    for op in ["+", "-", "*", "/", "%"] {
        accepts(
            Flavor::Default,
            format!("fn scale(x) = x {op} 1.5\nlet a = scale(3)\nlet b = scale(2.5)\n"),
        );
        accepts(
            Flavor::Ml,
            format!("scale x = x {op} 1.5\na = scale 3\nb = scale 2.5\n"),
        );
    }
    ok("fn divide(a, b) = a / b\n\
        fn main() = {\n\
          handle Arith { divideByZero _ lhs => lhs }\n\
          let a = divide(3, 1.5)\n\
          let b = divide(2.5, 3)\n\
        }\n");
    ok("let value = (4.0 / 2.0) * 1.5\n");
}

/// [FLOAT-OPERANDS] Aliasing and higher-order calls cannot shed the obligation.
#[test]
fn float_operand_constraints_follow_aliases_and_higher_order_calls() {
    rejects_with(
        Flavor::Default,
        "fn scale(x) = x * 1.5\nfn apply(f, x) = f(x)\nlet alias = scale\nlet bad = apply(alias, \"text\")\n",
        "operator `*` works only on `int` or `float`",
    );
    rejects_with(
        Flavor::Ml,
        "scale x = x * 1.5\napply f x = f x\nalias = scale\nbad = apply alias \"text\"\n",
        "operator `*` works only on `int` or `float`",
    );
}

#[test]
fn non_adjacent_ml_functions_with_one_name_are_duplicates() {
    let parsed = parse_program_with_flavor("f 0 = 1\ng x = x\nf n = n\n", Flavor::Ml);
    assert!(
        parsed.errors.is_empty(),
        "syntax errors: {:?}",
        parsed.errors
    );
    let errors = check_program(&parsed.program);
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("duplicate definition `f`")),
        "expected duplicate-definition error, got: {errors:?}"
    );
}

#[test]
fn string_concatenation_infers_string() {
    ok("fn greet(name: string) -> string = \"hi \" + name\n");
}

#[test]
fn lambda_param_is_inferred_from_use() {
    // `s` has no annotation; `s + \"!\"` forces it to string.
    ok("let exclaim = fn(s) => s + \"!\"\nlet r = exclaim(\"hi\")\n");
}

#[test]
fn records_field_access_and_update() {
    ok("type Point = { x: int, y: int }\n\
        let p = Point { x: 1, y: 2 }\n\
        let q = p { x: 10 }\n\
        fn px(pt: Point) -> int = pt.x\n");
}

#[test]
fn result_pattern_binds_payload_type() {
    ok("fn unwrap(r: Result<int, string>) -> int = match r {\n\
          Success { value } => value\n\
          Error { message } => 0\n\
        }\n");
}

#[test]
fn user_variant_shadowing_success_still_matches_real_results() {
    // `Success` names both a user variant and the built-in Result ok-arm:
    // a pattern over a real `Result` must mean the builtin, while bare
    // `Success` as a value builds the user union.
    ok("type TaskResult = Success | Warning | Failed\n\
        fn pick(n: int) -> TaskResult = match n {\n\
          0 => Success\n\
          1 => Warning\n\
          _ => Failed\n\
        }\n\
        fn total(r: Result<int, string>) -> int = match r {\n\
          Success { value } => value\n\
          Error { message } => 0\n\
        }\n");
}

#[test]
fn constructor_field_set_is_validated() {
    // Missing and unknown fields are both errors.
    let errs = bad("type R = Ok { value: int } | No { message: string }\n\
                    let r = Ok { data: 42 }\n");
    assert!(errs
        .iter()
        .any(|e| e.message.contains("requires field `value`")));
    assert!(errs.iter().any(|e| e.message.contains("no field `data`")));
}

#[test]
fn unknown_variant_in_match_is_an_error() {
    let errs = bad("type Color = Red | Green | Blue\n\
                    let c = Red\n\
                    let d = match c {\n\
                      Red => 1\n\
                      Maybe => 2\n\
                      _ => 0\n\
                    }\n");
    assert!(errs
        .iter()
        .any(|e| e.message.contains("`Maybe` is not defined in type `Color`")));
}

#[test]
fn builtin_redefinition_is_an_error() {
    let errs = bad("fn toString(x: int) -> string = \"custom\"\n");
    assert!(errs
        .iter()
        .any(|e| e.message.contains("redefine built-in function `toString`")));
}

#[test]
fn assignment_to_immutable_binding_is_an_error() {
    let errs = bad("fn main() -> Unit = {\n  let x = 42\n  x = 100\n}\n");
    assert!(errs
        .iter()
        .any(|e| e.message.contains("`x` is immutable, so it cannot be assigned. Declare it as mutable (`mut`), or bind a new name instead.")));
}

#[test]
fn mutable_assignment_requires_an_effect_handler_arm() {
    let errs = bad("fn main() -> Unit = {\n  mut cell = 0\n  cell = 1\n}\n");
    assert!(errs.iter().any(|e| {
        e.message
            .contains("can change only inside an effect handler arm. Bind a new name instead")
    }));

    ok("effect State { set: fn(int) -> Unit }\n\
        fn main() -> Unit = {\n\
        mut cell = 0\n\
        handle State {\n\
            set value => { cell = value }\n\
        }\n\
        perform State.set(1)\n\
        }\n");
}

#[test]
fn handled_client_body_does_not_gain_mutation_authority() {
    let errs = bad("effect State { set: fn(int) -> Unit }\n\
        fn main() -> Unit = {\n\
        mut cell = 0\n\
        handle State {\n\
            set value => { cell = value }\n\
        }\n\
        cell = 1\n\
        }\n");
    assert!(errs.iter().any(|e| {
        e.message
            .contains("can change only inside an effect handler arm. Bind a new name instead")
    }));
}

#[test]
fn ml_mutable_assignment_requires_an_effect_handler_arm() {
    let parsed = parse_program_with_flavor("mut cell = 0\ncell := 1\n", Flavor::Ml);
    assert!(
        parsed.errors.is_empty(),
        "syntax errors: {:?}",
        parsed.errors
    );
    let errors = check_program(&parsed.program);
    assert!(errors.iter().any(|e| {
        e.message
            .contains("can change only inside an effect handler arm. Bind a new name instead")
    }));
}

#[test]
fn elvis_on_result_defaults_error_and_yields_success_payload() {
    // `r ?: fallback` desugars to an explicit exhaustive Result match:
    // Success yields its payload and Error yields the fallback.
    ok("let okCalc = checkedAdd(10, 5)\n\
        let okElvis = okCalc ?: -1\n\
        fn keep(x: int) -> int = checkedAdd(x, okElvis) ?: 0\n");
}

#[test]
fn elvis_rejects_a_scrutinee_that_is_not_a_result() {
    // [PATTERN-RESULT-DEFAULT]: "The scrutinee must be a `Result`; `?:` is
    // not a boolean operator and never reinterprets a plain value as
    // `Success`." `?:` desugars to a Success/Error match, so it used to
    // inherit the ORDINARY match auto-wrap rule — under which any value may
    // be matched as if wrapped in `Success` — and `5 ?: -1` type-checked and
    // printed `5`, with the fallback silently unreachable.
    bad_with("let dead = 5 ?: -1\n", "`?:`");
}

#[test]
fn an_ordinary_success_arm_still_auto_wraps_a_plain_scrutinee() {
    // The rule above is specific to `?:`. A hand-written `Success` arm keeps
    // the documented auto-wrap, which is what lets a validated record
    // construction be matched without a real Result.
    ok("let label = match 5 {\n\
          Success { value } => toString(value)\n\
          Error { message } => message\n\
        }\n");
}

#[test]
fn generic_union_flows_type_argument() {
    ok("type Box<T> = Empty | Full { value: T }\n\
        let b = Full { value: 7 }\n\
        let s = match b {\n\
          Full { value } => toString(value)\n\
          Empty => \"empty\"\n\
        }\n");
}

#[test]
fn higher_order_function_application() {
    ok(
        "fn applyFn(value: int, func: (int) -> int) -> int = func(value)\n\
        fn double(x: int) -> int = x * 2\n\
        fn main() = {\n\
          handle Arith { overflow _ _ _ wrapped => wrapped }\n\
          let r = applyFn(value: 10, func: double)\n\
        }\n",
    );
}

#[test]
fn reports_type_mismatch_in_call() {
    bad("fn inc(x: int) -> int = x + 1\nlet r = inc(\"not an int\")\n");
}

#[test]
fn reports_non_exhaustive_bool_match() {
    let errs = bad("fn f(b: bool) -> int = match b { true => 1 }\n");
    assert!(errs
        .iter()
        .any(|e| e.message.contains("This match on `bool` must cover both")));
}

/// [TYPE-MATCH-EXHAUSTIVE] A value that reaches no arm is a checked error, never
/// a run-time trap (exit 133) or invalid IR. Scalars with open domains need a
/// catch-all, and an armless `match` — what ML layout makes of arms written
/// inside `${…}` (#457) — covers nothing.
#[test]
fn a_match_some_value_reaches_no_arm_of_is_rejected() {
    let open = "does not cover every value. Add a `_` arm";
    for (ty, arm) in [("int", "1"), ("float", "1.5"), ("string", "\"a\"")] {
        bad_with(
            &format!("fn f(x: {ty}) -> int = match x {{ {arm} => 1 }}\n"),
            &format!("This match on `{ty}` {open}"),
        );
        rejects_with(
            Flavor::Ml,
            format!("f x = match x\n    {arm} => 1\n\nr = f {arm}\n"),
            format!("`{ty}` {open}"),
        );
        ok(&format!(
            "fn f(x: {ty}) -> int = match x {{ {arm} => 1\n _ => 0 }}\n"
        ));
        ok(&format!(
            "fn f(x: {ty}) -> int = match x {{ {arm} => 1\n other => 0 }}\n"
        ));
    }
    let empty = "This match has no arms, so no value can reach one. Add its arms";
    bad_with("fn f(x: int) -> string = match x { }\n", empty);
    bad_with(
        "type P = { a: int }\nfn f(p: P) -> int = match p { }\n",
        empty,
    );
    rejects_with(Flavor::Ml, "f x = match x\n", empty);
    rejects_with(Flavor::Ml, "r = mapList ([1, 2], \\x => match x)\n", empty);
}

#[test]
fn reports_unknown_identifier() {
    let errs = bad("let x = totallyUndefinedThing\n");
    assert!(errs
        .iter()
        .any(|e| e.message.contains("is not defined here")));
}
