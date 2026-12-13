use super::*;

/// Parse `source` in `flavor`, asserting the result is syntactically valid.
#[track_caller]
fn parse_ok_flavored(source: &str, flavor: osprey_syntax::Flavor) -> Program {
    let parsed = osprey_syntax::parse_program_with_flavor(source, flavor);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    parsed.program
}

/// Parse `source` in the default flavor and collect its top-level symbols.
#[track_caller]
fn symbols_for(source: &str) -> Vec<SymbolInfo> {
    let parsed = osprey_syntax::parse_program(source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    collect_symbols(&parsed.program)
}

/// Assert `pointer` resolves in `json` to the string `expected`.
#[track_caller]
fn assert_doc_value(json: &serde_json::Value, pointer: &str, expected: &str) {
    assert_eq!(
        json.pointer(pointer).and_then(serde_json::Value::as_str),
        Some(expected),
        "{pointer}"
    );
}

/// [LSP-EFFECT-REQUIREMENTS] Inferred requirements are distinct from written bounds.
#[test]
fn symbols_publish_transitive_effect_requirements_in_all_three_flavors() -> Result<(), String> {
    for (source, flavor, ..) in EFFECT_REQUIREMENT_SOURCES {
        let program = parse_ok_flavored(source, flavor);
        assert_eq!(
            osprey_types::check_program(&program),
            Vec::<osprey_types::TypeError>::new()
        );
        let symbols: serde_json::Value =
            serde_json::from_str(&symbols_json(&program)).map_err(|error| error.to_string())?;
        let entries = symbols.as_array().ok_or("symbol array missing")?;
        for (name, expected) in [
            ("leaf", vec!["Read.get"]),
            ("relay", vec!["Read.get"]),
            ("safe", vec![]),
        ] {
            let symbol = entries
                .iter()
                .find(|symbol| symbol.get("name").and_then(serde_json::Value::as_str) == Some(name))
                .ok_or(name)?;
            assert_eq!(
                symbol.pointer("/effectRequirements/operations"),
                Some(&serde_json::json!(expected)),
                "{name}: {symbol}"
            );
            assert_eq!(
                symbol.pointer("/effectRequirements/unresolvedCallbacks"),
                Some(&serde_json::json!(false)),
                "{name}"
            );
        }
    }
    Ok(())
}

const EFFECT_REQUIREMENT_SOURCES: [(&str, osprey_syntax::Flavor, &str, u32, u32); 3] = [
    (
        "effect Read { get: fn() -> int }\nfn leaf() = perform Read.get()\nfn relay() = leaf()\nfn safe() = {\n handle Read { get => 42 }\n relay()\n}\n",
        osprey_syntax::Flavor::Default,
        "file:///requirements.osp",
        2,
        4,
    ),
    (
        "effect Read\n    get : Unit => int\nleaf () = perform Read.get ()\nrelay () = leaf ()\nsafe () =\n    handle Read\n        get => 42\n    relay ()\n",
        osprey_syntax::Flavor::Ml,
        "file:///requirements.ospml",
        3,
        1,
    ),
    (
        "# osprey: flavor=python\n@effect\nclass Read:\n    def get() -> int: ...\ndef leaf():\n    return perform(Read.get())\ndef relay():\n    return leaf()\n@handler(Read)\nclass answer:\n    def get():\n        return 42\ndef safe():\n    return answer(relay)\n",
        osprey_syntax::Flavor::Python,
        "file:///requirements.py",
        6,
        5,
    ),
];

#[test]
fn effect_requirements_follow_every_editor_view() -> Result<(), String> {
    use lspkit::vfs::PositionEncoding::Utf16;
    for (source, _flavor, uri, line, column) in EFFECT_REQUIREMENT_SOURCES {
        let expected = "Requires on full application: `Read.get`.";
        let hover = crate::test_support::hover(source, uri, line, column, Utf16).ok_or("hover")?;
        assert!(hover.contains(expected), "{hover}");
        let signature = crate::wire::signature_result(crate::test_support::signature_help(
            source, uri, line, column, Utf16,
        ));
        assert_doc_value(&signature, "/signatures/0/documentation/value", expected);
        let completions = crate::test_support::completion(source, uri, line, column, Utf16);
        let items = crate::wire::completion_result(&completions);
        let relay = items
            .get("items")
            .and_then(serde_json::Value::as_array)
            .ok_or("completions")?
            .iter()
            .find(|item| item.get("label").and_then(serde_json::Value::as_str) == Some("relay"))
            .ok_or("relay completion")?;
        assert_doc_value(relay, "/documentation/value", expected);
    }
    Ok(())
}

#[test]
fn structured_sections_render_in_hover() {
    let src = "/// Divides two numbers.\n///\n/// # Parameters\n/// - a: the numerator\n///\n/// # Returns\n/// the quotient\nfn div(a, b) = intDiv(a, b)\n";
    let d = doc_for(src, "div").expect("div doc");
    crate::testkit::shows(&d, &["Divides two numbers."]);
    assert!(d.contains("**Parameters**") && d.contains("`a`"), "{d}");
    assert!(
        d.contains("**Returns**") && d.contains("the quotient"),
        "{d}"
    );
}

#[test]
fn ml_flavor_doc_comments_reach_hover() {
    // The ML (** … *) doc form lowers to the same DocComment and renders
    // identically ([DOC-SIGIL-ML]).
    let src = "(** Doubles the input. *)\ndouble x = x * 2\n(** A performance tier. *)\ntype Tier =\n    Epic\n    Solid\n";
    let syms = collect_all_symbols(&parse_ok_flavored(src, osprey_syntax::Flavor::Ml));
    assert_doc(&syms, "double", "Doubles the input.");
    assert_doc(&syms, "Tier", "A performance tier.");
}

#[test]
fn hover_renders_builtin_signature_and_rejects_unknowns() {
    // [BUILTIN-PRINT] Hover uses the constrained public signature, not the
    // internal `any` scheme used to implement receiver dispatch.
    // [#352] Literal signatures, never the renderer's own output, so a
    // regression in `render_signature` or `display_param_type` fails here.
    const PRINTABLE: &str = "int8 | int16 | int32 | int | uint8 | uint16 | uint32 | float16 | float32 | float | bool | string | Unit | any | List<printable> | Result<printable, printable> | record | union";
    let cases = [
        (
            "print",
            format!("print(value: {PRINTABLE}) -> Unit"),
            "supported scalar or Result",
        ),
        (
            "toString",
            format!("toString(value: {PRINTABLE}) -> string"),
            "toString",
        ),
        (
            "length",
            "length(s: string | List<T> | Map<string, V>) -> int".into(),
            "length",
        ),
        ("input", "input() -> Option<string>".into(), "input"),
        ("sleep", "sleep(milliseconds: int) -> Unit".into(), "sleep"),
        (
            "range",
            "range(start: int, end: int) -> Iterator<int>".into(),
            "range",
        ),
    ];
    for (name, signature, description) in cases {
        let md = builtin_hover(name);
        // The rich hover carries the call signature and the description, not
        // just a bare `name : type` line.
        assert!(
            md.as_deref().is_some_and(|m| m.contains(&signature)
                && m.contains(description)
                && !m.contains(&format!("{name} :"))),
            "{name}: {md:?}"
        );
    }
    for unknown in ["notARealBuiltin", "", "Print", "print ", "printx"] {
        assert!(builtin_hover(unknown).is_none(), "{unknown:?}");
    }
}

#[test]
fn json_strings_escape_quotes_and_control_chars() {
    assert_eq!(json_str("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    assert_eq!(json_str("\u{1}"), "\"\\u0001\"");
    // Carriage return and tab get their own short escapes.
    assert_eq!(json_str("a\rb\tc"), "\"a\\rb\\tc\"");
}

#[test]
fn render_type_covers_named_array_generic_and_function_forms() {
    use osprey_ast::TypeExpr;
    let array = |element: Option<&str>| {
        let mut ty = TypeExpr::named("");
        ty.is_array = true;
        ty.array_element = element.map(|e| Box::new(TypeExpr::named(e)));
        ty
    };
    let function = |params: &[&str], ret: Option<&str>| {
        let mut ty = TypeExpr::named("");
        ty.is_function = true;
        ty.parameter_types = params.iter().map(|p| TypeExpr::named(*p)).collect();
        ty.return_type = ret.map(|r| Box::new(TypeExpr::named(r)));
        ty
    };
    let mut generic = TypeExpr::named("Result");
    generic.generic_params = vec![TypeExpr::named("int"), TypeExpr::named("string")];
    for (ty, expected) in [
        (TypeExpr::named("int"), "int"),
        (array(Some("string")), "[string]"),
        (array(None), "[]"),
        (generic, "Result<int, string>"),
        (function(&["int"], Some("bool")), "fn(int) -> bool"),
        (function(&[], None), "fn() -> Unit"),
    ] {
        assert_eq!(render_type(&ty), expected, "case {expected}");
    }
}

#[test]
fn collect_symbols_qualifies_module_members_and_skips_non_declarations() {
    // [MODULES-ABI] A flat wire outline keeps collision-safe source names:
    // the module itself plus qualified members, never flattened leaves.
    let syms = symbols_for("module Inner {\n  fn helper() -> int = 1\n  let seed = 2\n}\n");
    let names: Vec<&str> = syms.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Inner", "Inner::helper", "Inner::seed"]);
    // The `let` carries no annotation, so its rendered type is empty and its
    // kind is `Variable`.
    let seed = syms
        .iter()
        .find(|s| s.name == "Inner::seed")
        .expect("seed symbol");
    assert_eq!(seed.kind, SymbolKind::Variable);
    assert_eq!(seed.ty, "");
}

#[test]
fn namespace_module_and_signature_symbols_never_flatten_collisions() {
    // [MODULES-NAMESPACE] Two modules may export the same leaf name. The
    // outline preserves both ownership paths and the container kinds.
    let symbols = symbols_for(
        "namespace sales { module Tax { export fn rate() = 10 } }\nnamespace payroll { module Tax { export fn rate() = 20 } }\nsignature TaxSig { fn rate() -> int }\n",
    );
    let named = |name: &str| symbols.iter().find(|symbol| symbol.name == name);
    assert_eq!(named("sales").map(|s| s.kind), Some(SymbolKind::Namespace));
    assert_eq!(
        named("sales::Tax").map(|s| s.kind),
        Some(SymbolKind::Module)
    );
    assert!(named("sales::Tax::rate").is_some());
    assert!(named("payroll::Tax::rate").is_some());
    assert_eq!(named("TaxSig").map(|s| s.kind), Some(SymbolKind::Signature));
}

/// One of every container `Expr` variant, each holding a block whose single
/// `let` is named for the slot it sits in — the fixture for the deep-walker
/// test below. Implements [LSP-HOVER-VARIABLES]
#[expect(
    clippy::too_many_lines,
    reason = "exhaustive fixture: one arm per AST container variant is the point"
)]
fn every_container_with_a_nested_let() -> Vec<Expr> {
    use osprey_ast::{
        Expr, FieldAssignment, HandlerArm, MapEntry, MatchArm, NamedArgument, Pattern,
    };
    let blk = |name: &str| Expr::Block {
        position: None,
        statements: vec![Stmt::Let {
            name: name.into(),
            mutable: false,
            ty: None,
            value: Expr::Integer(0),
            doc: None,
            position: Some(Position { line: 1, column: 0 }),
        }],
        value: None,
    };
    let b = |name: &str| Box::new(blk(name));
    let narg = |name: &str| NamedArgument {
        name: "n".into(),
        value: blk(name),
    };
    let field = |name: &str| FieldAssignment {
        name: "f".into(),
        value: blk(name),
    };
    let arm = |name: &str| MatchArm {
        pattern: Pattern::Wildcard,
        body: blk(name),
    };
    vec![
        Expr::List(vec![blk("list")], None),
        Expr::Map(vec![MapEntry {
            key: blk("mapk"),
            value: blk("mapv"),
        }]),
        Expr::Object(vec![field("obj")]),
        Expr::Binary {
            position: None,
            op: "+".into(),
            left: b("binl"),
            right: b("binr"),
        },
        Expr::Pipe {
            left: b("pipel"),
            right: b("piper"),
        },
        Expr::Unary {
            op: "-".into(),
            operand: b("unary"),
        },
        Expr::InterpolatedStr(vec![InterpolatedPart::Expr(blk("interp"))]),
        Expr::Call {
            function: b("callfn"),
            arguments: vec![blk("callarg")],
            named_arguments: vec![narg("callnamed")],
        },
        Expr::MethodCall {
            target: b("mtarget"),
            method: "m".into(),
            arguments: vec![blk("marg")],
            named_arguments: vec![narg("mnamed")],
        },
        Expr::FieldAccess {
            target: b("fatarget"),
            field: "f".into(),
        },
        Expr::Index {
            target: b("idxt"),
            index: b("idxi"),
        },
        Expr::Lambda {
            parameters: Vec::new(),
            return_type: None,
            body: b("lambda"),
            position: None,
        },
        Expr::Match {
            value: b("matchval"),
            arms: vec![arm("matcharm")],
        },
        Expr::TypeConstructor {
            name: "T".into(),
            type_args: Vec::new(),
            fields: vec![field("tc")],
        },
        Expr::Update {
            record: "r".into(),
            fields: vec![field("update")],
        },
        Expr::Spawn {
            body: b("spawn"),
            deadline: None,
        },
        Expr::Await(b("await")),
        Expr::Recv(b("recv")),
        Expr::Yield(Some(b("yield"))),
        Expr::Send {
            channel: b("sendc"),
            value: b("sendv"),
        },
        Expr::Select {
            operations: vec![osprey_ast::SelectOperation::Default],
            arms: vec![arm("select")],
        },
        Expr::Perform {
            effect: "E".into(),
            operation: "op".into(),
            arguments: vec![blk("perform")],
            named_arguments: vec![narg("performnamed")],
            position: None,
        },
        Expr::Handler {
            stage: osprey_ast::Stage::Dynamic,
            effect: "E".into(),
            arms: vec![HandlerArm {
                operation: "op".into(),
                params: Vec::new(),
                body: blk("handlerarm"),
                position: None,
            }],
            body: b("handlerbody"),
            return_clause: None,
            finally: None,
            position: None,
        },
    ]
}

/// The `let` names `every_container_with_a_nested_let` buries, in creation
/// order — every one must surface through the deep walker.
const EVERY_CONTAINER_LET_NAMES: &str = "list mapk mapv obj binl binr pipel piper unary interp callfn callarg callnamed mtarget marg mnamed fatarget idxt idxi lambda matchval matcharm tc update spawn await recv yield sendc sendv select perform performnamed handlerarm handlerbody";

#[test]
fn collect_all_symbols_descends_into_every_expression_form() {
    // A `let` is buried inside each container expression variant; the deep
    // collector must surface every one — this exercises all walker arms.
    // Implements [LSP-HOVER-VARIABLES]
    let program = Program {
        statements: every_container_with_a_nested_let()
            .into_iter()
            .map(|value| Stmt::Expr {
                value,
                doc: None,
                position: None,
            })
            .collect(),
        doc: None,
    };
    let found: Vec<String> = collect_all_symbols(&program)
        .into_iter()
        .map(|s| s.name)
        .collect();
    for expected in EVERY_CONTAINER_LET_NAMES.split_whitespace() {
        assert!(found.iter().any(|n| n == expected), "missing `{expected}`");
    }
}

#[test]
fn symbol_kind_as_str_round_trips_each_variant() {
    assert_eq!(SymbolKind::Namespace.as_str(), "namespace");
    assert_eq!(SymbolKind::Module.as_str(), "module");
    assert_eq!(SymbolKind::Signature.as_str(), "signature");
    assert_eq!(SymbolKind::Function.as_str(), "function");
    assert_eq!(SymbolKind::Variable.as_str(), "variable");
    assert_eq!(SymbolKind::Type.as_str(), "type");
}

/// [FLAVOR-PYTHON-VERIFICATION] Syntax edits and LSP navigation use the
/// original CRLF buffer even after multibyte names and f-string literals.
#[test]
fn python_editor_ranges_address_original_bytes_and_utf16() {
    use crate::test_support::{definition, references};
    use lspkit::vfs::PositionEncoding;
    let src = "# osprey: flavor=python\r\ndef show(café: str, name: str) -> str:\r\n    text: str = name + café\r\n    return f\"😀é{text}\"\r\nprint(show(\"a\", \"b\"))\r\n";
    let uri = "file:///ranges.py";
    let flavor = osprey_syntax::Flavor::Python;
    let ranges = osprey_syntax::binding_ranges(src, flavor);
    let names: Vec<_> = ranges
        .iter()
        .map(|binding| src.get(binding.range.clone()).expect("char boundary"))
        .collect();
    assert_eq!(names, ["café", "name", "text"]);
    let annotations = osprey_syntax::annotation_edits(src, flavor);
    let highlights: Vec<_> = annotations
        .iter()
        .map(|item| src.get(item.highlight.clone()).expect("char boundary"))
        .collect();
    assert_eq!(highlights, [": str", ": str", "-> str", ": str"]);
    let mut erased = src.to_owned();
    for edit in annotations
        .iter()
        .rev()
        .flat_map(|item| item.edits.iter().rev())
    {
        erased.replace_range(edit.range.clone(), &edit.new_text);
    }
    assert_eq!(erased, src.replace(": str", "").replace(" -> str", ""));
    let commented = "def echo(value: list[\n    # preserve 😀é\n    int\n]):\n    return value\n";
    let edits = osprey_syntax::annotation_edits(commented, flavor);
    assert_eq!(edits.len(), 1);
    let mut clean = commented.to_owned();
    for edit in edits.first().expect("one annotation").edits.iter().rev() {
        clean.replace_range(edit.range.clone(), &edit.new_text);
    }
    assert!(clean.contains("# preserve 😀é"));
    assert!(
        osprey_syntax::parse_program_with_flavor(&clean, flavor)
            .errors
            .is_empty(),
        "{clean:?}"
    );
    for (encoding, reference) in [
        (PositionEncoding::Utf16, (3, 17, 3, 21)),
        (PositionEncoding::Utf8, (3, 20, 3, 24)),
    ] {
        let defs = definition(src, uri, 3, reference.1 + 1, encoding);
        let spans: Vec<_> = defs.iter().map(|loc| loc.span).collect();
        assert_eq!(spans, [(2, 4, 2, 8)], "{encoding:?}");
        let uses = references(src, uri, 2, 5, encoding, true);
        let spans: Vec<_> = uses.iter().map(|loc| loc.span).collect();
        assert_eq!(spans, [(2, 4, 2, 8), reference], "{encoding:?}");
    }
}
