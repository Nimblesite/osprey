#[test]
fn nested_generic_fanout_has_bounded_ir_growth() {
    let helpers = crate::genfn::tests::fanout_helpers();
    let source = format!("fn leaf(x) = x\n{helpers}print(l8(\"z\"))\n");
    let parsed = osprey_syntax::parse_program_for_path("fanout.osp", &source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let ir = crate::compile_program(&parsed.program).expect("generic fanout must compile");
    assert!(
        ir.lines().count() < 1000,
        "generic fanout expanded to {} IR lines",
        ir.lines().count()
    );
}

#[test]
fn expansion_budget_preserves_stateful_handle_parameter_metadata() {
    let helpers = crate::genfn::tests::fanout_helpers();
    let source = format!(
        "fn leaf(x) = x\n{helpers}fn greet() = \"done\"\nfn waitIt(f) = await(f)\nfn takeIt(ch) = recv(ch)\nlet warm = l8(\"z\")\nmatch Channel(1) {{\n  Success {{ value: ch }} => {{\n    send(ch, \"message\")\n    print(\"${{warm}}${{waitIt(spawn greet())}}${{takeIt(ch)}}\")\n  }}\n  Error {{ message: message }} => print(message)\n}}\n"
    );
    let parsed = osprey_syntax::parse_program_for_path("fiber-fanout.osp", &source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let ir = crate::compile_program(&parsed.program)
        .expect("fiber metadata must survive the expansion budget");
    crate::testkit::shows(&ir, &["fiber_await", "channel_recv", "inttoptr i64"]);
}

#[test]
fn instantiation_keys_distinguish_inferred_parameter_abis() {
    let mut integer = crate::llty::Value::new("%argument", crate::llty::LType::Ptr);
    integer.inferred_type = Some(osprey_types::Type::con(
        "Packet",
        vec![osprey_types::Type::con(osprey_types::names::INT, vec![])],
    ));
    let mut text = integer.clone();
    text.inferred_type = Some(osprey_types::Type::con(
        "Packet",
        vec![osprey_types::Type::con(osprey_types::names::STRING, vec![])],
    ));
    assert_ne!(super::param_of(&integer), super::param_of(&text));
    assert_ne!(
        super::slot_spelling(&integer),
        super::slot_spelling(&text),
        "distinct parameter ABIs must not share an instantiation"
    );
}

/// #340: two fiber handles share an instantiation only when every part of
/// the element ABI `param_of` stamps agrees, and the stamp is that ABI.
#[test]
fn instantiation_keys_distinguish_every_part_of_a_fiber_element() {
    use crate::llty::LType;
    let handle = crate::llty::Value::new("%fiber", LType::I64);
    let with = |elem, result_inner, owner: Option<&str>, payload: Option<&str>| {
        let mut v = handle.clone();
        v.fiber_elem = Some(elem);
        v.fiber_elem_result_inner = result_inner;
        v.fiber_elem_owner = owner.map(str::to_owned);
        v.fiber_elem_payload_owner = payload.map(str::to_owned);
        v
    };
    let shapes = [
        with(LType::I64, None, None, None),
        with(LType::Str, None, None, None),
        with(LType::Ptr, None, None, None),
        with(LType::Any, None, None, None),
        with(LType::Ptr, None, Some("List#i64"), None),
        with(LType::Ptr, None, Some("List#i8*"), None),
        with(LType::Ptr, Some(LType::I64), None, None),
        with(LType::Ptr, Some(LType::F64), None, None),
        with(LType::Ptr, Some(LType::Ptr), None, Some("List#i64")),
        with(LType::Ptr, Some(LType::Ptr), None, Some("List#i8*")),
    ];
    for (i, a) in shapes.iter().enumerate() {
        let stamped = super::param_of(a)
            .fiber
            .expect("a handle stamps its element");
        assert_eq!(
            Some(stamped),
            crate::builder::FiberSig::carried(a),
            "shape {i}"
        );
        for (j, b) in shapes.iter().enumerate().skip(i + 1) {
            assert_ne!(
                super::slot_spelling(a),
                super::slot_spelling(b),
                "shapes {i} and {j}"
            );
        }
        assert_eq!(
            super::slot_spelling(a),
            super::slot_spelling(&a.clone()),
            "shape {i}"
        );
    }
    assert_eq!(
        super::param_of(&handle).fiber,
        None,
        "a plain word stamps no element"
    );
}

/// An HTTP handler whose types are inferred — the shape that reaches
/// [`super::specialize_callback`]. Its definition is line 1, so line 1's counter
/// is the one that must move only when the handler runs.
const INFERRED_HANDLER: &str = r#"fn handler(method, path, headers, body) = HttpResponse {
    status: 200, headers: "", contentType: "text/plain",
    streamFd: 0, isComplete: true, partialBody: "ok"
}
let server = httpCreateServer(18201, "127.0.0.1") ?: -1
let listening = httpListen(server, handler) ?: -1
let second = httpCreateServer(18202, "127.0.0.1") ?: -1
let alsoListening = httpListen(second, handler) ?: -1
print("${listening}${alsoListening}")
"#;

/// The instructions of `define`d function `symbol`, up to its closing brace.
fn body_of<'a>(module: &'a str, symbol: &str) -> &'a str {
    let opener = format!("@{symbol}(");
    let Some(start) = module.find(&opener) else {
        panic!("`@{symbol}` is not defined by the module:\n{module}")
    };
    let rest = module.get(start..).expect("char boundary");
    match rest.find("\n}") {
        Some(end) => rest.get(..end).expect("char boundary"),
        None => rest,
    }
}

/// Whether `body` bumps the counter for `line` — matched on the whole
/// suffix so `.1` never answers for `.10`.
fn bumps(body: &str, line: usize) -> bool {
    body.lines()
        .any(|l| l.trim_end().ends_with(&format!("@__osp_cov_hits.{line}")))
}

/// How many times `symbol` appears in `@symbol` position.
fn mentions(module: &str, symbol: &str) -> usize {
    module.matches(&format!("@{symbol}")).count()
}

#[test]
fn registering_an_inferred_callback_emits_one_complete_instantiation() {
    let parsed = osprey_syntax::parse_program_for_path("handler.osp", INFERRED_HANDLER);
    assert!(parsed.errors.is_empty(), "syntax: {:?}", parsed.errors);
    let module = crate::compile_program_coverage(&parsed.program).expect("coverage lowering");

    // DEFINED, once. A generic function has no `@name` symbol of its own —
    // it exists only as a body inlined per Osprey call site — and a callback
    // has no Osprey call site, so codegen emitted the reference and never
    // the body while still returning `Ok`.
    assert_eq!(
        module
            .matches("define internal i8* @handler$mono0(")
            .count(),
        1,
        "exactly one definition of the instantiation:\n{module}"
    );

    // REFERENCED once per registration, and only through the
    // instantiation. A surviving bare `@handler(` would be the dangling
    // generic stem clang rejects. The program registers the SAME inferred
    // handler twice, so the cache must serve the second site rather than
    // emit a rival `$mono1` — one definition, two addresses taken.
    assert_eq!(
        mentions(&module, "handler$mono0"),
        3,
        "defined once and taken by address once per registration:\n{module}"
    );
    assert!(
        !module.contains("handler$mono1"),
        "a second registration must reuse the instantiation, not emit \
         another:\n{module}"
    );
    crate::testkit::contents(&module, &[], &["@handler("]);

    // The ABI is the builtin's declared callback type — four strings in,
    // one response pointer out — because that is the one signature the C
    // runtime will ever call it with.
    assert!(
        module
            .contains("define internal i8* @handler$mono0(i8* %$p0, i8* %$p1, i8* %$p2, i8* %$p3)"),
        "the instantiation is emitted at the declared callback ABI:\n{module}"
    );
    // Once per registration, at that same type. `contains` would pass with
    // ONE correctly typed cast and a second at some other signature, which
    // is exactly the mismatch a C callback slot cannot survive.
    assert_eq!(
        module
            .matches("bitcast i8* (i8*, i8*, i8*, i8*)* @handler$mono0 to i8*")
            .count(),
        2,
        "every registration hands the runtime a pointer cast at the \
         declared ABI:\n{module}"
    );

    // [TESTING-COVERAGE-CODEGEN]: "the definition line counts as covered
    // when the body executes" — `gen_function` emits that bump INSIDE the
    // body it is lowering, and a specialised callback is a real function
    // too. It was emitted before `emit_at`, so it landed in whatever
    // function was open — `main`, at the `httpListen` registration call.
    // The handler then read as covered on a server that never served a
    // single request, and its emitted body carried no counter at all. A
    // coverage report that credits code nobody ran is the silent-wrong
    // class: it looks like evidence and is not.
    assert!(
        bumps(body_of(&module, "handler$mono0"), 1),
        "the emitted callback body must bump its own definition line:\n{module}"
    );
    assert!(
        !bumps(body_of(&module, "main"), 1),
        "registering a callback must not credit its body with having run:\n{module}"
    );

    // And the counter still EXISTS — a bump that moved nowhere would pass
    // both assertions above.
    crate::testkit::shows(&module, &["@__osp_cov_hits.1 = internal global i64 0"]);
}

/// A generic function whose whole body raises has no value to return. Made a
/// real function, past the expansion budget, it converted the placeholder `0`
/// to the return type: `bitcast i64 0 to i8*`, which LLVM refuses.
#[test]
fn a_generic_copy_that_only_raises_returns_nothing() {
    let helpers = crate::genfn::tests::fanout_helpers();
    let source = format!(
        "effect Halt {{ control abort stop: fn(string) -> never }}\n\
         fn leaf(x) = x\n{helpers}\
         fn halted<T>(why: string) -> T ! Halt = perform Halt.stop(why)\n\
         fn held(why: string) -> string = {{\n    handle Halt {{ stop msg => msg }}\n    \
         let warm = l8(\"z\")\n    \
         match halted<Option<any>>(why) {{ Some {{ value: _ }} => warm  None => \"none\" }}\n}}\n\
         print(held(\"why\"))\n"
    );
    let parsed = osprey_syntax::parse_program_for_path("raises.osp", &source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let ir = crate::compile_program(&parsed.program).expect("the program compiles");
    let mut lines = ir.lines();
    let copy = lines.find(|line| line.starts_with("define internal i8* @halted$mono"));
    let copy = copy.expect("past the budget the call reaches a copy");
    let symbol = copy.split(['@', '(']).nth(1).expect("a symbol");
    let body = body_of(&ir, symbol);
    assert!(!body.contains("i64 0 to i8*"), "{body}");
    assert_eq!(body.matches("\n  ret ").count(), 1, "one way out:\n{body}");
}
