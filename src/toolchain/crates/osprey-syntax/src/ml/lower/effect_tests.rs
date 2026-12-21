//! Existing ML lowering assertions.
#![expect(
    clippy::indexing_slicing,
    reason = "test assertions: an out-of-bounds index is a test failure, not a panic"
)]
use crate::ml::parse_ml;
use crate::test_support::{let_expr, ml_one_stmt};
use osprey_ast::{Expr, Stmt, Variance};

// ---------- [TESTING-DOC] expression-statement documentation ----------

#[test]
fn extern_lowers_to_canonical_extern_stmt() {
    // Both `extern name (p : T) (q : U) -> R` and the comma-separated form
    // `extern name (p : T, q : U) -> R` lower to the SAME `Stmt::Extern` the
    // Default `extern fn name(p: T, q: U) -> R` emits ([FLAVOR-ML-EXTERN],
    // [FLAVOR-IR-EQUIV]).
    for src in [
        "extern sqlite3_open (filename : string) (ppDb : Ptr) -> int\n",
        "extern sqlite3_open (filename : string, ppDb : Ptr) -> int\n",
        "extern sqlite3_open (filename : string, ppDb : Ptr,) -> int\n",
    ] {
        let s = ml_one_stmt(src);
        assert!(
            matches!(s, Stmt::Extern { .. }),
            "expected extern for {src:?}, got {s:?}"
        );
        if let Stmt::Extern {
            name,
            parameters,
            return_type,
            ..
        } = s
        {
            assert_eq!(name, "sqlite3_open");
            assert_eq!(parameters.len(), 2);
            assert_eq!(parameters[0].name, "filename");
            assert_eq!(parameters[0].ty.name, "string");
            assert_eq!(parameters[1].name, "ppDb");
            assert_eq!(parameters[1].ty.name, "Ptr");
            assert_eq!(return_type.map(|t| t.name), Some("int".to_owned()));
        }
    }
    let empty_parens = ml_one_stmt("extern osprey_ffi_null () -> Ptr ![]\n");
    assert!(matches!(
        empty_parens,
        Stmt::Extern {
            ref name,
            ref parameters,
            return_type: Some(ref ret),
            terminates: true,
            ..
        } if name == "osprey_ffi_null" && parameters.is_empty() && ret.name == "Ptr"
    ));
}

#[test]
fn extern_comma_separated_tuple_matches_default_flavor() {
    // `extern memset (p : Ptr, value : int32, count : int) -> Ptr` (the FFI
    // spec example) lowers to the exact same `Stmt::Extern` as the Default
    // declaration, and empty `()` / callback parameters work too
    // ([FLAVOR-ML-EXTERN], [FFI-NUMERIC-WIDTH], [FLAVOR-IR-EQUIV]).
    let ml = ml_one_stmt("extern memset (p : Ptr, value : int32, count : int) -> Ptr\n");
    let default = crate::parse_program("extern fn memset(p: Ptr, value: int32, count: int) -> Ptr");
    assert!(default.errors.is_empty(), "{:?}", default.errors);
    let (
        Stmt::Extern {
            name: ml_name,
            parameters: ml_params,
            return_type: ml_ret,
            terminates: ml_term,
            ..
        },
        [Stmt::Extern {
            name: def_name,
            parameters: def_params,
            return_type: def_ret,
            terminates: def_term,
            ..
        }],
    ) = (&ml, default.program.statements.as_slice())
    else {
        panic!(
            "expected extern pair, got {ml:?} and {:?}",
            default.program.statements
        );
    };
    assert_eq!(ml_name, def_name);
    assert_eq!(ml_params, def_params);
    assert_eq!(ml_ret, def_ret);
    assert_eq!(ml_term, def_term);

    let cb = ml_one_stmt("extern register (cb : (int, int) -> int, ctx : Ptr) -> int\n");
    if let Stmt::Extern { parameters, .. } = cb {
        assert_eq!(parameters.len(), 2);
        assert_eq!(parameters[0].name, "cb");
        assert!(parameters[0].ty.is_function);
        assert_eq!(
            parameters[0]
                .ty
                .parameter_types
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            vec!["int", "int"]
        );
        assert_eq!(
            parameters[0]
                .ty
                .return_type
                .as_deref()
                .map(|t| t.name.as_str()),
            Some("int")
        );
        assert_eq!(parameters[1].name, "ctx");
        assert_eq!(parameters[1].ty.name, "Ptr");
    } else {
        panic!("expected callback extern, got {cb:?}");
    }
}

#[test]
fn reserved_do_word_reports_a_clear_error() {
    // Callable handlers are supported; a standalone `do` remains reserved.
    let parsed = parse_ml("do work ()\n");
    assert!(parsed.errors.iter().any(|e| e
        .message
        .contains("is reserved for future ML-flavor syntax")));
}

/// A keyword written where only a name can stand (a record field, a type
/// name, an effect name) is named in the only error the program reports
/// ([FLAVOR-ML-BIND]); "a name is missing" hid the word that was written.
#[test]
fn a_keyword_where_a_name_must_stand_is_named_once() {
    for word in ["state", "match", "send", "type", "in", "yield", "module"] {
        for src in [
            format!("type S =\n    name : string\n    {word} : string\n\nprint \"x\"\n"),
            format!("type S =\n    {word} : int\n"),
            format!("type {word} =\n    name : string\n"),
            format!("effect {word}\n    mark : string => Unit\n"),
        ] {
            let messages: Vec<_> = parse_ml(&src)
                .errors
                .into_iter()
                .map(|e| e.message)
                .collect();
            let expected = format!(
                "`{word}` is a reserved word, so it cannot be a name here. Choose another name."
            );
            assert_eq!(messages, vec![expected], "{src:?}");
        }
    }
    // A name that is truly absent is still reported as missing.
    let absent = parse_ml("type =\n    name : string\n");
    assert!(
        absent
            .errors
            .iter()
            .any(|e| e.message.contains("A name is missing here")),
        "{:?}",
        absent.errors
    );
}

/// A keyword written as a parenthesised parameter, or `state` bound like a
/// value, is the only error of its line ([FLAVOR-ML-BIND]): the parameter
/// used to cascade into six errors and `state = 3` into "a name is missing".
#[test]
fn a_keyword_parameter_or_state_binding_is_named_once() {
    let name_here = |word: &str| {
        format!("`{word}` is a reserved word, so it cannot be a name here. Choose another name.")
    };
    let binding = |word: &str| {
        format!("`{word}` is a reserved word, so it cannot name a binding. Choose another name.")
    };
    for word in ["state", "match", "send", "type", "in", "yield", "module"] {
        for src in [
            format!("f ({word}, x) = x\n"),
            format!("f (x, {word}) = x\n"),
            format!("f ({word}) = 1\n"),
            format!("f (x : int, {word} : string) = x\n"),
            format!("g = \\({word} : int) => 1\n"),
        ] {
            let messages: Vec<_> = parse_ml(&src)
                .errors
                .into_iter()
                .map(|e| e.message)
                .collect();
            assert_eq!(messages, vec![name_here(word)], "{src:?}");
        }
    }
    for src in ["state = 3\n", "state x = x\n", "state (a, b) = a\n"] {
        let messages: Vec<_> = parse_ml(src)
            .errors
            .into_iter()
            .map(|e| e.message)
            .collect();
        assert_eq!(messages, vec![binding("state")], "{src:?}");
    }
    // The state module itself, and literal patterns in a parameter list, still parse.
    for src in [
        "state Counter\n    mut n = 0\n",
        "f (true) = 1\n",
        "f (x, y) = x\n",
        "f () = 1\n",
    ] {
        assert!(
            parse_ml(src).errors.is_empty(),
            "{src:?}: {:?}",
            parse_ml(src).errors
        );
    }
}

/// A keyword written where a type must stand is reported once, as the
/// unexpected word in that type, and the fields after it still parse: the
/// field loop must not read the same keyword again as a field name.
#[test]
fn a_keyword_where_a_type_must_stand_is_reported_once() {
    for word in ["mut", "match", "state", "type"] {
        for src in [
            format!("type S =\n    title : {word}\n    next : int\n"),
            format!("type S =\n    items : List<{word}>\n    next : int\n"),
            format!("type S =\n    next : int\n    last : {word}\n\nprint \"x\"\n"),
        ] {
            let messages: Vec<_> = parse_ml(&src)
                .errors
                .into_iter()
                .map(|e| e.message)
                .collect();
            let expected = format!(
                "Osprey did not expect `{word}` in this type. Remove it, or check the code just before it."
            );
            assert_eq!(messages, vec![expected], "{src:?}");
        }
    }
}

#[test]
fn effect_decl_lowers_to_effect_stmt() {
    // `effect Trace` + `mark : string => Unit` lowers to the SAME
    // `Stmt::Effect` the Default `effect Trace { mark: fn(string) -> Unit }`
    // emits — one operation rendered as `fn(string) -> Unit`, with empty
    // parameters and a blank return type ([FLAVOR-ML-EFFECT], [FLAVOR-IR-EQUIV]).
    let s = ml_one_stmt("effect Trace\n    mark : string => Unit\n");
    assert!(
        matches!(s, Stmt::Effect { .. }),
        "expected effect, got {s:?}"
    );
    if let Stmt::Effect {
        name, operations, ..
    } = s
    {
        assert_eq!(name, "Trace");
        assert_eq!(operations.len(), 1);
        assert_eq!(operations[0].name, "mark");
        assert_eq!(operations[0].ty, "fn(string) -> Unit");
        assert_eq!(
            operations[0].parameters,
            Vec::<osprey_ast::Parameter>::new()
        );
        assert_eq!(operations[0].return_type, "");
    }
}

#[test]
fn multi_arg_effect_op_renders_flat_payload() {
    // A multi-argument op `exec : (Ptr, string) => int` must lower to the
    // FLAT `fn(Ptr, string) -> int` the Default flavor emits — NOT the
    // parenthesised `fn((Ptr, string)) -> int` — so inference recovers each
    // argument type and the IR is byte-identical ([FLAVOR-ML-EFFECT],
    // [FLAVOR-IR-EQUIV]).
    let s = ml_one_stmt("effect Database\n    exec : (Ptr, string) => int\n");
    if let Stmt::Effect { operations, .. } = s {
        assert_eq!(operations[0].ty, "fn(Ptr, string) -> int");
    } else {
        panic!("expected effect, got {s:?}");
    }
}

#[test]
fn a_function_typed_operation_parameter_keeps_its_flat_arity() {
    // A callback parameter `(float, float) -> float` is a FLAT two-parameter
    // function, rendered in the parenthesised-domain spelling the type
    // checker reads as `fn(float, float) -> float` — never a one-parameter
    // function over a tuple ([FLAVOR-ML-CURRY], [FLAVOR-ML-EFFECT]).
    let s = ml_one_stmt(
        "effect Tensor\n    reduce : (List<float>, float, (float, float) -> float) => float\n",
    );
    if let Stmt::Effect { operations, .. } = s {
        assert_eq!(
            operations[0].ty,
            "fn(List<float>, float, (float, float) -> float) -> float"
        );
    } else {
        panic!("expected effect, got {s:?}");
    }
}

#[test]
fn signature_effect_row_threads_into_function() {
    // `traced : Unit -> int ! Trace` puts `Trace` in the function's effect row,
    // byte-identical to the Default `fn traced() -> int !Trace`.
    let s =
        ml_one_stmt("traced : Unit -> int ! Trace\ntraced () =\n    perform Trace.mark \"one\"\n");
    assert!(
        matches!(s, Stmt::Function { .. }),
        "expected function, got {s:?}"
    );
    if let Stmt::Function { effects, .. } = s {
        let names: Vec<&str> = effects.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["Trace"]);
        assert_eq!(effects[0].type_args, Vec::<osprey_ast::TypeExpr>::new());
    }
}

#[test]
fn generic_signature_and_effect_row_args_thread_into_function() {
    // `tick<T> : Unit -> int ! State<int>` — the signature's type-param
    // binder and the row's type arguments both land on the canonical
    // `Stmt::Function`, byte-identical to the Default
    // `fn tick<T>() -> int !State<int>`. Implements [FLAVOR-ML-GENERICS],
    // [EFFECTS-GENERIC-ROWS].
    let s =
        ml_one_stmt("tick<T> : Unit -> int ! State<int>\ntick () =\n    perform State.get ()\n");
    if let Stmt::Function {
        type_params,
        effects,
        ..
    } = s
    {
        assert_eq!(type_params.len(), 1);
        assert_eq!(type_params[0].name, "T");
        assert_eq!(effects.len(), 1);
        assert_eq!(effects[0].name, "State");
        assert_eq!(effects[0].type_args.len(), 1);
        assert_eq!(effects[0].type_args[0].name, "int");
    } else {
        panic!("expected function, got {s:?}");
    }
}

#[test]
fn variance_markers_lower_onto_type_and_effect_params() {
    // `type Source out T =` / `type Sink in T =` — variance markers lower
    // to the canonical `TypeParam` variance the Default `type Source<out T>`
    // carries. Implements [TYPE-VARIANCE-DECL].
    let s = ml_one_stmt("type Source out T =\n    produce : T\n");
    if let Stmt::Type { type_params, .. } = s {
        assert_eq!(type_params.len(), 1);
        assert_eq!(type_params[0].name, "T");
        assert_eq!(type_params[0].variance, Variance::Covariant);
    } else {
        panic!("expected type, got {s:?}");
    }
    let s = ml_one_stmt("type Sink in T =\n    accept : T -> Unit\n");
    if let Stmt::Type { type_params, .. } = s {
        assert_eq!(type_params[0].variance, Variance::Contravariant);
    } else {
        panic!("expected type, got {s:?}");
    }
    // `effect State T` — a generic effect declaration.
    // Implements [EFFECTS-GENERIC-DECL].
    let s = ml_one_stmt("effect State T\n    get : Unit => T\n    set : T => Unit\n");
    if let Stmt::Effect {
        type_params,
        operations,
        ..
    } = s
    {
        assert_eq!(type_params.len(), 1);
        assert_eq!(type_params[0].name, "T");
        assert_eq!(operations.len(), 2);
        assert_eq!(operations[0].ty, "fn() -> T");
        assert_eq!(operations[1].ty, "fn(T) -> Unit");
    } else {
        panic!("expected effect, got {s:?}");
    }
}

#[test]
fn perform_lowers_to_perform_expr() {
    // `perform Trace.mark "one"` lowers to the SAME `Expr::Perform` the Default
    // `perform Trace.mark("one")` emits ([FLAVOR-ML-EFFECT]).
    let value = let_expr(
        "perform",
        ml_one_stmt("r = perform Trace.mark \"one\"\n"),
        |value| matches!(value, Expr::Perform { .. }),
    );
    let Expr::Perform {
        effect,
        operation,
        arguments,
        named_arguments,
        ..
    } = value
    else {
        panic!("expected perform, got {value:?}")
    };
    assert_eq!(effect, "Trace");
    assert_eq!(operation, "mark");
    assert_eq!(arguments, vec![Expr::Str("one".to_owned())]);
    assert_eq!(named_arguments, Vec::<osprey_ast::NamedArgument>::new());
}

#[test]
fn handle_lowers_to_handler_expr() {
    // `handle Trace` + a `mark label => …` arm over the rest of its block
    // lowers to the SAME `Expr::Handler` the Default braced form emits
    // ([FLAVOR-ML-EFFECT], [EFFECTS-HANDLE-REST]).
    let src =
        "r =\n    handle Trace\n        mark label =>\n            resume ()\n    traced ()\n";
    let value = let_expr("handler", ml_one_stmt(src), |value| {
        matches!(value, Expr::Handler { .. })
    });
    let Expr::Handler {
        effect, arms, body, ..
    } = value
    else {
        panic!("expected handler, got {value:?}")
    };
    assert_eq!(effect, "Trace");
    assert_eq!(arms.len(), 1);
    assert_eq!(arms[0].operation, "mark");
    assert_eq!(arms[0].params, vec!["label".to_owned()]);
    assert!(
        matches!(*body, Expr::Call { .. }),
        "handle body should be the call, got {body:?}"
    );
}

#[test]
fn resume_lowers_with_and_without_argument() {
    // `resume ()` → `Resume(None)`; `resume seed` → `Resume(Some(seed))`,
    // byte-identical to the Default `resume()` / `resume(seed)`
    // ([FLAVOR-ML-EFFECT]). Bare `resume` denotes the owned continuation
    // VALUE and never silently invokes it ([EFFECTS-CONTINUATION-OWNERSHIP]).
    let _bare = let_expr("bare resume", ml_one_stmt("r = resume ()\n"), |value| {
        matches!(value, Expr::Resume(None))
    });
    let valued = let_expr("valued resume", ml_one_stmt("r = resume seed\n"), |value| {
        matches!(value, Expr::Resume(Some(_)))
    });
    let Expr::Resume(Some(inner)) = valued else {
        panic!("expected valued resume, got {valued:?}")
    };
    assert_eq!(*inner, Expr::Identifier("seed".to_owned()));
}
