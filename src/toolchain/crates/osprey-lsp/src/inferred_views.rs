//! Every editor view of one function, held to the same answer.
//!
//! One function, every view. CLAUDE.md REQUIRES deleting every inferable
//! annotation, so the annotated and annotation-free spellings of a program are
//! two ways of writing the same thing — and every view an editor shows must be
//! unable to tell them apart. Each view had its own path to the AST and each
//! degraded independently: the outline and `--symbols` claimed `-> Unit`,
//! signature help dropped to a bare name, completion emptied its detail, and
//! hover disagreed with itself between a declaration and the body.
//!
//! Every test below asserts, per view: the EXACT inferred spelling, that the
//! annotated control is byte-identical, that no private inference name (`t5`)
//! escapes, and that no `Unit` is fabricated for a return the checker refutes.
//! Implements [LSP-HOVER-INFERRED-SIGNATURE], [TYPE-RENDER-HOLES].

#[cfg(test)]
mod tests {
    use crate::test_support::mentions_inference_name;
    use crate::test_support::symbols as symbols_of;
    use lspkit::vfs::PositionEncoding;

    const U16: PositionEncoding = PositionEncoding::Utf16;

    /// `twice` annotation-free, and the identical program with every inferable
    /// annotation written out. The total helper makes the return plain int.
    const BARE: &str = "fn twice(n) = wrapMul(n, 2)\nlet y = twice(2)\n";
    const ANNOTATED: &str = "fn twice(n: int) -> int = wrapMul(n, 2)\nlet y = twice(2)\n";
    const SIGNATURE: &str = "fn twice(n: int) -> int";

    /// Every view of `name` in `src`, as the strings a user actually sees.
    struct Views {
        hover_decl: String,
        hover_body: String,
        symbols: String,
        sig_label: String,
        sig_params: Vec<String>,
        completion_detail: String,
    }

    fn views(src: &str, uri: &str) -> Views {
        let parsed = osprey_syntax::parse_program(src);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert!(
            osprey_types::check_program(&parsed.program).is_empty(),
            "the probe must type-check, or it pins nothing"
        );
        // Cursor sits on `twice` in the declaration (line 0) and on the call
        // site (line 1) — the same function reached two different ways.
        let hover_decl =
            crate::test_support::hover(src, uri, 0, 4, U16).expect("hover over declaration");
        let hover_body =
            crate::test_support::hover(src, uri, 1, 9, U16).expect("hover over call site");
        // Column 14 is the argument slot inside `twice(2)` on `let y = twice(2)`
        // — signature help and completion both answer about the OPEN call.
        let sig =
            crate::test_support::signature_help(src, uri, 1, 14, U16).expect("signature help");
        let items = crate::test_support::completion(src, uri, 1, 14, U16);
        let completion_detail = items
            .iter()
            .find(|i| i.label == "twice")
            .and_then(|i| i.detail.clone())
            .expect("`twice` is completable");
        Views {
            hover_decl,
            hover_body,
            symbols: crate::analysis::symbols_json(&parsed.program),
            sig_label: sig.label,
            sig_params: sig.parameters,
            completion_detail,
        }
    }

    impl Views {
        /// Every view as `(name, rendered)`, so a test can sweep all five
        /// without repeating itself once per view.
        fn all(&self) -> Vec<(&'static str, &str)> {
            vec![
                ("hover (declaration)", &self.hover_decl),
                ("hover (call site)", &self.hover_body),
                ("symbols", &self.symbols),
                ("signature help label", &self.sig_label),
                ("completion detail", &self.completion_detail),
            ]
        }
    }

    #[test]
    fn every_view_reports_the_exact_inferred_signature() {
        let v = views(BARE, "file:///bare.osp");
        for (view, rendered) in v.all() {
            assert!(
                rendered.contains(SIGNATURE),
                "{view} must report `{SIGNATURE}`; got {rendered}"
            );
        }
        assert_eq!(v.sig_params, vec!["n: int".to_owned()]);
        assert!(v.symbols.contains("\"returnType\":\"int\""));
        assert!(v.symbols.contains("\"type\":\"int\""), "the parameter too");
    }

    #[test]
    fn deleting_every_inferable_annotation_changes_no_view() {
        // The house style's central promise. If this fails, obeying CLAUDE.md
        // costs the author information in their editor.
        let bare = views(BARE, "file:///same.osp");
        let annotated = views(ANNOTATED, "file:///same.osp");
        assert_eq!(bare.sig_label, annotated.sig_label);
        assert_eq!(bare.sig_params, annotated.sig_params);
        assert_eq!(bare.completion_detail, annotated.completion_detail);
        assert_eq!(bare.hover_decl, annotated.hover_decl);
        assert_eq!(bare.hover_body, annotated.hover_body);
        // `symbols` carries source positions, which the two spellings do NOT
        // share — the annotated form is longer. Compare the part that describes
        // the TYPE, which must be identical.
        for fragment in [
            "\"signature\":\"fn twice(n: int) -> int\"",
            "\"returnType\":\"int\"",
        ] {
            assert!(bare.symbols.contains(fragment), "bare: {}", bare.symbols);
            assert!(
                annotated.symbols.contains(fragment),
                "annotated: {}",
                annotated.symbols
            );
        }
    }

    #[test]
    fn no_view_leaks_a_private_inference_name_or_fabricates_unit() {
        // `classify` proves `xs` is a LIST but leaves its element open, so it
        // exercises both hazards at once: the artefact `t5` and the `Unit`
        // fallback that replaced it.
        let src = "fn classify(xs) = match xs {\n  [] => 0\n  [head, ...tail] => listLength(xs)\n}\nlet e = classify([1])\n";
        let symbols = symbols_of(src);
        let decl = crate::test_support::hover(src, "file:///c.osp", 0, 4, U16).expect("hover decl");
        // `xs` USED in the body, four lines from where it is bound: the two
        // views of one parameter that disagreed (`List<_>` vs `List<t6>`).
        let body =
            crate::test_support::hover(src, "file:///c.osp", 2, 32, U16).expect("hover body");
        // Signature help and completion are DISPLAY paths too, and a partial
        // type is exactly where they would leak — they answer from their own
        // collectors, so checking only hover and the outline would leave the
        // two newest paths untested against the hazard this test is named for.
        let sig = crate::test_support::signature_help(src, "file:///c.osp", 4, 18, U16)
            .expect("signature help over `classify(`");
        let completion_detail = crate::test_support::completion(src, "file:///c.osp", 4, 18, U16)
            .iter()
            .find(|i| i.label == "classify")
            .and_then(|i| i.detail.clone())
            .expect("`classify` is completable");

        for (view, rendered) in [
            ("symbols", &symbols),
            ("hover decl", &decl),
            ("hover body", &body),
            ("signature help label", &sig.label),
            ("completion detail", &completion_detail),
        ] {
            assert!(
                !mentions_inference_name(rendered),
                "{view} leaked a private inference name: {rendered}"
            );
            crate::testkit::contents(rendered, &[], &["Unit"]);
        }
        // Every view keeps the PROVEN half — `xs` is a list — and holes only
        // the element the checker genuinely left open.
        crate::testkit::shows(&symbols, &["fn classify(xs: List<_>) -> int"]);
        for (_view, rendered) in [
            ("hover decl", &decl),
            ("hover body", &body),
            ("signature help label", &sig.label),
            ("completion detail", &completion_detail),
        ] {
            crate::testkit::shows(rendered, &["List<_>"]);
        }
        assert_eq!(sig.parameters, vec!["xs: List<_>".to_owned()]);
    }

    #[test]
    fn written_effect_rows_survive_signature_inference_in_both_flavors() {
        for (source, uri, name, row, line) in [
            (
                "effect Log { write: fn() -> Unit }\nfn relay(callback) -> int ![Log | e] = callback()\n",
                "file:///rows.osp",
                "relay",
                "![Log | e]",
                1,
            ),
            (
                "effect Log\n    write : Unit => Unit\nrelay : (Unit -> int) -> int ![Log | e]\nrelay callback = callback ()\n",
                "file:///rows.ospml",
                "relay",
                "![Log | e]",
                2,
            ),
            (
                "fn closed() ![] = 1\n",
                "file:///closed.osp",
                "closed",
                "![]",
                0,
            ),
            (
                "closed : Unit -> int ![]\nclosed () = 1\n",
                "file:///closed.ospml",
                "closed",
                "![]",
                0,
            ),
            (
                "fn relay(callback) -> int !e = callback()\n",
                "file:///tail.osp",
                "relay",
                "!e",
                0,
            ),
            (
                "relay : (Unit -> int) -> int !e\nrelay callback = callback ()\n",
                "file:///tail.ospml",
                "relay",
                "!e",
                0,
            ),
        ] {
            let flavor = crate::workspace::View::default().flavor(uri, source);
            let parsed = osprey_syntax::parse_program_with_flavor(source, flavor);
            assert!(parsed.errors.is_empty(), "{uri}: {:?}", parsed.errors);
            let symbols = crate::analysis::collect_inferred_symbols(&parsed.program);
            let symbol = symbols
                .iter()
                .find(|symbol| symbol.name == name)
                .expect(name);
            assert_eq!(symbol.declared_effect_row.as_deref(), Some(row), "{uri}");
            assert!(
                symbol
                    .signature
                    .as_ref()
                    .is_some_and(|sig| sig.ends_with(row)),
                "{uri}: {symbol:?}"
            );
            let json = crate::analysis::symbols_json(&parsed.program);
            assert!(
                json.contains(&format!("\"declaredEffectRow\":\"{row}\"")),
                "{uri}: {json}"
            );
            let hovered =
                crate::test_support::hover(source, uri, line, 4, U16).expect("function hover");
            assert!(hovered.contains(row), "{uri}: {hovered}");
        }
        let source = "fn relay(callback) -> int !e = callback()\nlet answer = relay(|| => 42)\n";
        let uri = "file:///call.osp";
        let signature = crate::test_support::signature_help(source, uri, 1, 19, U16)
            .expect("signature help at the callback call");
        assert!(signature.label.ends_with("!e"), "{signature:?}");
        let completion = crate::test_support::completion(source, uri, 1, 19, U16);
        let detail = completion
            .iter()
            .find(|item| item.label == "relay")
            .and_then(|item| item.detail.as_ref())
            .expect("relay completion detail");
        assert!(detail.ends_with("!e"), "{detail}");
    }

    #[test]
    fn a_return_the_checker_could_not_prove_gets_no_arrow_rather_than_unit() {
        // THE pin for the original defect. `id` is generic: its return is a
        // bare type variable, so there is genuinely nothing to report — and
        // this is the ONLY shape that reaches the no-return-type branch. The
        // other probes in this file all have a proven return, so none of them
        // would notice the `-> Unit` fallback coming back.
        //
        // `Unit` is not a neutral placeholder: the checker REFUTES it. Writing
        // `-> Unit` on a body like
        // `if f { Success { value: 1 } } else { Error { message: "e" } }`
        // fails with "The types `Unit` and `Result<t5, t6>` do not match", so a tool that
        // prints it asserts something the compiler rejects. Saying nothing is
        // the only honest answer once there is nothing to say.
        let src = "fn id(x) = x\nlet a = id(1)\n";
        let symbols = symbols_of(src);
        crate::testkit::contents(
            &symbols,
            &["\"signature\":\"fn id(x)\""],
            &["Unit", "\"returnType\""],
        );
        // Hover must agree with the outline — same slot, same silence.
        let decl =
            crate::test_support::hover(src, "file:///id.osp", 0, 4, U16).expect("hover over `id`");
        crate::testkit::contents(&decl, &[], &["Unit"]);
        assert!(!mentions_inference_name(&decl), "{decl}");
    }

    #[test]
    fn a_hole_is_stable_across_views_and_across_the_same_type_twice() {
        // A hole must not carry a number, or two renderings of one type would
        // disagree and an edit elsewhere would churn the tooltip.
        let src = "fn pair(a, b) = [a, b]\nlet p = pair(1, 2)\n";
        let symbols = symbols_of(src);
        assert!(!mentions_inference_name(&symbols), "{symbols}");
        // Rendering the same program twice is byte-identical: nothing in the
        // spelling depends on inference-run state.
        assert_eq!(symbols, symbols_of(src));
    }

    #[test]
    fn the_leak_detector_catches_what_it_is_for_and_nothing_else() {
        // A detector used by three tests above is itself worth pinning: if it
        // silently stopped matching, those tests would pass while leaking.
        for leaked in [
            "List<t5>",
            "fn f(x: t0) -> t1",
            "(t5) -> List<t6>",
            "-> t42",
        ] {
            assert!(mentions_inference_name(leaked), "must catch {leaked}");
        }
        for clean in [
            "fn twice(n: int) -> int",
            "fn classify(xs: List<_>) -> string",
            "{ total2: int }",
        ] {
            assert!(!mentions_inference_name(clean), "must not flag {clean}");
        }
    }

    /// A program declaring one plain record and one generic record, each built
    /// by a function whose return type is left to inference.
    const RECORDS: &str = "type Point = { x: int, y: int }\n\
                           type Box<T> = { value: T }\n\
                           fn origin() = Point { x: 0, y: 0 }\n\
                           fn boxed() = Box { value: 1 }\n\
                           let o = origin()\n\
                           let b = boxed()\n";

    const PHANTOM_RECORDS: &str = "effect Read<T> { get: fn() -> T }\ntype Control<T> = { press: fn() -> int ![Read<T>] }\nfn makeInt() = Control<int> { press: fn() => 1 }\nfn makeStr() = Control<string> { press: fn() => 1 }\ntype Mixed<T, U> = { value: T }\nfn mixed() = Mixed<int, string> { value: 1 }\ntype Nested<T> = { values: List<T> }\nfn nested() = Nested { values: [1] }\nlet first = makeInt()\nlet second = makeStr()\n";

    #[test]
    fn inferred_record_views_preserve_phantom_effect_arguments() {
        let source = PHANTOM_RECORDS;
        let program = crate::test_support::parsed(source);
        assert_eq!(osprey_types::check_program(&program), []);
        let symbols = crate::analysis::symbols_json(&program);
        for (line, name, returned) in [
            (2, "makeInt", "Control<int> { press: () -> int }"),
            (3, "makeStr", "Control<string> { press: () -> int }"),
            (5, "mixed", "Mixed<int, string> { value: int }"),
            (7, "nested", "Nested { values: List<int> }"),
        ] {
            let signature = format!("fn {name}() -> {returned}");
            assert_record_view(source, &symbols, line, &signature);
        }
    }

    #[test]
    fn let_record_views_preserve_phantom_effect_arguments() {
        assert_reader_keeps_nominal_type_and_runtime_keeps_layout();
        let symbols = symbols_of(PHANTOM_RECORDS);
        for (line, name, argument) in [(8, "first", "int"), (9, "second", "string")] {
            let ty = format!("Control<{argument}> {{ press: () -> int }}");
            let symbol = format!("\"name\":\"{name}\",\"kind\":\"variable\",\"type\":\"{ty}\"");
            assert!(symbols.contains(&symbol), "{symbols}");
            let hover =
                crate::test_support::hover(PHANTOM_RECORDS, "file:///phantom.osp", line, 4, U16)
                    .expect("let binding hover");
            assert_eq!(hover, format!("```osprey\n{name}: {ty}\n```"));
        }
    }

    fn assert_reader_keeps_nominal_type_and_runtime_keeps_layout() {
        use osprey_types::Type;
        let program = crate::test_support::parsed(PHANTOM_RECORDS);
        let types = osprey_types::infer_program(&program);
        let position = Some(osprey_ast::Position { line: 9, column: 0 });
        let integer = Type::con("int", vec![]);
        let fields = [("press".to_owned(), Type::fun(vec![], integer.clone()))]
            .into_iter()
            .collect();
        let runtime = Type::Record {
            name: "Control".to_owned(),
            fields,
        };
        assert_eq!(types.let_type(None, position), Some(&runtime));
        let source = Type::con("Control", vec![integer]);
        assert_eq!(types.source_let_type(None, position), Some(&source));
    }

    fn assert_record_view(source: &str, symbols: &str, line: u32, signature: &str) {
        assert!(
            symbols.contains(&format!("\"signature\":\"{signature}\"")),
            "{symbols}"
        );
        let hover = crate::test_support::hover(source, "file:///phantom.osp", line, 4, U16)
            .expect("constructor function hover");
        assert_eq!(hover, format!("```osprey\n{signature}\n```"));
    }

    #[test]
    fn every_reader_view_shows_a_records_name_and_its_row_together() {
        // A declared record has TWO things worth saying, and each rendering
        // that picked one lost the other:
        //
        //   `{ x: int, y: int }`  — the row, but not the name its author wrote,
        //                           and not a spelling they may write back.
        //   `Point`               — the name, but for `Box<int>` this DROPS the
        //                           `int`, which `main` used to show.
        //
        // The branch shipped the second for a while, so a generic record's
        // instantiation vanished from every reader surface. Saying both loses
        // nothing, and is what all five views must now agree on. Covers #214.
        const ORIGIN: &str = "fn origin() -> Point { x: int, y: int }";
        const BOXED: &str = "fn boxed() -> Box { value: int }";

        // 1 — the outline / `--symbols`.
        let symbols = crate::analysis::symbols_json(&{
            let parsed = osprey_syntax::parse_program(RECORDS);
            assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
            parsed.program
        });
        // The outline is JSON, so each field is compared whole: a `contains`
        // would pass on a signature that merely had the right text somewhere
        // inside a longer, wrong one.
        for (name, expected, ret) in [
            ("origin", ORIGIN, "Point { x: int, y: int }"),
            ("boxed", BOXED, "Box { value: int }"),
        ] {
            assert!(
                symbols.contains(&format!("\"signature\":\"{expected}\"")),
                "outline's `signature` for {name} must be exactly `{expected}`: \
                 {symbols}"
            );
            assert!(
                symbols.contains(&format!("\"returnType\":\"{ret}\"")),
                "and its `returnType` exactly `{ret}` — the generic record \
                 keeps the type it was instantiated at: {symbols}"
            );
        }

        // 2 and 3 — hover, on each declaration.
        let hover_origin = crate::test_support::hover(RECORDS, "file:///r.osp", 2, 4, U16)
            .expect("hover `origin`");
        let hover_boxed =
            crate::test_support::hover(RECORDS, "file:///r.osp", 3, 4, U16).expect("hover `boxed`");
        // Hover is a fenced block and nothing else, so it is compared whole.
        assert_eq!(hover_origin, format!("```osprey\n{ORIGIN}\n```"));
        assert_eq!(hover_boxed, format!("```osprey\n{BOXED}\n```"));

        // 4 — signature help at a call site.
        let sig = crate::test_support::signature_help(RECORDS, "file:///r.osp", 4, 15, U16)
            .expect("signature help for `origin(`");
        assert_eq!(sig.label, ORIGIN, "signature help agrees with the outline");
        // The rest of the response, not just its label: `origin` takes no
        // arguments, so an empty parameter list and a zero active index are
        // the whole truth about it. Asserting them stops a future change from
        // inventing a parameter the function does not have.
        assert_eq!(sig.parameters, Vec::<String>::new());
        assert_eq!(sig.active_parameter, 0);

        // 5 — completion, compared as a WHOLE item. `CompletionItem` derives
        // `Eq`, so there is no reason to check one field and trust the rest.
        let items = crate::test_support::completion(RECORDS, "file:///r.osp", 4, 15, U16);
        let boxed = items
            .iter()
            .find(|i| i.label == "boxed")
            .expect("`boxed` is completable");
        assert_eq!(
            *boxed,
            crate::model::CompletionItem {
                label: String::from("boxed"),
                kind: crate::model::CompletionKind::Function,
                detail: Some(String::from(BOXED)),
                documentation: None,
                insert_text: None,
            },
            "completion agrees with the outline, field for field"
        );
        let detail = boxed.detail.clone().unwrap_or_default();

        // Every view, negatively: neither half may appear WITHOUT the other,
        // and no private inference name may appear at all.
        for (view, rendered) in [
            ("outline", &symbols),
            ("hover origin", &hover_origin),
            ("hover boxed", &hover_boxed),
            ("signature help", &sig.label),
            ("completion", &detail),
        ] {
            assert!(
                !mentions_inference_name(rendered),
                "{view} leaked an inference name: {rendered}"
            );
            assert!(
                !rendered.contains("-> Point\"") && !rendered.contains("-> Box\""),
                "{view} dropped the row, losing the instantiation: {rendered}"
            );
            assert!(
                !rendered.contains("-> { x:") && !rendered.contains("-> { value:"),
                "{view} dropped the name its author wrote: {rendered}"
            );
            // Both functions return a record, so `Unit` here would be the old
            // display fallback reappearing on a return the checker proved.
            crate::testkit::contents(rendered, &[], &["Unit"]);
        }
    }
}
