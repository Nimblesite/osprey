//! Pi11 #4 LSP diagnostic tests: `DaemonToken`, `GpuBackend.fail`,
//! `DeadlineExceeded`, `control abort` non-`never`, and `unused-result` across
//! Default, ML, Python, and TypeScript, asserting severity, exact span, and remedy.

use super::*;

const U16: PositionEncoding = PositionEncoding::Utf16;
const DEF: &str = "file:///error_model_extra.osp";
const ML: &str = "file:///error_model_extra.ospml";
const PY: &str = "file:///error_model_extra.py";
const TS: &str = "file:///error_model_extra.ts";

fn find_diag_at(
    uri: &str,
    source: &str,
    severity: Severity,
    code: &str,
    line: u32,
    needles: &[&str],
) -> Diagnostic {
    let diags = compute(source, uri, U16);
    let found = diags
        .iter()
        .find(|d| {
            d.severity == severity
                && d.code.as_deref() == Some(code)
                && needles.iter().all(|needle| d.message.contains(needle))
        })
        .cloned()
        .unwrap_or_else(|| {
            panic!("{uri}: missing `{code}` ({severity:?}) matching {needles:?}; got {diags:?}")
        });
    assert_eq!(found.source.as_deref(), Some("osprey"), "{uri}: {found:?}");
    let (sl, sc, el, ec) = found.range;
    assert_eq!((sl, el), (line, line), "{uri}: wrong line in {found:?}");
    assert!(ec > sc, "{uri}: empty span in {found:?}");
    found
}

pub(super) fn assert_diag_at(
    uri: &str,
    source: &str,
    severity: Severity,
    code: &str,
    line: u32,
    needles: &[&str],
) {
    drop(find_diag_at(uri, source, severity, code, line, needles));
}

/// The arm is advice, reported once, and the file has no error ([ERR-MATCH]).
pub(super) fn assert_implicit_failure_at(uri: &str, source: &str, line: u32, needles: &[&str]) {
    assert_diag_at(
        uri,
        source,
        Severity::Warning,
        "implicit-failure",
        line,
        needles,
    );
    let diags = compute(source, uri, U16);
    let reported = diags
        .iter()
        .filter(|d| d.code.as_deref() == Some("implicit-failure"));
    assert_eq!(reported.count(), 1, "{uri}: {diags:?}");
    assert_clean(uri, source);
}

fn assert_clean(uri: &str, source: &str) {
    let diags = compute(source, uri, U16);
    assert!(
        diags.iter().all(|d| d.severity != Severity::Error),
        "{uri}: unexpected error diagnostics: {diags:?}"
    );
}

#[test]
fn daemon_token_forging_bad_main_and_nested_spawn_rejected_in_lsp() {
    assert_diag_at(
        DEF,
        "type DaemonToken = Fake\nfn main() = print(\"hi\")\n",
        Severity::Error,
        "type-error",
        0,
        &["DaemonToken", "built-in type", "Rename this type"],
    );
    assert_diag_at(
        ML,
        "type DaemonToken = Fake\nmain () = print \"hi\"\n",
        Severity::Error,
        "type-error",
        0,
        &["DaemonToken", "built-in type", "Rename this type"],
    );
    assert_diag_at(
        DEF,
        "extern fn forge() -> DaemonToken ![]\nfn main() = print(\"hi\")\n",
        Severity::Error,
        "type-error",
        0,
        &["extern", "DaemonToken", "Pass the token down from `main`"],
    );
    assert_diag_at(
        DEF,
        "fn spin(n: int) -> int = spin(n)\nfn main(daemon: DaemonToken) = {\n    let f = spawn { spawnDaemon(daemon) spin(0) }\n    let _ = await(f)\n}\n",
        Severity::Error,
        "type-error",
        2,
        &["This `spawn` body may run forever", "spawnDaemon(daemon)"],
    );
    assert_clean(
        DEF,
        "fn spin(n: int) -> int = spin(n)\nfn main(daemon: DaemonToken) = {\n    let s = spawnDaemon(daemon) spin(0)\n    print(\"${fiberDone(s)}\")\n}\n",
    );
}

#[test]
fn gpu_backend_fail_unhandled_at_entry_and_spawn_rejected_in_lsp() {
    let entry_cases = [
        (
            DEF,
            "fn main() = {\n    let _ = match toGpu([1]) {\n        Success { value: b } => gpuMap(b, fn(x) => wrapAdd(x, 1))\n        Error { message: _ } => Error { message: ArithFault { kind: Overflow } }\n    }\n}\n",
            1,
        ),
        (
            ML,
            "main () =\n    _ = match toGpu [1]\n        Success b => gpuMap (b, \\x => wrapAdd (x, 1))\n        Error _ => Error(message = ArithFault(kind = Overflow))\n",
            1,
        ),
        (
            PY,
            "# osprey: flavor=python\ndef main():\n    match toGpu([1]):\n        case Success(value=b):\n            _ = gpuMap(b, lambda x: wrapAdd(x, 1))\n        case Error:\n            pass\n",
            2,
        ),
    ];
    for (uri, source, line) in entry_cases {
        assert_diag_at(
            uri,
            source,
            Severity::Error,
            "type-error",
            line,
            &["Nothing handles `GpuBackend.fail`"],
        );
    }
    assert_clean(
        DEF,
        "fn main() = {\n    handle GpuBackend { fail fault => print(fault.message) }\n    let _ = match toGpu([1]) {\n        Success { value: b } => match gpuMap(b, fn(x) => wrapAdd(x, 1)) {\n            Success { value: _ } => 0\n            Error { message: _ } => 1\n        }\n        Error { message: _ } => 2\n    }\n}\n",
    );
}

#[test]
fn deadline_exceeded_result_requires_explicit_match_in_all_flavors() {
    let cases = [
        (
            DEF,
            "fn run() -> int = {\n    let f = spawn(deadline: 50) 1\n    match await(f) {\n        Success { value } => value\n        _ => 0\n    }\n}\n",
            "implicit-failure",
            4,
            &["Error", "Match the failure explicitly"],
        ),
        (
            ML,
            "run () =\n    f = spawn (deadline: 50) 1\n    match await f\n        Success value => value\n        _ => 0\n",
            "implicit-failure",
            4,
            &["Error", "Match the failure explicitly"],
        ),
        (
            PY,
            "# osprey: flavor=python\ndef run() -> int:\n    f = spawn(lambda: 1, deadline=50)\n    match await_fiber(f):\n        case Success(value=v):\n            return v\n        case _:\n            return 0\n",
            "implicit-failure",
            6,
            &["Error", "Match the failure explicitly"],
        ),
        (
            TS,
            "// osprey: flavor=typescript\nfunction run(): int {\n  const f = spawn(() => 1, { deadline: 50 });\n  const r = awaitFiber(f);\n  switch (r.kind) {\n    case \"success\": return r.value;\n    default: return 0;\n  }\n}\n",
            "syntax-error",
            6,
            &["default", "List every `kind`"],
        ),
    ];
    for (uri, source, code, line, needles) in cases {
        match code {
            "implicit-failure" => assert_implicit_failure_at(uri, source, line, needles),
            _ => assert_diag_at(uri, source, Severity::Error, code, line, needles),
        }
    }
    for (uri, source) in [
        (
            DEF,
            "fn run() -> int = match await(spawn(deadline: 50) 1) {\n    Success { value } => value\n    Error { message: DeadlineExceeded } => 0\n}\n",
        ),
        (
            PY,
            "# osprey: flavor=python\ndef run() -> int:\n    match await_fiber(spawn(lambda: 1, deadline=50)):\n        case Success(value=v):\n            return v\n        case Error(message=DeadlineExceeded()):\n            return 0\n",
        ),
        (
            TS,
            "// osprey: flavor=typescript\nfunction run(): int {\n  const r = awaitFiber(spawn(() => 1, { deadline: 50 }));\n  switch (r.kind) {\n    case \"success\": return r.value;\n    case \"error\": return 0;\n  }\n}\n",
        ),
    ] {
        assert_clean(uri, source);
    }
}

#[test]
fn control_abort_non_never_return_rejected_in_all_four_flavors() {
    let cases = [
        (DEF, "effect Bail {\n    control abort stop: fn(string) -> int\n}\n", 1),
        (ML, "effect Bail\n    control abort stop : string => int\n", 1),
        (
            PY,
            "# osprey: flavor=python\n@effect\nclass Bail:\n    @control\n    @abort\n    def stop(msg: str) -> int: ...\n",
            5,
        ),
        (
            TS,
            "// osprey: flavor=typescript\ninterface Bail extends Effect {\n  stop(msg: string): Abort<int>;\n}\n",
            2,
        ),
    ];
    for (uri, source, line) in cases {
        assert_diag_at(
            uri,
            source,
            Severity::Error,
            "type-error",
            line,
            &["declared `abort`", "Declare its result `never`"],
        );
    }
}

fn assert_unused_result_suite(
    uri: &str,
    source: &str,
    lines: (u32, u32, u32),
    payload_needle: &str,
    expected_range: (u32, u32, u32, u32),
) {
    assert_diag_at(
        uri,
        source,
        Severity::Warning,
        "unused-result",
        lines.0,
        &["Result `r`"],
    );
    assert_diag_at(
        uri,
        source,
        Severity::Warning,
        "unused-result",
        lines.1,
        &["Result `saved`"],
    );
    let payload = find_diag_at(
        uri,
        source,
        Severity::Warning,
        "unused-result",
        lines.2,
        &[payload_needle],
    );
    assert_eq!(payload.range, expected_range);
}

#[test]
fn unused_result_parameter_binding_and_failure_payload_in_all_four_flavors() {
    let def_src = "fn ignore(r: Result<int, string>) -> int = 0\nfn check() -> int = {\n    print(\"bad\")\n    let saved = parseInt(\"bad\")\n    match parseInt(\"bad\") {\n        Success { value } => value\n        Error { message: msg } => 0\n    }\n}\nlet out = wrapAdd(ignore(parseInt(\"1\")), check())\n";
    assert_unused_result_suite(
        DEF,
        def_src,
        (0, 3, 6),
        "failure payload `msg`",
        (6, 25, 6, 28),
    );

    let ml_src = "ignore (r: Result<int, string>) = 0\ncheck () =\n    print \"bad\"\n    saved = parseInt \"bad\"\n    match parseInt \"bad\"\n        Success value => value\n        Error(message = msg) => 0\nout = wrapAdd (ignore (parseInt \"1\"), check ())\n";
    assert_unused_result_suite(
        ML,
        ml_src,
        (0, 3, 6),
        "failure payload `msg`",
        (6, 24, 6, 27),
    );

    let py_src = "# osprey: flavor=python\ndef ignore(r: Result[int, str]) -> int:\n    return 0\ndef check() -> int:\n    print(\"bad\")\n    saved = parseInt(\"bad\")\n    match parseInt(\"bad\"):\n        case Success(value=v):\n            return v\n        case Error(message=e):\n            return 0\nout = wrapAdd(ignore(parseInt(\"1\")), check())\n";
    assert_unused_result_suite(PY, py_src, (1, 5, 9), "failure payload `e`", (9, 27, 9, 28));

    let ts_src = "// osprey: flavor=typescript\nfunction ignore(r: Result<int, string>): int {\n  return 0;\n}\nfunction check(): int {\n  print(\"bad\");\n  const saved = parseInt(\"bad\");\n  const r = parseInt(\"bad\");\n  switch (r.kind) {\n    case \"success\": return r.value;\n    case \"error\": { const msg = r.error; return 0; }\n  }\n}\nconst out = wrapAdd(ignore(parseInt(\"1\")), check());\n";
    assert_unused_result_suite(
        TS,
        ts_src,
        (1, 6, 10),
        "failure payload `msg`",
        (10, 26, 10, 29),
    );

    // Deliberate discard forms produce zero unused-result diagnostics.
    let clean_ts = "// osprey: flavor=typescript\nfunction a(r: Result<int, string>): int {\n  switch (r.kind) {\n    case \"success\": return r.value;\n    case \"error\": return 0;\n  }\n}\nfunction b(r: Result<int, string>): int {\n  switch (r.kind) {\n    case \"success\": return r.value;\n    case \"error\": { const _ = r.error; return 0; }\n  }\n}\nconst out = wrapAdd(a(parseInt(\"1\")), b(parseInt(\"1\")));\n";
    let clean_diags = compute(clean_ts, TS, U16);
    assert!(
        clean_diags
            .iter()
            .all(|d| d.code.as_deref() != Some("unused-result")),
        "unexpected unused-result in deliberate discard: {clean_diags:?}"
    );
}

/// [ERROR-RESULT-DISCARD]: a `Result` dropped bare or through `_` is a compile
/// error in every flavor, as in v0.40.2, pointing at each discard.
#[test]
fn discarded_result_is_an_error_bare_or_through_underscore_in_all_four_flavors() {
    let cases = [
        (DEF, "fn check() -> int = {\n    parseInt(\"bad\")\n    let _ = parseInt(\"bad\")\n    0\n}\nlet out = check()\n", [1, 2]),
        (ML, "check () =\n    parseInt \"bad\"\n    _ = parseInt \"bad\"\n    0\nout = check ()\n", [1, 2]),
        (PY, "# osprey: flavor=python\ndef check() -> int:\n    parseInt(\"bad\")\n    _ = parseInt(\"bad\")\n    return 0\nout = check()\n", [2, 3]),
        (TS, "// osprey: flavor=typescript\nfunction check(): int {\n  parseInt(\"bad\");\n  const _ = parseInt(\"bad\");\n  return 0;\n}\nconst out = check();\n", [2, 3]),
    ];
    for (uri, source, lines) in cases {
        let diags = compute(source, uri, U16);
        let found: Vec<u32> = diags
            .iter()
            .filter(|d| d.severity == Severity::Error && d.message.contains("is thrown away"))
            .map(|d| {
                assert_eq!(d.code.as_deref(), Some("type-error"), "{uri}: {d:?}");
                assert!(
                    d.message.contains("Handle it with `match` or `?:`"),
                    "{uri}: {d:?}"
                );
                d.range.0
            })
            .collect();
        assert_eq!(found, lines, "{uri}: {diags:?}");
        assert!(
            diags
                .iter()
                .all(|d| d.code.as_deref() != Some("unused-result")),
            "{uri}: a discard is an error, never the lint: {diags:?}"
        );
    }
}
