//! Library exports are independent effect roots. [IOS-HOST-ABI]

use crate::check::check_program_exports;
use crate::check_program;

#[test]
fn omitted_foreign_totality_propagates_through_wrappers_and_aliases() -> Result<(), String> {
    use osprey_syntax::Flavor;
    for (source, flavor) in [
        ("extern fn wait_for_work() -> int\nextern fn read_ready() -> int ![]\nfn leaf() = wait_for_work()\nfn relay() = leaf()\nfn ready() = read_ready()\nfn aliased() = { let call = wait_for_work\n call() }\n", Flavor::Default),
        ("extern wait_for_work -> int\nextern read_ready -> int ![]\nleaf () = wait_for_work ()\nrelay () = leaf ()\nready () = read_ready ()\naliased () =\n    call = wait_for_work\n    call ()\n", Flavor::Ml),
        ("@extern\ndef wait_for_work() -> int: ...\n@requires()\n@extern\ndef read_ready() -> int: ...\ndef leaf():\n    return wait_for_work()\ndef relay():\n    return leaf()\ndef ready():\n    return read_ready()\ndef aliased():\n    call = wait_for_work\n    return call()\n", Flavor::Python),
    ] {
        let types = inferred_types(source, flavor);
        for name in ["leaf", "relay", "aliased"] {
            assert_eq!(types.function_effects.get(name).ok_or(name)?.operations, ["div"], "{flavor}: {name}");
        }
        assert!(types.function_effects.get("ready").ok_or("ready")?.operations.is_empty(), "{flavor}");
    }
    Ok(())
}

#[test]
fn an_empty_function_row_cannot_hide_foreign_divergence() {
    let source = "extern fn foreign_wait() -> int\nfn relay() = foreign_wait()\nfn bad() -> int ![] = relay()\nfn allowed() -> int ![div] = relay()\n";
    let parsed = osprey_syntax::parse_program(source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let errors = check_program(&parsed.program);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors
            .first()
            .is_some_and(|e| e.message.contains("`bad` terminates")),
        "{errors:?}"
    );
}

#[test]
fn a_timed_worker_owns_the_divergence_of_its_blocking_body() -> Result<(), String> {
    let source = "fn receive(ch: Channel<int>) = recv(ch)\nfn transmit(ch: Channel<int>) = send(ch, 41)\nfn schedule(ch: Channel<int>) = spawn(deadline: 10) receive(ch)\nfn joinWorker(fiber: Fiber<int>) = await(fiber)\n";
    let types = inferred_types(source, osprey_syntax::Flavor::Default);
    for name in ["receive", "transmit", "joinWorker"] {
        assert_eq!(
            types.function_effects.get(name).ok_or(name)?.operations,
            ["div"]
        );
    }
    assert_eq!(
        types
            .function_effects
            .get("schedule")
            .ok_or("schedule")?
            .operations,
        Vec::<String>::new()
    );
    Ok(())
}

/// [LSP-EFFECT-REQUIREMENTS] Expose the entry proof, not written upper bounds.
#[test]
fn published_effect_requirements_preserve_discharge_and_uncertainty() -> Result<(), String> {
    for (source, flavor) in REQUIREMENT_PROGRAMS {
        let types = inferred_types(source, flavor);
        for (name, operations, runtime, unresolved) in REQUIREMENT_EXPECTATIONS {
            let report = types.function_effects.get(name).ok_or(name)?;
            assert_eq!(report.operations, operations, "{flavor}: {name}");
            assert_eq!(report.runtime_builtins, runtime, "{flavor}: {name}");
            assert_eq!(report.unresolved_callbacks, unresolved, "{flavor}: {name}");
        }
    }
    Ok(())
}

const REQUIREMENT_EXPECTATIONS: [(&str, &[&str], &[&str], bool); 12] = [
    ("leaf", &["Read<int>.get"], &[], false),
    ("pair", &["Read<int>.get", "Read<string>.get"], &[], false),
    ("partial", &["Read<string>.get"], &[], false),
    ("forwarded", &["Read<int>.get"], &[], false),
    ("apply", &[], &[], true),
    ("known", &["Read<int>.get"], &[], false),
    ("arithmetic", &["Arith.overflow"], &[], false),
    ("safeArithmetic", &[], &[], false),
    ("printed", &[], &["print"], false),
    ("annotated", &[], &[], false),
    // [ERR-DEADLINE] integer descent is not structural: `div`; list descent is total.
    ("recursive", &["Read<int>.get", "div"], &[], false),
    ("walked", &["Read<int>.get"], &[], false),
];

const REQUIREMENT_PROGRAMS: [(&str, osprey_syntax::Flavor); 2] = [
    (
        r#"effect Read<T> { get: fn() -> T }
fn leaf() = perform Read<int>.get()
fn pair() = {
    let first = leaf()
    perform Read<string>.get()
}
fn partial() = {
    handle Read<int> { get => 42 }
    pair()
}
fn forwarded() = {
    handle Read<int> { get => perform Read<int>.get() }
    leaf()
}
fn apply(f) = f()
fn known() = apply(leaf)
fn arithmetic(x) = x + 1
fn safeArithmetic(x) = try arithmetic(x) ?: 0
fn printed() = print("hello")
fn annotated() -> int ![Read<int>] = 42
fn recursive(n) = if n == 0 { leaf() } else { recursive(wrapSub(n, 1)) }
fn walked(items) = match items {
    [] => leaf()
    [_, ...rest] => walked(rest)
}
"#,
        osprey_syntax::Flavor::Default,
    ),
    (
        r#"effect Read T
    get : Unit => T
leaf () = perform Read<int>.get ()
pair () =
    first = leaf ()
    perform Read<string>.get ()
partial () =
    handle Read<int>
        get => 42
    pair ()
forwarded () =
    handle Read<int>
        get => perform Read<int>.get ()
    leaf ()
apply f = f ()
known () = apply leaf
arithmetic x = x + 1
safeArithmetic x = try (arithmetic x) ?: 0
printed () = print "hello"
annotated : Unit -> int ![Read<int>]
annotated () = 42
recursive n = match n == 0
    true => leaf ()
    false => recursive (wrapSub n 1)

walked items = match items
    [] => leaf ()
    [_, ...rest] => walked rest
"#,
        osprey_syntax::Flavor::Ml,
    ),
];

/// [TYPE-RENDER-HOLES] Inference IDs are not source names; nominal names survive.
#[test]
fn published_effect_instances_never_expose_private_inference_names() -> Result<(), String> {
    for (source, flavor) in [
        (
            "effect Read<T> { get: fn() -> T }\ntype t123 = Tag\nfn generic() = perform Read.get()\nfn nominal() = perform Read<t123>.get()\n",
            osprey_syntax::Flavor::Default,
        ),
        (
            "effect Read T\n    get : Unit => T\ntype t123 = Tag\ngeneric () = perform Read.get ()\nnominal () = perform Read<t123>.get ()\n",
            osprey_syntax::Flavor::Ml,
        ),
    ] {
        let types = inferred_types(source, flavor);
        for (name, expected) in [("generic", "Read<_>.get"), ("nominal", "Read<t123>.get")] {
            let report = types.function_effects.get(name).ok_or(name)?;
            assert_eq!(report.operations, [expected], "{flavor}: {name}");
        }
    }
    Ok(())
}

/// Parses `source` in `flavor`, requires a clean check, and infers its types.
fn inferred_types(source: &str, flavor: osprey_syntax::Flavor) -> crate::ProgramTypes {
    let parsed = osprey_syntax::parse_program_with_flavor(source, flavor);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(
        check_program(&parsed.program),
        Vec::<crate::TypeError>::new()
    );
    crate::infer_program(&parsed.program)
}

fn program(source: &str) -> osprey_ast::Program {
    let parsed = osprey_syntax::parse_program(source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(
        check_program(&parsed.program),
        Vec::<crate::error::TypeError>::new()
    );
    parsed.program
}

#[test]
fn every_export_requires_its_own_handlers() {
    let p = program(
        "effect Alarm { ring: fn() -> int }\nfn ring() = perform Alarm.ring()\nfn relay() = ring()\nfn safe() = {\n    handle Alarm {\n        ring => 7\n    }\n    relay()\n}\n",
    );
    assert_eq!(
        check_program_exports(&p, &["safe"]),
        Vec::<crate::error::TypeError>::new()
    );
    let errors = check_program_exports(&p, &["ring", "relay", "safe"]);
    assert_eq!(errors.len(), 2, "{errors:?}");
    for name in ["ring", "relay"] {
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains(&format!("library export `{name}`"))
                    && e.message.contains("Alarm.ring")),
            "{errors:?}"
        );
    }
}

#[test]
fn missing_exports_are_reported_even_without_any_effects() {
    let p = program("fn answer() = 42\n");
    assert_eq!(
        check_program_exports(&p, &["answer"]),
        Vec::<crate::error::TypeError>::new()
    );
    let errors = check_program_exports(&p, &["missing"]);
    assert!(
        errors.iter().any(|e| e
            .message
            .contains("library export `missing` is not a defined function")),
        "{errors:?}"
    );
}

#[test]
fn exported_callbacks_with_unresolved_effects_are_rejected() {
    let p = program("effect Alarm { ring: fn() -> int }\nfn invoke(f) = f()\n");
    let errors = check_program_exports(&p, &["invoke"]);
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("library export `invoke`")
                && e.message
                    .contains("a callback is called whose effects depend on its caller")),
        "{errors:?}"
    );
}

#[test]
fn reactive_snapshots_preserve_escaped_callback_effects() {
    for (flavor, source) in [
        (
            osprey_syntax::Flavor::Default,
            "effect Audit { write: fn() -> int }\nlet cached = signalSnapshot(|| => || => perform Audit.write())\nprint(cached.value())\n",
        ),
        (
            osprey_syntax::Flavor::Ml,
            "effect Audit\n    write : Unit => int\ncached = signalSnapshot (\\() => \\() => perform Audit.write ())\nprint (cached.value ())\n",
        ),
    ] {
        let parsed = osprey_syntax::parse_program_with_flavor(source, flavor);
        assert!(parsed.errors.is_empty(), "{flavor:?}: {:?}", parsed.errors);
        let errors = check_program(&parsed.program);
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("Audit.write")
                    && error.message.contains("Nothing handles")),
            "{flavor:?}: {errors:?}"
        );
    }
}

#[test]
fn dependency_analysis_rejects_invalid_staging_before_reporting() {
    let source = "static effect Signal { read: fn() -> int }\nfn work() = { handle Signal { read => 42 }\nperform Signal.read() }\n";
    let parsed = osprey_syntax::parse_program_with_flavor(source, osprey_syntax::Flavor::Default);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let report = crate::signal_dependencies(&parsed.program);
    assert!(report.is_err_and(|errors| {
        errors
            .iter()
            .any(|error| error.message.contains("Signal") && error.message.contains("static"))
    }));
}

#[test]
fn unresolved_generic_signal_metadata_keeps_an_unknown_remainder() {
    let source = "static effect Signal<T> { read: fn(T) -> T }\nfn generic(value) = perform Signal.read(value)\nfn dependencies(value) = signalDependencies(|| => generic(value))\n";
    let parsed = osprey_syntax::parse_program_with_flavor(source, osprey_syntax::Flavor::Default);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let report = crate::signal_dependencies(&parsed.program).expect("valid generic signal source");
    assert!(
        report
            .get("generic")
            .is_some_and(|operations| operations.iter().any(|operation| operation == "<unknown>")),
        "{report:?}"
    );
}

#[test]
fn static_snapshot_callables_never_capture_the_construction_handler_silently() {
    for (flavor, source) in [
        (
            osprey_syntax::Flavor::Default,
            "static effect Signal { read: fn() -> int }\nfn count() = perform Signal.read()\nlet cached = { handle static Signal { read => 1 }\nsignalSnapshot(|| => || => count()) }\nlet answer = { handle static Signal { read => 2 }\ncached.value() }\nprint(answer)\n",
        ),
        (
            osprey_syntax::Flavor::Ml,
            "static effect Signal\n    read : Unit => int\ncount () = perform Signal.read ()\ncached =\n    handle static Signal\n        read => 1\n    signalSnapshot (\\() => \\() => count ())\nanswer =\n    handle static Signal\n        read => 2\n    cached.value ()\nprint answer\n",
        ),
    ] {
        assert_snapshot_rejected(flavor, source);
    }
}

#[test]
fn static_snapshot_iterators_never_capture_the_construction_handler_silently() {
    for (flavor, source) in [
        (
            osprey_syntax::Flavor::Default,
            "static effect Signal { read: fn() -> int }\nfn answers(work) = { handle static Signal { read => 1 }\nwork() }\nlet deferred = answers(|| => map(range(0, 2), fn(_i) => perform Signal.read()))\nprint(length(toList(deferred)))\n",
        ),
        (
            osprey_syntax::Flavor::Ml,
            "static effect Signal\n    read : Unit => int\nanswers work =\n    handle static Signal\n        read => 1\n    work ()\ndeferred = answers (\\() => range 0 2 |> map (\\_i => perform Signal.read ()))\nprint (length (toList deferred))\n",
        ),
        (
            osprey_syntax::Flavor::Python,
            "@static_effect\nclass Signal:\n    def read() -> int: ...\n@static_handler(Signal)\nclass answers:\n    def read():\n        return 1\ndef deferred():\n    return map(range(0, 2), lambda _i: perform(Signal.read()))\nvalues = answers(deferred)\nprint(len(toList(values)))\n",
        ),
        (
            osprey_syntax::Flavor::Default,
            "static effect Signal { read: fn() -> int }\nlet cached = { handle static Signal { read => 1 }\nsignalSnapshot(|| => range(0, 2) |> map(fn(_i) => perform Signal.read())) }\nlet values = { handle static Signal { read => 2 }\ncached.value |> toList() }\nprint(length(values))\n",
        ),
        (
            osprey_syntax::Flavor::Ml,
            "static effect Signal\n    read : Unit => int\ncached =\n    handle static Signal\n        read => 1\n    signalSnapshot (\\() => range 0 2 |> map (\\_i => perform Signal.read ()))\nvalues =\n    handle static Signal\n        read => 2\n    cached.value |> toList\nprint (length values)\n",
        ),
    ] {
        assert_snapshot_rejected(flavor, source);
    }
}

fn assert_snapshot_rejected(flavor: osprey_syntax::Flavor, source: &str) {
    let parsed = osprey_syntax::parse_program_with_flavor(source, flavor);
    assert!(parsed.errors.is_empty(), "{flavor:?}: {:?}", parsed.errors);
    let errors = check_program(&parsed.program);
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("Signal.read")
                && error.message.contains("invocation-time specialization")
                && error.position.is_some()),
        "{flavor:?}: {errors:?}"
    );
}

/// [ERR-DEADLINE] A name a parameter or local shadows is not a self-call, so
/// `named` and `hidden` stay total; a dotted `n.dotted()` (ML: `n |> dotted`)
/// is one, so it carries `div` like the direct `again`.
#[test]
fn shadowed_names_are_not_self_calls_and_dotted_calls_are() -> Result<(), String> {
    use osprey_syntax::Flavor;
    for (source, flavor) in [
        ("fn named(named: int) -> int = match named {\n  0 => 0\n  _ => named\n}\nfn hidden(n: int) -> int = {\n  let hidden = fn(x) => x\n  hidden(n)\n}\nfn dotted(n: int) -> int = n.dotted()\nfn again(n: int) -> int = again(n)\n", Flavor::Default),
        ("named : int -> int\nnamed named = match named\n    0 => 0\n    _ => named\nhidden : int -> int\nhidden n =\n    hidden = \\x => x\n    hidden n\ndotted : int -> int\ndotted n = n |> dotted\nagain : int -> int\nagain n = again n\n", Flavor::Ml),
    ] {
        let types = inferred_types(source, flavor);
        for (name, diverges) in [("named", false), ("hidden", false), ("dotted", true), ("again", true)] {
            let operations = &types.function_effects.get(name).ok_or(name)?.operations;
            assert_eq!(operations.iter().any(|op| op == "div"), diverges, "{flavor}: {name} {operations:?}");
        }
    }
    Ok(())
}
