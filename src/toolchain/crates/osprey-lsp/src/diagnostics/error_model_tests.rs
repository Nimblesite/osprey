//! [ERR-MODEL-SEVEN] L110: end-to-end LSP diagnostic tests covering multishot
//! rejection, explicit `Error` matching, capability escape, forbidden
//! boundary effects, and sealed `Arith` across every flavor supporting each
//! surface, asserting severity, exact source span, and remedy text.

use super::error_model_extra_tests::{assert_diag_at, assert_implicit_failure_at};
use super::*;

const U16: PositionEncoding = PositionEncoding::Utf16;
const DEF: &str = "file:///error_model.osp";
const ML: &str = "file:///error_model.ospml";
const PY: &str = "file:///error_model.py";
const TS: &str = "file:///error_model.ts";
const DART: &str = "file:///error_model.dart";

fn assert_error_at(uri: &str, source: &str, code: &str, line: u32, needles: &[&str]) {
    assert_diag_at(uri, source, Severity::Error, code, line, needles);
}

// 1. Multishot rejection ([MULTI-DEFERRED], [MULTI-HANDLE])

#[test]
fn multishot_declarations_rejected_in_all_effect_flavors() {
    let cases = [
        (DEF, "effect Choice {\n    control many pick: fn(int) -> int\n    replayable count: fn() -> int\n}\n", 1, 2),
        (ML, "effect Choice\n    control many pick : int => int\n    replayable count : Unit => int\n", 1, 2),
        (PY, "# osprey: flavor=python\n@effect\nclass Choice:\n    @control\n    @many\n    def pick(option: int) -> int: ...\n    @replayable\n    def count() -> int: ...\n", 5, 7),
        (TS, "// osprey: flavor=typescript\ninterface Choice extends Effect {\n  pick(option: int): Many<int>;\n  count(): Replayable<int>;\n}\n", 2, 3),
    ];
    for (uri, source, many_line, replay_line) in cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            many_line,
            &[
                "many",
                "multishot continuations are not supported",
                "Remove `many`",
                "control",
            ],
        );
        assert_error_at(
            uri,
            source,
            "type-error",
            replay_line,
            &[
                "replayable",
                "multishot continuations",
                "Remove `replayable`",
            ],
        );
    }
}

#[test]
fn multishot_once_resuming_twice_and_abort_resuming_rejected_in_all_effect_flavors() {
    let once_cases = [
        (DEF, "effect Choice { control once pick: fn() -> int }\nfn run() -> int = {\n    handle Choice {\n        pick => wrapAdd(resume(1), resume(2))\n    }\n    perform Choice.pick()\n}\n", 3),
        (ML, "effect Choice\n    control once pick : Unit => int\nrun () =\n    handle Choice\n        pick => wrapAdd (resume 1) (resume 2)\n    perform Choice.pick ()\n", 4),
        (PY, "# osprey: flavor=python\n@effect\nclass Choice:\n    @control\n    def pick() -> int: ...\n@handler(Choice)\nclass both:\n    def pick():\n        return wrapAdd(resume(1), resume(2))\n", 7),
        (TS, "// osprey: flavor=typescript\ninterface Choice extends Effect { pick(): Control<int>; }\nfunction run(): int {\n  return handle<Choice>({\n    pick: () => wrapAdd(resume(1), resume(2)),\n  }, () => perform<Choice>().pick());\n}\n", 4),
    ];
    for (uri, source, line) in once_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["resume more than once", "resume at most once"],
        );
    }
    let abort_cases = [
        (DEF, "effect Fail { control abort fail: fn(string) -> never }\nfn run() -> int = {\n    handle Fail {\n        fail _ => resume(0)\n    }\n    perform Fail.fail(\"bad\")\n}\n", 3),
        (ML, "effect Fail\n    control abort fail : string => never\nrun () =\n    handle Fail\n        fail _ => resume 0\n    perform Fail.fail \"bad\"\n", 4),
        (PY, "# osprey: flavor=python\n@effect\nclass Fail:\n    @control\n    @abort\n    def fail(msg: str) -> never: ...\n@handler(Fail)\nclass bad:\n    def fail(msg):\n        return resume(0)\n", 8),
        (TS, "// osprey: flavor=typescript\ninterface Fail extends Effect { fail(msg: string): Abort<never>; }\nfunction run(): int {\n  return handle<Fail>({\n    fail: (_m) => resume(0),\n  }, () => perform<Fail>().fail(\"bad\"));\n}\n", 4),
    ];
    for (uri, source, line) in abort_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["declared `abort`", "Return the answer from the arm instead"],
        );
    }
}

// 2. Explicit Error matching ([ERR-MATCH], [ERR-MODEL-GAPS-PATTERN])

#[test]
fn implicit_failure_arms_warn_and_uncovered_failures_are_errors() {
    let wildcard_cases = [
        (DEF, "fn read(r: Result<int, string>) -> int = match r {\n    Success { value } => value\n    _ => 0\n}\n", "implicit-failure", 2, "Error", "Match the failure explicitly"),
        (DEF, "fn read(r: Result<int, string>) -> int = match r {\n    Success { value } => value\n    Error => 0\n}\n", "implicit-failure", 2, "can catch `Error { message: _ }`", "Match the failure explicitly"),
        (ML, "read (r: Result<int, string>) = match r\n    Success value => value\n    _ => 0\n", "implicit-failure", 2, "Error", "Match the failure explicitly"),
        (PY, "# osprey: flavor=python\ndef read(r: Result[int, str]) -> int:\n    match r:\n        case Success(value=v):\n            return v\n        case _:\n            return 0\n", "implicit-failure", 5, "Error", "Match the failure explicitly"),
        (TS, "// osprey: flavor=typescript\nfunction read(r: Result<int, string>): int {\n  switch (r.kind) {\n    case \"success\": return r.value;\n    default: return 0;\n  }\n}\n", "syntax-error", 4, "default", "List every `kind` with its own `case`."),
    ];
    for (uri, source, code, line, issue, remedy) in wildcard_cases {
        match code {
            "implicit-failure" => assert_implicit_failure_at(uri, source, line, &[issue, remedy]),
            _ => assert_error_at(uri, source, code, line, &[issue, remedy]),
        }
    }
    let union_cases = [
        (DEF, "type LoadErr = NotFound | Timeout\nfn read(r: Result<int, LoadErr>) -> int = match r {\n    Success { value } => value\n    Error { message: NotFound } => 1\n    Error { message: _ } => 2\n}\n", 4, "Timeout", "Name each reachable case"),
        (ML, "type LoadErr = NotFound | Timeout\nread (r: Result<int, LoadErr>) = match r\n    Success value => value\n    Error(message = NotFound) => 1\n    Error _ => 2\n", 4, "Timeout", "Name each reachable case"),
        (PY, "# osprey: flavor=python\n@union\nclass LoadErr:\n    class NotFound:\n        pass\n    class Timeout:\n        pass\ndef read(r: Result[int, LoadErr]) -> int:\n    match r:\n        case Success(value=v):\n            return v\n        case Error(message=NotFound()):\n            return 1\n        case Error:\n            return 2\n", 13, "Timeout", "Name each reachable case"),
        (TS, "// osprey: flavor=typescript\ntype LoadErr = { kind: \"notFound\" } | { kind: \"timeout\" };\nfunction describe(error: LoadErr): int {\n  switch (error.kind) {\n    case \"notFound\": return 1;\n  }\n}\nfunction read(r: Result<int, LoadErr>): int {\n  switch (r.kind) {\n    case \"success\": return r.value;\n    case \"error\": return describe(r.error);\n  }\n}\n", 3, "Timeout", "has no arm for"),
    ];
    for (uri, source, line, issue, remedy) in union_cases {
        match remedy {
            "has no arm for" => assert_error_at(uri, source, "type-error", line, &[issue, remedy]),
            _ => assert_implicit_failure_at(uri, source, line, &[issue, remedy]),
        }
    }
}

// 3. Capability escape ([EFFECTS-INSTANCE])

#[test]
fn capability_escape_and_standalone_instance_rejected_in_default_and_ml() {
    let cases = [
        (DEF, "effect Log { write: fn(string) -> Unit }\nfn leak() = {\n    handle Log as cap { write _ => print(\"\") }\n    cap\n}\n", 2, "cap", "escapes the `handle`"),
        (ML, "effect Log\n    write : string => Unit\nleak () =\n    handle Log as cap\n        write _ => print \"\"\n    cap\n", 3, "cap", "escapes the `handle`"),
        (DEF, "effect Log { write: fn(string) -> Unit }\nfn leakClosure() = {\n    handle Log as cap { write _ => print(\"\") }\n    fn() => perform cap.write(\"hi\")\n}\n", 3, "cap", "escapes the `handle`"),
        (ML, "effect Log\n    write : string => Unit\nleakClosure () =\n    handle Log as cap\n        write _ => print \"\"\n    \\() => perform cap.write \"hi\"\n", 5, "cap", "escapes the `handle`"),
        (DEF, "effect Log { write: fn(string) -> Unit }\nfn leakSpawn() -> int = {\n    handle Log as cap { write _ => print(\"\") }\n    let f = spawn {\n        perform cap.write(\"hi\")\n        1\n    }\n    await(f)\n}\n", 4, "cap", "runs outside the `handle`"),
        (ML, "effect Log\n    write : string => Unit\nleakSpawn () =\n    handle Log as cap\n        write _ => print \"\"\n    f = spawn\n        perform cap.write \"hi\"\n        1\n    await f\n", 6, "cap", "runs outside the `handle`"),
        (DEF, "effect Log { write: fn(string) -> Unit }\nfn leakMut() -> int = {\n    handle Log as cap { write _ => print(\"\") }\n    mut saved = cap\n    0\n}\n", 3, "cap", "must not outlive its `handle`"),
        (DEF, "effect Log { write: fn(string) -> Unit }\nfn leakSend(ch: Channel<fn() -> Unit>) -> Unit = {\n    handle Log as cap { write _ => print(\"\") }\n    send(ch, fn() => perform cap.write(\"hi\"))\n}\n", 3, "cap", "channel `send`"),
        (DEF, "effect Log { write: fn(string) -> Unit }\nfn leakCb() -> Unit = {\n    handle Log as cap { write _ => print(\"\") }\n    let _ = httpListen(0, fn(_m, _p, _h, _b) => {\n        perform cap.write(\"hi\")\n        HttpResponse { status: 200, headers: \"\", body: \"ok\" }\n    })\n}\n", 3, "cap", "C callback"),
    ];
    for (uri, source, line, issue, remedy) in cases {
        assert_error_at(uri, source, "type-error", line, &[issue, remedy]);
    }
    assert_error_at(DEF, "effect Log { write: fn(string) -> Unit }\nfn bad() = {\n    let c = instance Log\n    0\n}\n", "syntax-error", 2, &["instance", "Check for"]);
    assert_error_at(
        ML,
        "effect Log\n    write : string => Unit\nbad () =\n    c = instance Log\n    0\n",
        "type-error",
        3,
        &["instance"],
    );
    assert_error_at(ML, "effect Log\n    write : string => Unit\nh = handler Log as audit\n    write m => print m\n", "syntax-error", 2, &["handler value cannot name a capability"]);
}

// 4. Forbidden boundary effects ([EFFECTS-FINALLY-TOTAL], [ERR-FIBER])

#[test]
fn finally_control_and_div_rejected_including_through_calls() {
    let control_cases = [
        (DEF, "effect Ask { control ask: fn() -> int }\neffect Log { note: fn(string) -> Unit }\nfn helper() -> int = perform Ask.ask()\nfn guarded() -> Unit = {\n    handle Log {\n        note _ => print(\"\")\n        finally => print(toString(helper()))\n    }\n    perform Log.note(\"ok\")\n}\n", 6),
        (ML, "effect Ask\n    control ask : Unit => int\neffect Log\n    note : string => Unit\nhelper () = perform Ask.ask ()\nguarded () =\n    handle Log\n        note _ => print \"\"\n        finally => print (toString (helper ()))\n    perform Log.note \"ok\"\n", 8),
        (TS, "// osprey: flavor=typescript\ninterface Ask extends Effect { ask(): Control<int>; }\ninterface Log extends Effect { note(line: string): void; }\nfunction helper(): int { return perform<Ask>().ask(); }\nfunction guarded(): void {\n  return handle<Log>({\n    note: (line) => { print(line); },\n    finally: () => { print(toString(helper())); },\n  }, () => perform<Log>().note(\"ok\"));\n}\n", 7),
        (DEF, "effect Ask { control ask: fn() -> int }\nfn helper() -> int = perform Ask.ask()\nfn guarded() = try {\n    1 + 2\n} finally {\n    print(toString(helper()))\n}\n", 4),
        (ML, "effect Ask\n    control ask : Unit => int\nhelper () = perform Ask.ask ()\nguarded () =\n    try\n        1 + 2\n    finally\n        print (toString (helper ()))\n", 6),
    ];
    for (uri, source, line) in control_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["finally", "Ask.ask", "Handle `Ask`"],
        );
    }
    let div_cases = [
        (DEF, "effect Log { note: fn(string) -> Unit }\nfn spin(n: int) -> int = spin(n)\nfn guarded() -> Unit = {\n    handle Log {\n        note _ => print(\"\")\n        finally => print(toString(spin(1)))\n    }\n    perform Log.note(\"ok\")\n}\n", 5),
        (ML, "effect Log\n    note : string => Unit\nspin n = spin n\nguarded () =\n    handle Log\n        note _ => print \"\"\n        finally => print (toString (spin 1))\n    perform Log.note \"ok\"\n", 6),
        (TS, "// osprey: flavor=typescript\ninterface Log extends Effect { note(line: string): void; }\nfunction spin(n: int): int { return spin(n); }\nfunction guarded(): void {\n  return handle<Log>({\n    note: (line) => { print(line); },\n    finally: () => { print(toString(spin(1))); },\n  }, () => perform<Log>().note(\"ok\"));\n}\n", 6),
    ];
    for (uri, source, line) in div_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["finally", "may run forever", "Move that work"],
        );
    }
}

#[test]
fn spawn_and_c_callback_control_rejected_with_exact_spans_in_all_effect_flavors() {
    let spawn_cases = [
        (DEF, "effect Ask { control ask: fn() -> int }\nfn asked() -> int = {\n    let f = spawn { perform Ask.ask() }\n    await(f)\n}\n", 2),
        (ML, "effect Ask\n    control ask : Unit => int\nasked () =\n    f = spawn (perform Ask.ask ())\n    await f\n", 3),
        (PY, "# osprey: flavor=python\n@effect\nclass Ask:\n    @control\n    def ask() -> int: ...\ndef asked():\n    return await_fiber(spawn(lambda: perform(Ask.ask())))\n", 6),
        (TS, "// osprey: flavor=typescript\ninterface Ask extends Effect { ask(): Control<int>; }\nfunction asked(): int {\n  return awaitFiber(spawn(() => perform<Ask>().ask()));\n}\n", 3),
    ];
    for (uri, source, line) in spawn_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["spawn", "Ask.ask", "Handle `Ask`"],
        );
    }
    let cb_cases = [
        (DEF, "effect Ask { control ask: fn() -> int }\nfn onReq(_m: string, _p: string, _h: string, _b: string) -> HttpResponse = {\n    let _ = perform Ask.ask()\n    HttpResponse { status: 200, headers: \"\", body: \"ok\" }\n}\nfn main() -> Unit = {\n    let _ = httpListen(0, onReq)\n}\n", 6),
        (ML, "effect Ask\n    control ask : Unit => int\nonReq (_m: string, _p: string, _h: string, _b: string) =\n    _ = perform Ask.ask ()\n    HttpResponse(status = 200, headers = \"\", body = \"ok\")\nmain () =\n    _ = httpListen 0 onReq\n", 6),
        (PY, "# osprey: flavor=python\nfrom typing import Callable\n@effect\nclass Ask:\n    @control\n    def ask() -> int: ...\n@extern\ndef reg(cb: Callable[[int], int]) -> int: ...\ndef asking(n: int) -> int:\n    return wrapAdd(n, perform(Ask.ask()))\ndef main() -> int:\n    return reg(asking)\n", 11),
        (TS, "// osprey: flavor=typescript\ninterface Ask extends Effect { ask(): Control<int>; }\nfunction main(): Unit {\n  const _ = httpListen(0, (_m: string, _p: string, _h: string, _b: string) => {\n    const _ = perform<Ask>().ask();\n    return HttpResponse({ status: 200, headers: \"\", body: \"ok\" });\n  });\n}\n", 3),
    ];
    for (uri, source, line) in cb_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["callback", "Ask.ask", "Handle `Ask`"],
        );
    }
}

#[test]
fn spawn_callback_and_arm_div_rejected_with_exact_spans_in_all_effect_flavors() {
    let spawn_cases = [
        (DEF, "fn spin(n: int) -> int = spin(n)\nfn run() -> int = {\n    let f = spawn { spin(1) }\n    await(f)\n}\n", 2),
        (ML, "spin n = spin n\nrun () =\n    f = spawn (spin 1)\n    await f\n", 2),
        (PY, "# osprey: flavor=python\ndef spin(n: int) -> int:\n    return spin(n)\ndef run():\n    return await_fiber(spawn(lambda: spin(1)))\n", 4),
        (TS, "// osprey: flavor=typescript\nfunction spin(n: int): int { return spin(n); }\nfunction run(): int {\n  return awaitFiber(spawn(() => spin(1)));\n}\n", 3),
    ];
    for (uri, source, line) in spawn_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["spawn", "may run forever", "spawn(deadline: ms)"],
        );
    }
    let cb_cases = [
        (DEF, "fn spin(n: int) -> int = spin(n)\nfn onReq(_m: string, _p: string, _h: string, _b: string) -> HttpResponse = {\n    let _ = spin(1)\n    HttpResponse { status: 200, headers: \"\", body: \"ok\" }\n}\nfn main() -> Unit = {\n    let _ = httpListen(0, onReq)\n}\n", 6),
        (ML, "spin n = spin n\nonReq (_m: string, _p: string, _h: string, _b: string) =\n    _ = spin 1\n    HttpResponse(status = 200, headers = \"\", body = \"ok\")\nmain () =\n    _ = httpListen 0 onReq\n", 5),
        (PY, "# osprey: flavor=python\nfrom typing import Callable\n@extern\ndef reg(cb: Callable[[int], int]) -> int: ...\ndef spin(n: int) -> int:\n    return spin(n)\ndef main() -> int:\n    return reg(spin)\n", 7),
        (TS, "// osprey: flavor=typescript\nfunction spin(n: int): int { return spin(n); }\nfunction main(): Unit {\n  const _ = httpListen(0, (_m: string, _p: string, _h: string, _b: string) => {\n    const _ = spin(1);\n    return HttpResponse({ status: 200, headers: \"\", body: \"ok\" });\n  });\n}\n", 3),
    ];
    for (uri, source, line) in cb_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["callback", "may run forever", "Move that work"],
        );
    }
    let arm_cases = [
        (DEF, "effect Ping { ping: fn() -> int }\nfn spin(n: int) -> int = spin(n)\nfn run() -> int = {\n    handle Ping {\n        ping => spin(1)\n    }\n    perform Ping.ping()\n}\n", 4),
        (ML, "effect Ping\n    ping : Unit => int\nspin n = spin n\nrun () =\n    handle Ping\n        ping => spin 1\n    perform Ping.ping ()\n", 5),
        (PY, "# osprey: flavor=python\n@effect\nclass Ping:\n    def ping() -> int: ...\ndef spin(n: int) -> int:\n    return spin(n)\n@handler(Ping)\nclass bad:\n    def ping():\n        return spin(1)\n", 8),
        (TS, "// osprey: flavor=typescript\ninterface Ping extends Effect { ping(): int; }\nfunction spin(n: int): int { return spin(n); }\nfunction run(): int {\n  return handle<Ping>({\n    ping: () => spin(1),\n  }, () => perform<Ping>().ping());\n}\n", 5),
    ];
    for (uri, source, line) in arm_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["handler arm", "may run forever", "Move that work"],
        );
    }
}

// 5. Sealed Arith ([ARITH-EFFECT], [ARITH-CHECKED])

#[test]
fn sealed_arith_handle_perform_and_unhandled_entry_rejected_across_flavors() {
    let handle_cases = [
        (DEF, "fn main() -> int = {\n    handle Arith { overflow _ => 0 }\n    1\n}\n", 1),
        (ML, "main () =\n    handle Arith\n        overflow _ => 0\n    1\n", 1),
        (PY, "# osprey: flavor=python\n@handler(Arith)\nclass bad:\n    def overflow(f):\n        return 0\n", 2),
        (TS, "// osprey: flavor=typescript\nfunction main(): int {\n  return handle<Arith>({ overflow: (_f) => 0 }, () => 1);\n}\n", 2),
    ];
    for (uri, source, line) in handle_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["sealed effect", "handled", "try <expr>", "attempt("],
        );
    }
    let perform_cases = [
        (DEF, "fn main() = {\n    perform Arith.overflow(ArithFault { kind: Overflow })\n}\n", 1),
        (ML, "main () =\n    perform Arith.overflow (ArithFault(kind = Overflow))\n", 1),
        (PY, "# osprey: flavor=python\ndef main():\n    return perform(Arith.overflow(ArithFault(kind=Overflow)))\n", 2),
        (TS, "// osprey: flavor=typescript\nfunction main() {\n  return perform<Arith>().overflow(ArithFault({ kind: \"overflow\" }));\n}\n", 2),
    ];
    for (uri, source, line) in perform_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["sealed effect", "performed", "try <expr>", "attempt("],
        );
    }
    let entry_cases = [
        (DEF, "fn main() -> int = {\n    let x = 10\n    x + 1\n}\n", 2),
        (ML, "main () =\n    x = 10\n    x + 1\n", 2),
        (PY, "# osprey: flavor=python\ndef main() -> int:\n    x = 10\n    return x + 1\n", 3),
        (TS, "// osprey: flavor=typescript\nfunction main(): int {\n  const x = 10;\n  return x + 1;\n}\n", 3),
    ];
    for (uri, source, line) in entry_cases {
        assert_error_at(uri, source, "type-error", line, &["Arith.overflow", "try"]);
    }
}

#[test]
fn try_comparison_precedence_and_attempt_arity_diagnostics() {
    assert_error_at(
        DEF,
        "fn main() = {\n    try 1 + 2 == Success { value: 3 }\n}\n",
        "type-error",
        1,
        &["`try` binds below", "match try"],
    );
    assert_error_at(
        ML,
        "main () =\n    try 1 + 2 == Success(value = 3)\n",
        "type-error",
        1,
        &["`try` binds below", "match try"],
    );
    let attempt_cases = [
        (
            PY,
            "# osprey: flavor=python\ndef main():\n    return attempt()\n",
            2,
        ),
        (
            TS,
            "// osprey: flavor=typescript\nfunction main() {\n  return attempt();\n}\n",
            2,
        ),
        (
            DART,
            "// osprey: flavor=dart\nvoid main() {\n  final r = attempt();\n}\n",
            2,
        ),
    ];
    for (uri, source, line) in attempt_cases {
        assert_error_at(
            uri,
            source,
            "syntax-error",
            line,
            &[
                "`attempt` expects one zero-argument function.",
                "Pass a single thunk to `attempt`.",
            ],
        );
    }
}

// [EFFECTS-DIV-POSITIVITY]: a union variant spelled like a declared type
// (`Other = Spare | Knot`) must not hide that type's non-positivity, in either
// declaration order, whether the stored function takes or returns a `Knot`.
#[test]
fn a_variant_named_like_a_non_positive_type_keeps_div() {
    let knot = "type Knot = MakeKnot { step: fn(Knot) -> int ![] }\n";
    let other = "type Other = Spare | Knot\n";
    let takes = "type Holder<X> = { u: fn(X) -> int ![] }\nfn testField(h: Holder<Knot>, k: Knot) = await(spawn h.u(k))\n";
    let returns = "type Maker = { make: fn(int) -> Knot ![] }\nfn testField(h: Maker) = await(spawn h.make(1))\n";
    for (first, second) in [(knot, other), (other, knot)] {
        for call in [takes, returns] {
            let source = format!("{first}{second}{call}");
            let line = u32::try_from(source.lines().count() - 1).unwrap_or(u32::MAX);
            assert_error_at(
                DEF,
                &source,
                "type-error",
                line,
                &["spawn", "may run forever"],
            );
        }
    }
    let positive = "type Knot = MakeKnot { step: fn(int) -> int ![] }\ntype Other = Spare | Knot\n";
    for call in [takes, returns] {
        let diags = compute(&format!("{positive}{call}"), DEF, U16);
        assert!(
            diags.iter().all(|d| d.severity != Severity::Error),
            "positive control rejected: {diags:?}"
        );
    }
}

// [ERR-FIBER]: aliased/forwarded callback registrars (`let reg = c_reg`,
// `let listen = httpListen`, `invokeReg(c_reg, bad)`) and callback type aliases
// (`type Cb<T> = fn(T) -> int`) must all report exact C-callback errors + spans.
#[test]
fn aliased_callback_registrars_and_type_aliases_rejected_with_exact_spans() {
    let control_cases = [
        (DEF, "effect Ask { control ask: fn() -> int }\nextern fn reg(cb: fn(int) -> int, t: int) -> int ![]\nfn bad(n: int) -> int = wrapAdd(n, perform Ask.ask())\nfn main() -> int = {\n    handle Ask { ask => resume(3) }\n    let r = reg\n    let x = r(bad, 1)\n    x\n}\n", 6),
        (DEF, "effect Ask { control ask: fn() -> int }\nextern fn reg(cb: fn(int) -> int, t: int) -> int ![]\nfn bad(n: int) -> int = wrapAdd(n, perform Ask.ask())\nfn invokeReg(r, f) = r(f, 1)\nfn main() -> int = {\n    handle Ask { ask => resume(3) }\n    let x = invokeReg(reg, bad)\n    x\n}\n", 6),
        (DEF, "effect Ask { control ask: fn() -> int }\nfn onReq(_m: string, _p: string, _h: string, _b: string) -> HttpResponse = {\n    let _ = perform Ask.ask()\n    HttpResponse { status: 200, headers: \"\", body: \"ok\" }\n}\nfn main() -> Unit = {\n    handle Ask { ask => resume(3) }\n    let listen = httpListen\n    let _ = listen(0, onReq)\n}\n", 8),
        (DEF, "effect Ask { control ask: fn() -> int }\ntype Cb<T> = fn(T) -> int\nextern fn reg(cb: Cb<int>, t: int) -> int ![]\nfn bad(n: int) -> int = wrapAdd(n, perform Ask.ask())\nfn main() -> int = {\n    handle Ask { ask => resume(3) }\n    let x = reg(bad, 1)\n    x\n}\n", 6),
        (ML, "effect Ask\n    control ask : Unit => int\nextern reg (cb : int -> int) (t : int) -> int ![]\nbad n = wrapAdd n (perform Ask.ask ())\nmain () =\n    handle Ask\n        ask => resume 3\n    r = reg\n    x = r bad 1\n    x\n", 8),
        (PY, "# osprey: flavor=python\nfrom typing import Callable\n@effect\nclass Ask:\n    @control\n    def ask() -> int: ...\n@extern\ndef reg(cb: Callable[[int], int]) -> int: ...\ndef bad(n: int) -> int:\n    return wrapAdd(n, perform(Ask.ask()))\ndef main() -> int:\n    r = reg\n    return r(bad)\n", 12),
        (TS, "// osprey: flavor=typescript\ninterface Ask extends Effect { ask(): Control<int>; }\nfunction main(): Unit {\n  const listen = httpListen;\n  const _ = listen(0, (_m: string, _p: string, _h: string, _b: string) => {\n    const _ = perform<Ask>().ask();\n    return HttpResponse({ status: 200, headers: \"\", body: \"ok\" });\n  });\n}\n", 4),
    ];
    for (uri, source, line) in control_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["C callback", "Ask.ask", "inside the callback"],
        );
    }
    let div_cases = [
        (DEF, "extern fn reg(cb: fn(int) -> int, t: int) -> int ![]\nfn spin(n: int) -> int = spin(n)\nfn main() -> int = {\n    let r = reg\n    let x = r(spin, 1)\n    x\n}\n", 4),
        (DEF, "fn spin(n: int) -> int = spin(n)\nfn onReq(_m: string, _p: string, _h: string, _b: string) -> HttpResponse = {\n    let _ = spin(1)\n    HttpResponse { status: 200, headers: \"\", body: \"ok\" }\n}\nfn main() -> Unit = {\n    let listen = httpListen\n    let _ = listen(0, onReq)\n}\n", 7),
        (DEF, "type Cb = fn(int) -> int\nextern fn reg(cb: Cb, t: int) -> int ![]\nfn spin(n: int) -> int = spin(n)\nfn main() -> int = {\n    let x = reg(spin, 1)\n    x\n}\n", 4),
    ];
    for (uri, source, line) in div_cases {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["C callback", "may run forever"],
        );
    }
    let ok = "type Cb = fn(int) -> int\nextern fn reg(cb: Cb, t: int) -> int ![]\nfn pureCb(n: int) -> int = wrapAdd(n, 1)\nfn main() -> int = reg(pureCb, 1)\n";
    let diags = compute(ok, DEF, U16);
    assert!(
        diags.iter().all(|d| d.severity != Severity::Error),
        "pure type-aliased extern rejected: {diags:?}"
    );
}

// [ERR-FIBER-SERVER-DEADLINE]: httpListen rejects untimed div handlers in all
// four flavors, accepts timed div handlers and untimed total handlers, and
// still rejects unhandled control even with a deadline.
#[test]
fn server_deadline_four_flavors_accept_timed_div_and_reject_untimed_or_control() {
    let untimed_div = [
        (DEF, "fn spin(n: int) -> int = spin(n)\nfn h(_m: string, _p: string, _h: string, _b: string) -> HttpResponse = {\n    let _ = spin(1)\n    HttpResponse { status: 200, headers: \"\", contentType: \"text/plain\", streamFd: -1, isComplete: true, partialBody: \"ok\" }\n}\nfn main() -> Unit = {\n    let _ = httpListen(0, h)\n}\n", 6),
        (ML, "spin n = spin n\nh (_m, _p, _h, _b) =\n    _ = spin 1\n    HttpResponse(status = 200, headers = \"\", contentType = \"text/plain\", streamFd = (0 - 1), isComplete = true, partialBody = \"ok\")\nmain () = httpListen 0 h\n", 4),
        (PY, "# osprey: flavor=python\ndef spin(n: int) -> int:\n    return spin(n)\ndef h(m: str, p: str, hd: str, b: str) -> HttpResponse:\n    spin(1)\n    return HttpResponse(status=200, headers=\"\", contentType=\"text/plain\", streamFd=-1, isComplete=True, partialBody=\"ok\")\ndef main():\n    return httpListen(0, h)\n", 7),
        (TS, "// osprey: flavor=typescript\nfunction spin(n: int): int { return spin(n); }\nfunction main() {\n  return httpListen(0, (_m: string, _p: string, _h: string, _b: string) => {\n    const _ = spin(1);\n    return { status: 200, headers: \"\", contentType: \"text/plain\", streamFd: -1, isComplete: true, partialBody: \"ok\" } satisfies HttpResponse;\n  });\n}\n", 3),
    ];
    for (uri, source, line) in untimed_div {
        assert_error_at(
            uri,
            source,
            "type-error",
            line,
            &["C callback", "may run forever"],
        );
    }
    let accepted = [
        (DEF, "fn spin(n: int) -> int = spin(n)\nfn h(_m: string, _p: string, _h: string, _b: string) -> HttpResponse = {\n    let _ = spin(1)\n    HttpResponse { status: 200, headers: \"\", contentType: \"text/plain\", streamFd: -1, isComplete: true, partialBody: \"ok\" }\n}\nfn main() = httpListen(0, h, deadline: 30000)\n"),
        (ML, "spin n = spin n\nh (_m, _p, _h, _b) =\n    _ = spin 1\n    HttpResponse(status = 200, headers = \"\", contentType = \"text/plain\", streamFd = (0 - 1), isComplete = true, partialBody = \"ok\")\nmain () = httpListen 0 h (deadline: 30000)\n"),
        (PY, "# osprey: flavor=python\ndef spin(n: int) -> int:\n    return spin(n)\ndef h(m: str, p: str, hd: str, b: str) -> HttpResponse:\n    _ = spin(1)\n    return HttpResponse(status=200, headers=\"\", contentType=\"text/plain\", streamFd=-1, isComplete=True, partialBody=\"ok\")\ndef main():\n    return httpListen(0, h, deadline=30000)\n"),
        (TS, "// osprey: flavor=typescript\nfunction spin(n: int): int { return spin(n); }\nfunction main() {\n  return httpListen(0, (_m: string, _p: string, _h: string, _b: string) => {\n    const _ = spin(1);\n    return { status: 200, headers: \"\", contentType: \"text/plain\", streamFd: -1, isComplete: true, partialBody: \"ok\" } satisfies HttpResponse;\n  }, { deadline: 30000 });\n}\n"),
        (DEF, "fn h(_m: string, _p: string, _h: string, _b: string) -> HttpResponse = HttpResponse { status: 200, headers: \"\", contentType: \"text/plain\", streamFd: -1, isComplete: true, partialBody: \"ok\" }\nfn main() = httpListen(0, h)\n"),
    ];
    for (uri, source) in accepted {
        let diags = compute(source, uri, U16);
        assert!(
            diags.iter().all(|d| d.severity != Severity::Error),
            "{uri}: {diags:?}"
        );
    }
    assert_error_at(
        DEF,
        "effect Ask { control ask: fn() -> int }\nfn h(_m: string, _p: string, _h: string, _b: string) -> HttpResponse = {\n    let _ = perform Ask.ask()\n    HttpResponse { status: 200, headers: \"\", contentType: \"text/plain\", streamFd: -1, isComplete: true, partialBody: \"ok\" }\n}\nfn main() = httpListen(0, h, deadline: 30000)\n",
        "type-error",
        5,
        &["C callback", "Ask.ask"],
    );
    assert_error_at(
        DEF,
        "fn add(a: int, b: int) -> int = a + b\nfn main() = add(1, b: 2)\n",
        "syntax-error",
        1,
        &["cannot be mixed"],
    );
}
