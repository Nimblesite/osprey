//! Consolidated integration tests for osprey-syntax (single test binary).

mod common;
mod typescript_common;

#[path = "syntax_suite/closing_runs.rs"]
mod closing_runs;
#[path = "syntax_suite/comments_anywhere.rs"]
mod comments_anywhere;
#[path = "syntax_suite/handler_syntax.rs"]
mod handler_syntax;
#[path = "syntax_suite/interpolation_errors.rs"]
mod interpolation_errors;
#[path = "syntax_suite/ml_coverage.rs"]
mod ml_coverage;
#[path = "syntax_suite/ml_elegance.rs"]
mod ml_elegance;
#[path = "syntax_suite/ml_modules.rs"]
mod ml_modules;
#[path = "syntax_suite/ml_parser_edges.rs"]
mod ml_parser_edges;
#[path = "syntax_suite/module_equiv.rs"]
mod module_equiv;
#[path = "syntax_suite/moved_down.rs"]
mod moved_down;
#[path = "syntax_suite/python.rs"]
mod python;
#[path = "syntax_suite/scope_syntax.rs"]
mod scope_syntax;
#[path = "syntax_suite/signed_arm_gaps.rs"]
mod signed_arm_gaps;
#[path = "syntax_suite/signed_numbers.rs"]
mod signed_numbers;
#[path = "syntax_suite/typescript.rs"]
mod typescript;
#[path = "syntax_suite/typescript_effects.rs"]
mod typescript_effects;
#[path = "syntax_suite/use_blocks.rs"]
mod use_blocks;

#[test]
fn timed_spawn_flavors_share_the_worker_and_budget() {
    use osprey_ast::{Expr, Stmt};
    use osprey_syntax::{parse_program_with_flavor, Flavor};

    let examples = [
        (Flavor::Default, "let job = spawn(deadline: 7) work()"),
        (Flavor::Ml, "job = spawn (deadline: 7) work ()"),
        (Flavor::Python, "job = spawn(work, deadline=7)"),
        (
            Flavor::TypeScript,
            "const job = spawn(work, { deadline: 7 });",
        ),
    ];
    for (flavor, source) in examples {
        let parsed = parse_program_with_flavor(source, flavor);
        assert!(parsed.errors.is_empty(), "{flavor:?}: {:?}", parsed.errors);
        let [Stmt::Let {
            value: Expr::Spawn { body, deadline },
            ..
        }] = parsed.program.statements.as_slice()
        else {
            panic!("{flavor:?}: {:?}", parsed.program.statements);
        };
        assert_eq!(deadline.as_deref(), Some(&Expr::Integer(7)), "{flavor:?}");
        assert!(
            matches!(body.as_ref(), Expr::Call { function, .. }
            if function.as_ref() == &Expr::Identifier("work".to_owned())),
            "{flavor:?}: {body:?}"
        );
    }
}

#[test]
fn foreign_totality_has_a_shared_surface_contract() {
    use osprey_ast::Stmt;
    use osprey_syntax::{parse_program_with_flavor, Flavor};

    let declarations = [
        (Flavor::Default, "extern fn callback() -> int ![]"),
        (Flavor::Default, "extern fn callback() ![]"),
        (Flavor::Ml, "extern callback -> int ![]"),
        (Flavor::Ml, "extern callback ![]"),
        (
            Flavor::Python,
            "@extern\n@requires()\ndef callback() -> int: ...",
        ),
        (
            Flavor::Python,
            "@requires()\n@extern\ndef callback() -> None: ...",
        ),
    ];
    for (flavor, source) in declarations {
        let parsed = parse_program_with_flavor(source, flavor);
        assert!(parsed.errors.is_empty(), "{source}: {:?}", parsed.errors);
        assert!(
            matches!(
                parsed.program.statements.as_slice(),
                [Stmt::Extern {
                    terminates: true,
                    ..
                }]
            ),
            "{source}: {:?}",
            parsed.program.statements
        );
    }
    for (flavor, source) in [
        (Flavor::Default, "extern fn callback()"),
        (Flavor::Ml, "extern callback"),
        (Flavor::Python, "@extern\ndef callback() -> None: ..."),
    ] {
        let parsed = parse_program_with_flavor(source, flavor);
        assert!(parsed.errors.is_empty(), "{source}: {:?}", parsed.errors);
        assert!(matches!(
            parsed.program.statements.as_slice(),
            [Stmt::Extern {
                terminates: false,
                ..
            }]
        ));
    }
    let nonempty = "@extern\n@requires(Log)\ndef callback() -> int: ...";
    let parsed = parse_program_with_flavor(nonempty, Flavor::Python);
    assert!(parsed
        .errors
        .iter()
        .any(|error| error.message.contains("Use `@requires()`")));
}

/// The FFI spec's multi-parameter `memset` example ([FFI-NUMERIC-WIDTH], #796)
/// lowers to the same canonical `Stmt::Extern` across every flavor with `extern`.
#[test]
fn ffi_spec_multi_param_extern_parses_identically_in_every_flavor() {
    use osprey_ast::Stmt;
    use osprey_syntax::{parse_program_with_flavor, Flavor};

    let examples = [
        (
            Flavor::Default,
            "extern fn memset(p: Ptr, value: int32, count: int) -> Ptr",
        ),
        (
            Flavor::Ml,
            "extern memset (p : Ptr, value : int32, count : int) -> Ptr\n",
        ),
        (
            Flavor::Ml,
            "extern memset (p : Ptr) (value : int32) (count : int) -> Ptr\n",
        ),
        (
            Flavor::Python,
            "@extern\ndef memset(p: Ptr, value: int32, count: int) -> Ptr: ...",
        ),
    ];
    let mut canonical = None;
    for (flavor, source) in examples {
        let parsed = parse_program_with_flavor(source, flavor);
        assert!(
            parsed.errors.is_empty(),
            "{flavor:?} `{source}`: {:?}",
            parsed.errors
        );
        let [Stmt::Extern {
            name,
            parameters,
            return_type,
            terminates,
            ..
        }] = parsed.program.statements.as_slice()
        else {
            panic!("{flavor:?}: {:?}", parsed.program.statements);
        };
        let shape = (
            name.clone(),
            parameters
                .iter()
                .map(|p| (p.name.clone(), p.ty.name.clone()))
                .collect::<Vec<_>>(),
            return_type.as_ref().map(|r| r.name.clone()),
            *terminates,
        );
        assert_eq!(
            shape,
            (
                "memset".to_owned(),
                vec![
                    ("p".to_owned(), "Ptr".to_owned()),
                    ("value".to_owned(), "int32".to_owned()),
                    ("count".to_owned(), "int".to_owned()),
                ],
                Some("Ptr".to_owned()),
                false,
            ),
            "{flavor:?} `{source}`"
        );
        if let Some(expected) = &canonical {
            assert_eq!(expected, &shape, "{flavor:?} `{source}`");
        } else {
            canonical = Some(shape);
        }
    }
}
