use super::render;
use crate::project::CompilationInput;
use osprey_ast::Position;
use osprey_types::{LintLevels, TypeWarning, REDUNDANT_ANNOTATION};

/// The program must type-check with no error at all.
fn assert_checks_clean(program: &osprey_ast::Program) {
    assert_eq!(
        osprey_types::check_program(program),
        Vec::<osprey_types::TypeError>::new()
    );
}

/// Just the `unused-*` warnings of `warnings`, as `(rule, message)` pairs.
fn unused_warnings(warnings: &[TypeWarning]) -> Vec<(&str, &str)> {
    warnings
        .iter()
        .filter(|warning| warning.rule.starts_with("unused-"))
        .map(|warning| (warning.rule, warning.message.as_str()))
        .collect()
}

/// A single-file unit whose warnings resolve against `main.osp`.
fn unit() -> CompilationInput {
    let program = osprey_syntax::parse_program("let answer = 42\n").program;
    CompilationInput::script("main.osp", String::new(), program)
}

fn warning(line: u32, column: u32, message: &str) -> TypeWarning {
    TypeWarning {
        message: message.to_string(),
        position: Some(Position { line, column }),
        rule: REDUNDANT_ANNOTATION,
    }
}

#[test]
fn a_clean_program_renders_nothing_at_all() {
    assert_eq!(render(&unit(), &[], &LintLevels::default()), None);
}

#[test]
fn one_warning_renders_its_file_gutter_message_and_singular_summary() {
    let raised = [warning(3, 4, "redundant return type annotation on `greet`")];
    assert_eq!(
        render(&unit(), &raised, &LintLevels::default()),
        Some(
            "\nmain.osp\n  3:4  warning: redundant return type annotation on `greet`\n\n1 warning (redundant-annotation)"
                .to_string()
        )
    );
}

#[test]
fn gutters_are_right_aligned_so_messages_line_up() {
    let raised = [warning(9, 1, "first"), warning(100, 12, "second")];
    assert_eq!(
        render(&unit(), &raised, &LintLevels::default()),
        Some(
            "\nmain.osp\n     9:1  warning: first\n  100:12  warning: second\n\n2 warnings (redundant-annotation)"
                .to_string()
        )
    );
}

#[test]
fn each_finding_is_labelled_and_counted_at_its_projects_level() {
    // Implements [LINT-LEVELS].
    let rule = |line, rule| TypeWarning {
        rule,
        ..warning(line, 0, rule)
    };
    let raised = [
        rule(1, osprey_types::UNDOCUMENTED_EXPORT),
        rule(2, osprey_types::UNDOCUMENTED_EXPORT),
        rule(3, osprey_types::UNEXAMPLED_EXPORT),
        rule(4, REDUNDANT_ANNOTATION),
    ];
    let package = LintLevels {
        package: true,
        overrides: Vec::new(),
    };
    assert_eq!(
        render(&unit(), &raised, &package),
        Some(
            "\nmain.osp\n  1:0  error: undocumented-export\n  2:0  error: undocumented-export\n  \
             3:0  warning: unexampled-export\n  4:0  warning: redundant-annotation\n\n\
             2 errors, 2 warnings (redundant-annotation, undocumented-export, unexampled-export)"
                .to_string()
        )
    );
    let tuned = LintLevels {
        package: true,
        overrides: vec![
            (
                REDUNDANT_ANNOTATION.to_owned(),
                osprey_types::LintLevel::Deny,
            ),
            (
                osprey_types::UNDOCUMENTED_EXPORT.to_owned(),
                osprey_types::LintLevel::Warn,
            ),
            // An override lowers the unexampled-export warning to info.
            (
                osprey_types::UNEXAMPLED_EXPORT.to_owned(),
                osprey_types::LintLevel::Info,
            ),
        ],
    };
    assert_eq!(
        render(&unit(), &raised[2..], &tuned),
        Some(
            "\nmain.osp\n  3:0  info: unexampled-export\n  4:0  error: redundant-annotation\n\n\
             1 error, 0 warnings, 1 info (redundant-annotation, unexampled-export)"
                .to_string()
        )
    );
}

#[test]
fn a_positionless_warning_still_lists_under_its_unit() {
    let raised = [TypeWarning {
        message: String::from("nowhere in particular"),
        position: None,
        rule: REDUNDANT_ANNOTATION,
    }];
    assert_eq!(
        render(&unit(), &raised, &LintLevels::default()),
        Some(
            "\nmain.osp\n  -  warning: nowhere in particular\n\n1 warning (redundant-annotation)"
                .to_string()
        )
    );
}

#[test]
fn the_summary_lists_every_rule_that_fired_once_each() {
    let raised = [
        warning(1, 0, "a"),
        warning(2, 0, "b"),
        TypeWarning {
            message: String::from("c"),
            position: Some(Position { line: 3, column: 0 }),
            rule: "some-other-rule",
        },
    ];
    let text = render(&unit(), &raised, &LintLevels::default()).unwrap_or_default();
    assert!(
        text.ends_with("\n3 warnings (redundant-annotation, some-other-rule)"),
        "{text}"
    );
}

#[test]
fn compiler_collects_redundancy_and_unused_advice_without_losing_either_rule() {
    let source = "fn choose(value, ignored) = {\n let spare: int = 1\n value\n}\nlet result = choose(2, 3)\n";
    let parsed = osprey_syntax::parse_program(source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_checks_clean(&parsed.program);
    let warnings = super::of(&parsed.program, &|_| false, &|_| true, true, None);
    let input = CompilationInput::script("mixed.osp", source.to_owned(), parsed.program);
    assert_eq!(render(&input, &warnings, &LintLevels::default()), Some(
        "\nmixed.osp\n  1:3  warning: The parameter `ignored` is never used. Remove it, and the argument from every call. Only if the signature must stay, rename it `_ignored`.\n  2:1  warning: The type `int` on `spare` is not needed because Osprey already infers it. Remove it.\n  2:1  warning: The variable `spare` is never used. Remove it.\n\n3 warnings (redundant-annotation, unused-parameter, unused-variable)".to_owned()
    ));
}

#[test]
fn compiler_collects_forwarding_callback_advice() {
    let source =
        "fn work() = 41\nfn relay(callback) = callback()\nlet answer = relay(fn() => work())\n";
    let parsed = osprey_syntax::parse_program(source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let warnings = super::of(&parsed.program, &|_| false, &|_| true, true, None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let input = CompilationInput::script("callback.osp", source.to_owned(), parsed.program);
    assert_eq!(render(&input, &warnings, &LintLevels::default()), Some(
        "\ncallback.osp\n  3:19  warning: This callback only wraps `work`, which already takes no arguments. Pass `work` directly.\n\n1 warning (redundant-callback)".to_owned()
    ));
}

/// `depth` `andThen` binds nested as callbacks, closing on line 2.
fn pyramid(depth: usize) -> String {
    let nested = (1..=depth)
        .map(|i| format!("andThen(step({i}, n), fn(v{i}) => "))
        .collect::<Vec<_>>()
        .concat();
    let sum = (1..=depth)
        .map(|i| format!("v{i}"))
        .collect::<Vec<_>>()
        .join(" + ");
    format!(
        "fn step(i, n) = Success {{ value: n + i }}\nfn chain(n) = {nested}Success {{ value: {sum} }}{}\n",
        ")".repeat(depth)
    )
}

#[test]
fn compiler_warns_where_a_callback_pyramid_closes_and_not_one_level_short() {
    for depth in [5, 6, 7, 8, 11] {
        let source = pyramid(depth);
        let parsed = osprey_syntax::parse_program(&source);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert_checks_clean(&parsed.program);
        let input = CompilationInput::script("pyramid.osp", source.clone(), parsed.program);
        let warnings = super::collect(&input, false, None);
        let runs: Vec<_> = warnings
            .iter()
            .filter(|w| w.rule == "closing-run")
            .collect();
        // The record's `}` closes with the callbacks: depth 7 is 8 brackets.
        if depth + 1 < 8 {
            assert!(runs.is_empty(), "depth {depth}: {runs:?}");
            continue;
        }
        let first_line = source.find('\n').unwrap_or(0) + 1;
        let line_two = source.get(first_line..).expect("char boundary");
        let column = line_two.find("})").unwrap_or(0);
        let expected = format!(
            "\npyramid.osp\n  2:{column}  warning: {} brackets close here at once, so this code nests {} levels deep. Flatten its callbacks into `use x <- f(...)` lines and give its inner values names.\n\n1 warning (closing-run)",
            depth + 1,
            depth + 1
        );
        assert_eq!(
            render(&input, &warnings, &LintLevels::default()),
            Some(expected),
            "depth {depth}"
        );
    }
}

#[test]
fn signed_inline_unused_parameters_never_report_compiler_generated_locals() {
    let parsed = osprey_syntax::parse_program_with_flavor(
        "choose : int -> int -> int\nchoose (unused : int) (used : int) = used\nresult = choose 1 2\n",
        osprey_syntax::Flavor::Ml,
    );
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let warnings = super::of(&parsed.program, &|_| false, &|_| true, true, None);
    assert_eq!(
        unused_warnings(&warnings),
        [("unused-parameter", "The parameter `unused` is never used. Remove it, and the argument from every call. Only if the signature must stay, rename it `_unused`.")]
    );
    assert_eq!(
        crate::report_type_errors(
            &CompilationInput::script("signed.ospml", String::new(), parsed.program),
            crate::invocation::Warnings::Report,
            "gc"
        ),
        0
    );
}

#[test]
fn an_invalid_program_retains_errors_and_has_no_speculative_advice() {
    let parsed = osprey_syntax::parse_program("fn broken(unused) = missing\n");
    assert_eq!(parsed.errors, Vec::<osprey_syntax::SyntaxError>::new());
    assert_eq!(
        super::of(&parsed.program, &|_| false, &|_| true, true, None),
        Vec::<TypeWarning>::new()
    );
    assert_eq!(
        crate::report_type_errors(
            &CompilationInput::script("broken.osp", String::new(), parsed.program),
            crate::invocation::Warnings::Report,
            "gc"
        ),
        1
    );
}

#[test]
fn assembled_handler_messages_use_the_source_effect_name() {
    let source = "namespace test;\neffect Vault { balance: fn(int) -> int }\nfn total() = {\n    handle Vault {\n        balance id => 0\n    }\n    perform Vault.balance(1)\n}\nlet result = total()\n";
    let parsed = osprey_syntax::parse_program(source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let input = CompilationInput::one_source(
        "warning.osp",
        osprey_syntax::Flavor::Default,
        source.to_owned(),
        parsed.program,
    )
    .unwrap_or_else(|errors| panic!("{errors:?}"));
    let warnings = super::collect(&input, true, None);
    assert_eq!(
        unused_warnings(&warnings),
        [(
            "unused-handler-parameter",
            "The parameter `id` of handler `test::Vault.balance` is never used. Remove it. Only if the operation's signature requires it, rename it `_id`."
        )]
    );
    assert_eq!(
        crate::report_type_errors(&input, crate::invocation::Warnings::Report, "gc"),
        0
    );
}

#[test]
fn top_level_pattern_warnings_have_source_locations_in_both_flavors() {
    for (flavor, source) in [
        (
            osprey_syntax::Flavor::Default,
            "match 1 { unused => print(\"ok\") }\n",
        ),
        (
            osprey_syntax::Flavor::Ml,
            "match 1\n    unused => print \"ok\"\n",
        ),
    ] {
        let parsed = osprey_syntax::parse_program_with_flavor(source, flavor);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert_checks_clean(&parsed.program);
        let warnings = super::of(&parsed.program, &|_| false, &|_| true, true, None);
        let input = CompilationInput::script("top-level", source.to_owned(), parsed.program);
        assert_eq!(render(&input, &warnings, &LintLevels::default()), Some("\ntop-level\n  1:0  warning: The pattern binding `unused` is never used. Remove it from the pattern. Only if the pattern must keep that slot, write `_` there.\n\n1 warning (unused-pattern-binding)".to_owned()));
    }
}
