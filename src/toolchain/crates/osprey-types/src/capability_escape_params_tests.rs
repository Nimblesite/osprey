//! [EFFECTS-INSTANCE] A capability handed to a helper is refused for every
//! parameter the helper lets outlive the call: performed (exploit 1A), handed
//! to a C callback (1B, 1D), spawned (1C), sent, stored in a `mut`, forwarded
//! to another escaping helper or through a local alias, by position, by name or
//! by pipe. Helpers that only call the parameter, or hand it to an inline
//! combinator, still accept it, and the analysis names every escaping slot.
use super::escaping_params;
use crate::testutil::{bad, ok, parses, typecheck};
use osprey_syntax::Flavor;
use std::collections::HashSet;

const LOG: &str = "effect Log { write: fn(string) -> Unit }\n";
const STASH: &str =
    "effect Stash {\n    put: fn(fn() -> Unit) -> Unit\n    take: fn() -> fn() -> Unit\n}\n";
const ESCAPE: &str = "outlive the call";

/// `helpers` declares the helper(s); `call` is the escaping call inside a
/// `handle Log as cap` region of `main`, on the region's third line.
fn region(helpers: &str, call: &str) -> String {
    format!("{LOG}{STASH}{helpers}fn main() = {{\n    handle Log as cap {{ write s => print(s) }}\n    {call}\n}}\n")
}

fn assert_refused(source: &str, callee: &str, parameter: &str) {
    let errors = bad(source);
    let error = errors
        .iter()
        .find(|e| e.message.contains(ESCAPE))
        .unwrap_or_else(|| panic!("expected a helper escape in:\n{source}\ngot: {errors:?}"));
    for word in [
        format!("`{callee}`"),
        format!("`{parameter}`"),
        "`cap`".to_owned(),
        "handle".to_owned(),
    ] {
        assert!(
            error.message.contains(&word),
            "`{word}` missing from {:?}\n{source}",
            error.message
        );
    }
    let call = format!("{callee}(");
    let expected = source
        .lines()
        .zip(1u32..)
        .filter(|(text, _)| text.contains(&call))
        .map(|(_, n)| n)
        .last();
    assert_eq!(
        error.position.map(|p| p.line),
        expected,
        "reported at the call:\n{source}"
    );
    assert!(
        error.position.is_some_and(|p| p.column > 1),
        "with a column: {error:?}"
    );
    assert_eq!(
        errors.iter().filter(|e| e.message.contains(ESCAPE)).count(),
        1,
        "one report:\n{source}"
    );
}

const CLOSURE: &str = "fn() => perform cap.write(\"x\")";

#[test]
fn every_escape_route_through_a_helper_refuses_a_capability_carrying_argument() {
    let cases: &[(&str, &str, &str)] = &[
        ("fn relay(f: fn() -> Unit) !Stash = perform Stash.put(f)\n", "relay", "f"),
        ("fn launch(f: fn() -> Unit) = spawn {\n    f()\n    1\n}\n", "launch", "f"),
        ("fn keep(f: fn() -> Unit) = {\n    mut slot = f\n    0\n}\n", "keep", "f"),
        ("fn relay(f: fn() -> Unit) !Stash = perform Stash.put(f)\nfn outer(g: fn() -> Unit) !Stash = relay(g)\n", "outer", "g"),
        ("fn relay(f: fn() -> Unit) !Stash = perform Stash.put(f)\nfn deep(h: fn() -> Unit) !Stash = {\n    let wrapped = fn() => h()\n    relay(wrapped)\n}\n", "deep", "h"),
        ("fn aliased(f: fn() -> Unit) !Stash = {\n    let g = f\n    perform Stash.put(g)\n}\n", "aliased", "f"),
        ("fn hidden(f: fn() -> Unit) !Stash = {\n    fn inner() = f()\n    perform Stash.put(inner)\n}\n", "hidden", "f"),
        ("fn relay(f: fn() -> Unit) !Stash = perform Stash.put(f)\nfn renamed(f: fn() -> Unit) !Stash = {\n    let r = relay\n    let again = r\n    again(f)\n}\n", "renamed", "f"),
        ("fn viaValue(k: fn(fn() -> Unit) -> Unit, f: fn() -> Unit) = k(f)\n", "viaValue", "f"),
    ];
    for &(helpers, callee, parameter) in cases {
        let call = if callee == "viaValue" {
            format!("viaValue(fn(_g: fn() -> Unit) => print(\"k\"), {CLOSURE})")
        } else {
            format!("{callee}({CLOSURE})")
        };
        assert_refused(&region(helpers, &call), callee, parameter);
        assert_refused(
            &region(
                helpers,
                &format!("let boom = {CLOSURE}\n    {callee}(boom)").replace(
                    "viaValue(boom)",
                    "viaValue(fn(_g: fn() -> Unit) => print(\"k\"), boom)",
                ),
            ),
            callee,
            parameter,
        );
    }
}

#[test]
fn reviewed_exploits_1a_to_1d_are_refused() {
    let source_a = format!("{LOG}{STASH}fn relay(f: fn() -> Unit) !Stash = perform Stash.put(f)\nfn main() = {{\n    mut saved: fn() -> Unit = fn() => print(\"init\")\n    handle Stash {{\n        put f => {{ saved = f }}\n        take => saved\n    }}\n    let _ = {{\n        handle Log as cap {{ write s => print(\"ALIVE:${{s}}\") }}\n        relay(fn() => perform cap.write(\"DANGLING_CAP\"))\n        0\n    }}\n    let escaped = perform Stash.take()\n    escaped()\n}}\n");
    let source_b = format!("{LOG}{STASH}fn runProc(cmd: string, cb: fn(int, int, string) -> Unit) = spawnProcess(cmd, cb)\nfn main() = {{\n    let h = {{\n        handle Log as cap {{ write s => print(\"PROC_CAP:${{s}}\") }}\n        runProc(\"echo hi\", fn(_id, _k, text) => perform cap.write(text))\n    }}\n    match h {{\n        Success {{ value: proc }} => {{\n            let _ = awaitProcess(proc)\n            print(\"waited\")\n        }}\n        Error {{ message: _ }} => print(\"spawn_err\")\n    }}\n}}\n");
    // [BUILTIN-PROCESS-SPAWN-ARGV] The callback is the fifth parameter.
    let source_e = format!("{LOG}{STASH}fn runArgv5(prog: string, args: List<string>, cwd: string, stdio: List<string>, cb: fn(int, int, string) -> Unit) = spawnArgv(prog, args, cwd, stdio, cb)\nfn main() = {{\n    let h = {{\n        handle Log as cap {{ write s => print(\"ARGV_CAP:${{s}}\") }}\n        runArgv5(\"echo\", [\"hi\"], \"\", [\"null\", \"pipe\", \"pipe\"], fn(_id, _k, text) => perform cap.write(text))\n    }}\n    match h {{\n        Success {{ value: proc }} => {{\n            let _ = awaitProcess(proc)\n            print(\"waited\")\n        }}\n        Error {{ message: _ }} => print(\"spawn_err\")\n    }}\n}}\n");
    let source_c = format!("{LOG}{STASH}fn launch(f: fn() -> Unit) = spawn {{\n    sleep(40)\n    f()\n    1\n}}\nfn main() = {{\n    handle Log as cap {{ write s => print(s) }}\n    let job = launch(fn() => perform cap.write(\"USE_AFTER_CLOSE\"))\n    print(\"done:${{await(job)}}\")\n}}\n");
    let source_d = format!("{LOG}{STASH}fn serve(cb) = httpListen(0, cb)\nfn main() = {{\n    handle Log as cap {{ write s => print(s) }}\n    let _ = serve(fn(_m: string, _p: string, _h: string, _b: string) -> HttpResponse => {{\n        perform cap.write(\"VIA_HTTP_HELPER\")\n        HttpResponse {{ status: 200, headers: \"\", contentType: \"text/plain\", streamFd: -1, isComplete: true, partialBody: \"ok\" }}\n    }})\n}}\n");
    for (source, callee, parameter) in [
        (source_a, "relay", "f"),
        (source_b, "runProc", "cb"),
        (source_c, "launch", "f"),
        (source_d, "serve", "cb"),
        (source_e, "runArgv5", "cb"),
    ] {
        assert_refused(&source, callee, parameter);
    }
}

#[test]
fn helpers_that_only_call_or_inline_the_parameter_keep_accepting_capabilities() {
    let helpers = "fn apply(f: fn() -> Unit) = f()\nfn twice(f: fn() -> Unit) = {\n    f()\n    f()\n}\nfn wrapped(f: fn() -> Unit) = {\n    let g = fn() => f()\n    g()\n}\nfn chain(f: fn() -> Unit) = twice(f)\nfn forward(f: fn() -> Unit) = {\n    let invoke = apply\n    invoke(f)\n}\nfn each(xs: Iterator<int>, f: fn(int) -> Unit) = forEach(xs, f)\n";
    let calls = [
        format!("apply({CLOSURE})"),
        format!("twice({CLOSURE})"),
        format!("wrapped({CLOSURE})"),
        format!("chain({CLOSURE})"),
        format!("forward({CLOSURE})"),
        "each(range(1, 4), fn(n) => perform cap.write(toString(n)))".to_owned(),
        format!("apply(f: {CLOSURE})"),
    ];
    for call in calls {
        ok(&region(helpers, &call));
    }
}

#[test]
fn the_analysis_names_exactly_the_escaping_slots_and_reaches_a_fixpoint() {
    let helpers = "fn relay(f: fn() -> Unit) !Stash = perform Stash.put(f)\nfn mixed(a: fn() -> Unit, b: fn() -> Unit, c: int) !Stash = {\n    a()\n    relay(b)\n}\nfn far(x: fn() -> Unit, y: fn() -> Unit) !Stash = mixed(y, x, 1)\nfn named(p: fn() -> Unit) !Stash = mixed(a: p, b: fn() => print(\"\"), c: 2)\nfn apply(f: fn() -> Unit) = f()\n";
    let analyse = |source: &str| {
        let program = parses(Flavor::Default, source);
        escaping_params(
            &program.statements,
            &HashSet::new(),
            &HashSet::from(["print".to_owned()]),
        )
    };
    let source = format!("{LOG}{STASH}{helpers}fn main() = print(\"m\")\n");
    assert!(
        analyse(&source).is_empty(),
        "no capability bound, so the pass is skipped"
    );
    let escaping = analyse(&region(helpers, "apply(fn() => perform cap.write(\"m\"))"));
    let slots = |name: &str| -> Vec<(usize, String)> {
        escaping.get(name).map_or_else(Vec::new, |m| {
            m.iter().map(|(i, p)| (*i, p.clone())).collect()
        })
    };
    assert_eq!(slots("relay"), vec![(0, "f".to_owned())]);
    assert_eq!(
        slots("mixed"),
        vec![(1, "b".to_owned())],
        "a is only called, c is an int"
    );
    assert_eq!(
        slots("far"),
        vec![(0, "x".to_owned())],
        "x reaches mixed's b; y only reaches a"
    );
    assert_eq!(
        slots("named"),
        Vec::new(),
        "p is passed by name to the non-escaping a"
    );
    assert_eq!(slots("apply"), Vec::new());
    assert_eq!(slots("main"), Vec::new());
    let errors = typecheck(Flavor::Default, &source);
    assert!(
        !errors.iter().any(|e| e.message.contains(ESCAPE)),
        "no capability, no escape report: {errors:?}"
    );
}
