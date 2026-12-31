//! [EFFECTS-INSTANCE] Second-class capability escape, lexical carrier scoping,
//! shadowing, assignment, channel send, C callback, spawn and return tests.
use crate::testutil::{bad, ok, typecheck};
use osprey_syntax::Flavor;

std::thread_local! {
    static VERDICTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One declaration walked for what its fields can carry.
pub(crate) fn count_verdict() {
    VERDICTS.with(|verdicts| verdicts.set(verdicts.get() + 1));
}

/// A generic type's declaration is walked once, however many values of it are
/// matched (#1030); one that can carry a capability still may not leave its
/// handle, whichever uses came before it.
#[test]
fn a_generic_declaration_is_judged_once_for_every_value_of_it() {
    let declared = "type Pair<A, B> = { left: A, right: B, tag: int }\n";
    let uses = |count: usize| {
        let uses = (0..count).map(|n| format!("fn use{n}(p: Pair<int, string>) = match p {{ whole => whole.tag }}\nfn also{n}(p: Pair<bool, float>) = match p {{ whole => whole.tag }}\n"));
        format!("{declared}{}", uses.collect::<String>())
    };
    let verdicts = |source: &str| {
        VERDICTS.with(|verdicts| verdicts.set(0));
        ok(source);
        VERDICTS.with(std::cell::Cell::get)
    };
    let (one, forty) = (verdicts(&uses(1)), verdicts(&uses(40)));
    assert!(one > 0, "the fixture walks its declaration");
    assert_eq!(forty, one, "walks for 1 and for 40 uses of each type");
    let leaks =
        "fn leak() = { handle Fail as f { die m => 0 }\nPair { left: f, right: 1, tag: 2 } }\n";
    assert_escape(&format!("{FAIL_EFFECT}{}{leaks}", uses(3)), "f", 9, "`f`");
}

const FAIL_EFFECT: &str = "effect Fail { die: fn(string) -> int }\n";

fn assert_escape(source: &str, capability: &str, line: u32, site_word: &str) {
    let errors = bad(source);
    let found = errors.iter().find(|error| {
        error.message.contains(&format!("`{capability}`")) && error.message.contains(site_word)
    });
    let Some(error) = found else {
        panic!(
            "expected `{capability}` / `{site_word}` escape error in:\n{source}\ngot: {errors:?}"
        );
    };
    assert_eq!(
        error.position.map(|pos| pos.line),
        Some(line),
        "wrong escape line for `{capability}` ({site_word}): {error:?}\nsource:\n{source}"
    );
}

fn assert_fail_escapes(cases: &[(&str, &str, u32, &str)]) {
    for &(body, capability, line, site_word) in cases {
        let source = format!("{FAIL_EFFECT}{body}");
        assert_escape(&source, capability, line, site_word);
    }
}

fn assert_ml_errors(cases: &[(&str, &str, &str)]) {
    for &(source, first, second) in cases {
        let errors = typecheck(Flavor::Ml, source);
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains(first) && e.message.contains(second)),
            "expected `{first}` + `{second}` in ML errors, got: {errors:?}"
        );
    }
}

#[test]
fn lexical_carriers_do_not_leak_across_scopes_or_shadowing_or_plain_results() {
    ok(&format!(
        "{FAIL_EFFECT}\
         fn first() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             let boom = fn() => perform h.die(\"x\")\n\
             boom()\n\
         }}\n\
         fn second() = {{\n\
             let boom = fn() => 42\n\
             await(spawn boom())\n\
         }}\n\
         fn shadowed() = {{\n\
             handle Fail as h {{ die _m => 2 }}\n\
             let boom = fn() => perform h.die(\"x\")\n\
             let used = boom()\n\
             let inner = {{\n\
                 let boom = fn() => 7\n\
                 await(spawn boom())\n\
             }}\n\
             wrapAdd(used, inner)\n\
         }}\n\
         fn plainResult() = {{\n\
             handle Fail as h {{ die _m => 3 }}\n\
             let n = perform h.die(\"x\")\n\
             await(spawn wrapAdd(n, 1))\n\
         }}\n\
         fn inlineCombinator() = {{\n\
             handle Fail as h {{ die _m => 4 }}\n\
             listLength(mapList([1, 2], fn(_x) => perform h.die(\"x\")))\n\
         }}\n\
         let total = wrapAdd(wrapAdd(first(), second()), wrapAdd(shadowed(), wrapAdd(plainResult(), inlineCombinator())))\n"
    ));
}

#[test]
fn capability_storage_by_declaration_or_handler_arm_assignment_reports_source_name() {
    assert_fail_escapes(&[
        (
            "fn stash() = {\n    handle Fail as h { die _m => 1 }\n    let boom = fn() => perform h.die(\"x\")\n    mut slot = boom\n    slot()\n}\n",
            "h",
            5,
            "`mut`",
        ),
        (
            "effect Save { save: fn() -> Unit }\nfn stashInArm() = {\n    mut stolen = fn() => 0\n    handle Fail as h { die _m => 1 }\n    let boom = fn() => perform h.die(\"x\")\n    handle Save {\n        save => { stolen = boom }\n    }\n    perform Save.save()\n    stolen()\n}\n",
            "h",
            8,
            "assignment",
        ),
    ]);
}

#[test]
fn capability_carrying_closures_cannot_escape_regions_or_functions() {
    assert_fail_escapes(&[
        (
            "fn makeClosure() = {\n    handle Fail as h { die _m => 1 }\n    fn() => perform h.die(\"x\")\n}\n",
            "h",
            4,
            "escapes",
        ),
        (
            "fn makeCarrier() = {\n    handle Fail as h { die _m => 1 }\n    let boom = fn() => perform h.die(\"x\")\n    boom\n}\n",
            "h",
            5,
            "escapes",
        ),
        (
            "type Box = { run: fn() -> int !Fail }\nfn leak(c: instance Fail) = fn() => perform c.die(\"x\")\nfn leakBox(c: instance Fail) = {\n    let f = fn() => perform c.die(\"x\")\n    Box { run: f }\n}\n",
            "c",
            3,
            "returns",
        ),
        (
            "type Box = { run: fn() -> int !Fail }\nfn leakBox(c: instance Fail) = {\n    let f = fn() => perform c.die(\"x\")\n    Box { run: f }\n}\n",
            "c",
            5,
            "returns",
        ),
    ]);
}

#[test]
fn spawn_channel_send_and_c_callbacks_reject_capabilities_at_escape_site() {
    assert_fail_escapes(&[
        (
            "fn detach() = {\n    handle Fail as h { die _m => 5 }\n    await(spawn perform h.die(\"x\"))\n}\n",
            "h",
            4,
            "`spawn`",
        ),
        (
            "fn detachCarrier() = {\n    handle Fail as h { die _m => 5 }\n    let boom = fn() => perform h.die(\"x\")\n    await(spawn boom())\n}\n",
            "h",
            5,
            "`spawn`",
        ),
        (
            "fn sendCarrier() = match Channel(1) {\n    Success { value: ch } => {\n        handle Fail as h { die _m => 1 }\n        let boom = fn() => perform h.die(\"x\")\n        send(ch, boom)\n    }\n    Error { message: _ } => {}\n}\n",
            "h",
            6,
            "`send`",
        ),
        (
            "extern fn run_cb(cb: fn(int) -> int) -> int\nfn toC() = {\n    handle Fail as h { die _m => 1 }\n    let boom = fn(_n) => perform h.die(\"x\")\n    run_cb(boom)\n}\n",
            "h",
            6,
            "C callback",
        ),
        (
            "fn toProcess() = {\n    handle Fail as h { die _m => 1 }\n    let cb = fn(_p, _k, _d) => { let _ = perform h.die(\"x\") }\n    spawnProcess(\"echo hi\", cb)\n}\n",
            "h",
            5,
            "C callback",
        ),
        // [BUILTIN-PROCESS-SPAWN-ARGV] Its callback is the fifth parameter.
        (
            "fn toArgv() = {\n    handle Fail as h { die _m => 1 }\n    let cb = fn(_p, _k, _d) => { let _ = perform h.die(\"x\") }\n    spawnArgv(\"echo hi\", [\"a\"], \"\", [\"null\", \"pipe\", \"pipe\"], cb)\n}\n",
            "h",
            5,
            "C callback",
        ),
        (
            "fn selectSend() = match Channel(1) {\n    Success { value: ch } => {\n        handle Fail as h { die _m => 1 }\n        let boom = fn() => perform h.die(\"x\")\n        select { send(ch, boom) => 0 }\n    }\n    Error { message: _ } => 0\n}\n",
            "h",
            6,
            "`send`",
        ),
    ]);
}

#[test]
fn ml_flavor_enforces_capability_escape_rules_with_source_names() {
    assert_ml_errors(&[
        (
            "effect Fail\n    die : string => int\nmakeClosure () =\n    handle Fail as h\n        die _m => 1\n    \\() => perform h.die \"x\"\n",
            "`h`",
            "escapes",
        ),
        (
            "effect Store\n    get : string => int\nfetch : instance Store -> string -> int\nfetch cap key = perform cap.get key\nescaped () =\n    handle Store as left\n        get _ => 1\n    fetch left\n",
            "`left`",
            "escapes",
        ),
        (
            "effect Store\n    get : string => int\nbothLeak : instance Store -> instance Store -> (Unit -> int)\nbothLeak first second = \\() => wrapAdd (perform first.get \"a\") (perform second.get \"b\")\n",
            "returns",
            "capability",
        ),
    ]);
    let ok_errors = typecheck(
        Flavor::Ml,
        "effect Store\n    get : string => int\nfetch : instance Store -> string -> int\nfetch cap key = perform cap.get key\nboth : instance Store -> instance Store -> int\nboth first second = wrapAdd (perform first.get \"a\") (perform second.get \"b\")\npassed () =\n    handle Store as left\n        get _ => 1\n    handle Store as right\n        get _ => 2\n    wrapAdd (fetch left \"a\") (both left right)\n",
    );
    assert!(ok_errors.is_empty(), "unexpected ML errors: {ok_errors:?}");
}

#[test]
fn generic_calls_constructors_matches_and_local_fns_cannot_smuggle_capabilities() {
    assert_fail_escapes(&[
        (
            "fn id<T>(x: T) -> T = x\nfn escapeId() = {\n    handle Fail as h { die _m => 1 }\n    id(fn() => perform h.die(\"x\"))\n}\n",
            "h",
            5,
            "escapes",
        ),
        (
            "type Box = Box { run: fn() -> int !Fail }\nfn escapeBox() = {\n    handle Fail as h { die _m => 1 }\n    Box(fn() => perform h.die(\"x\"))\n}\n",
            "h",
            5,
            "escapes",
        ),
        (
            "fn escapeMatch() = {\n    handle Fail as h { die _m => 1 }\n    match (fn() => perform h.die(\"x\")) {\n        f => f\n    }\n}\n",
            "h",
            5,
            "escapes",
        ),
    ]);
    let via_id_to_mut_and_cb = format!(
        "{FAIL_EFFECT}\
         extern fn run_cb(cb: fn(int) -> int) -> int\n\
         fn id<T>(x: T) -> T = x\n\
         fn escapeMut() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             mut slot = id(fn() => perform h.die(\"x\"))\n\
             slot()\n\
         }}\n\
         fn escapeCb() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             run_cb(id(fn(_n) => perform h.die(\"x\")))\n\
         }}\n"
    );
    assert_escape(&via_id_to_mut_and_cb, "h", 6, "`mut`");
    assert_escape(&via_id_to_mut_and_cb, "h", 11, "C callback");
}

#[test]
fn matches_local_fns_pipes_and_masks_cannot_smuggle_capabilities() {
    assert_fail_escapes(&[
        (
            "fn escapeMatchSpawn() = {\n    handle Fail as h { die _m => 1 }\n    match (fn() => perform h.die(\"x\")) {\n        f => await(spawn f())\n    }\n}\n",
            "h",
            5,
            "`spawn`",
        ),
        (
            "fn escapeLocalFn() = {\n    handle Fail as h { die _m => 1 }\n    fn leak() = perform h.die(\"x\")\n    leak\n}\n",
            "h",
            5,
            "escapes",
        ),
        (
            "type Box = Box { run: fn() -> int !Fail }\nfn escapeBoxSend() = match Channel(1) {\n    Success { value: ch } => {\n        handle Fail as h { die _m => 1 }\n        send(ch, Box(fn() => perform h.die(\"x\")))\n    }\n    Error { message: _ } => {}\n}\n",
            "h",
            6,
            "`send`",
        ),
        (
            "fn id<T>(x: T) -> T = x\nfn escapePipe() = {\n    handle Fail as h { die _m => 1 }\n    (fn() => perform h.die(\"x\")) |> id\n}\n",
            "h",
            5,
            "escapes",
        ),
        (
            "effect Other { ping: fn() -> int }\nfn escapeMask() = {\n    handle Fail as h { die _m => 1 }\n    mask Other { fn() => perform h.die(\"x\") }\n}\n",
            "h",
            5,
            "escapes",
        ),
    ]);
    let via_match_mut_and_cb = format!(
        "{FAIL_EFFECT}\
         extern fn run_cb(cb: fn(int) -> int) -> int\n\
         fn escapeMatchMut() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             match (fn() => perform h.die(\"x\")) {{\n\
                 f => {{\n\
                     mut slot = f\n\
                     slot()\n\
                 }}\n\
             }}\n\
         }}\n\
         fn escapeMatchCb() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             match (fn(_n) => perform h.die(\"x\")) {{\n\
                 f => run_cb(f)\n\
             }}\n\
         }}\n"
    );
    assert_escape(&via_match_mut_and_cb, "h", 7, "`mut`");
    assert_escape(&via_match_mut_and_cb, "h", 15, "C callback");
    ok(&format!(
        "{FAIL_EFFECT}\
         fn apply(f) = f()\n\
         fn safeApply() = {{\n\
             handle Fail as h {{ die _m => 9 }}\n\
             let n = apply(fn() => perform h.die(\"x\"))\n\
             await(spawn wrapAdd(n, 1))\n\
         }}\n\
         fn safeMatchPlain() = {{\n\
             handle Fail as h {{ die _m => 9 }}\n\
             match perform h.die(\"x\") {{\n\
                 n => await(spawn wrapAdd(n, 1))\n\
             }}\n\
         }}\n"
    ));
}

#[test]
fn capability_cannot_escape_through_handler_return_clause_arms_or_inner_regions() {
    for (source, cap, line, site) in [
        ("effect Ping { ping: fn() -> int }\nfn leakReturn(tag: int) = {\n  handle Ping as h { ping => tag\n    return _v => fn() => perform h.ping() }\n  0\n}\n", "h", 4, "escapes"),
        ("effect Ping { control ping: fn() -> int }\nfn leakArm() = {\n  handle Ping as h { ping => fn() => perform h.ping() }\n  let _ = perform h.ping()\n  fn() => 0\n}\n", "h", 3, "escapes"),
        ("effect Outer { ask: fn() -> int }\neffect Inner { control trig: fn() -> int }\nfn escapeOuterArm() = {\n  handle Outer as out { ask => 99 }\n  { handle Inner as inn { trig => fn() => perform out.ask() }\n    let _ = perform inn.trig()\n    fn() => 0 }\n}\n", "out", 5, "escapes"),
        ("effect Outer { ask: fn() -> int }\neffect Inner { trig: fn() -> int }\nfn escapeOuterRet() = {\n  handle Outer as out { ask => 99 }\n  { handle Inner as inn { trig => 1\n      return _v => fn() => perform out.ask() }\n    0 }\n}\n", "out", 6, "escapes"),
        ("effect Fail { die: fn(string) -> int }\nfn escapeMutual() = {\n  handle Fail as h { die _m => 1 }\n  fn first() = second()\n  fn second() = perform h.die(\"x\")\n  first\n}\n", "h", 6, "escapes"),
        ("effect Ping { ask: fn() -> int\n  control give: fn(fn() -> int) -> int }\nfn smuggleArm() = {\n  handle Ping as h { ask => 1\n    give cb => cb }\n  let _ = perform h.give(fn() => perform h.ask())\n  fn() => 0\n}\n", "h", 6, "perform"),
        ("effect Save { save: fn(fn() -> int) -> Unit }\neffect Ping { ask: fn() -> int }\nfn smuggleMut() = {\n  mut box = fn() => 0\n  handle Save { save f => { box = f } }\n  { handle Ping as h { ask => 99 }\n    perform Save.save(fn() => perform h.ask()) }\n  box()\n}\n", "h", 7, "perform"),
    ] {
        assert_escape(source, cap, line, site);
    }
    let both = "effect Outer { ask: fn() -> int }\neffect Inner { control trig: fn() -> int }\nfn escapeBoth() = {\n  handle Outer as out { ask => 99 }\n  { handle Inner as inn { trig => fn() => perform inn.trig() }\n    fn() => perform out.ask() }\n}\n";
    assert_escape(both, "inn", 5, "escapes");
    assert_escape(both, "out", 6, "escapes");
    assert_ml_errors(&[
        ("effect Ping\n    ping : Unit => int\nleakRet () =\n    handle Ping as h\n        ping => 1\n        return _v => \\() => perform h.ping ()\n    0\n", "`h`", "escapes"),
        ("effect Ping\n    control ping : Unit => int\nleakArm () =\n    handle Ping as h\n        ping => \\() => perform h.ping ()\n    _ = perform h.ping ()\n    \\() => 0\n", "`h`", "escapes"),
    ]);
    ok("effect Ping { ping: fn() -> int }\neffect Log { log: fn(int) -> Unit }\nfn consumed() -> int = {\n  handle Ping as h { ping => 7\n return f => f() }\n  fn() => perform h.ping()\n}\nfn discarded() = {\n  handle Ping as h { ping => 7\n return _f => fn() => 42 }\n  fn() => perform h.ping()\n}\nfn plainPerformArg() -> int = {\n  handle Log { log _n => 0 }\n  handle Ping as h { ping => 7 }\n  perform Log.log(perform h.ping())\n  0\n}\n");
}

#[test]
fn nested_local_fns_transitive_block_bindings_and_alias_chains_preserve_source_name() {
    assert_fail_escapes(&[
        (
            "fn leakNestedFnInLambda() = {\n    handle Fail as h { die _m => 1 }\n    fn() => {\n        fn inner() = perform h.die(\"x\")\n        inner()\n    }\n}\n",
            "h",
            4,
            "escapes",
        ),
        (
            "fn detachNestedFnInSpawn() = {\n    handle Fail as h { die _m => 1 }\n    await(spawn {\n        fn inner() = perform h.die(\"x\")\n        inner()\n    })\n}\n",
            "h",
            5,
            "`spawn`",
        ),
        (
            "fn leakForwardLet() = {\n    handle Fail as h { die _m => 1 }\n    let f = fn() => a()\n    fn a() = perform h.die(\"x\")\n    f\n}\n",
            "h",
            6,
            "escapes",
        ),
        (
            "fn leakTransitiveBlock() = {\n    handle Fail as h { die _m => 1 }\n    let x = {\n        let a = fn() => b()\n        fn b() = perform h.die(\"x\")\n        a\n    }\n    await(spawn x())\n}\n",
            "h",
            9,
            "`spawn`",
        ),
        (
            "fn leakMutualAlias() = {\n    handle Fail as h { die _m => 1 }\n    fn first() = second()\n    let alias = first\n    let helper = fn() => perform h.die(\"x\")\n    fn second() = helper()\n    alias\n}\n",
            "h",
            8,
            "escapes",
        ),
        (
            "fn leakMutualSpawn() = {\n    handle Fail as h { die _m => 1 }\n    fn first() = second()\n    let alias = first\n    let helper = fn() => perform h.die(\"x\")\n    fn second() = helper()\n    await(spawn alias())\n}\n",
            "h",
            8,
            "`spawn`",
        ),
        (
            "fn aliasChainSpawn() = {\n    handle Fail as h { die _m => 1 }\n    let a = h\n    let b = a\n    await(spawn perform b.die(\"x\"))\n}\n",
            "h",
            6,
            "`spawn`",
        ),
        (
            "fn aliasChainMut() = {\n    handle Fail as h { die _m => 1 }\n    let a = h\n    let b = a\n    mut slot = fn() => perform b.die(\"x\")\n    slot()\n}\n",
            "h",
            6,
            "`mut`",
        ),
        (
            "type Loop = Stop | Step { next: Loop, run: fn() -> int !Fail }\nfn leakRecursiveType() = {\n    handle Fail as h { die _m => 1 }\n    Step { next: Stop, run: fn() => perform h.die(\"x\") }\n}\n",
            "h",
            5,
            "escapes",
        ),
        (
            "extern fn run_cb(cb: fn(int) -> int) -> int\nfn aliasedExternC() = {\n    handle Fail as h { die _m => 1 }\n    let reg = run_cb\n    let boom = fn(_n) => perform h.die(\"x\")\n    reg(boom)\n}\n",
            "h",
            7,
            "C callback",
        ),
        (
            "fn aliasedBuiltinC() = {\n    handle Fail as h { die _m => 1 }\n    let sp = spawnProcess\n    let cb = fn(_p, _k, _d) => { let _ = perform h.die(\"x\") }\n    sp(\"echo hi\", cb)\n}\n",
            "h",
            6,
            "C callback",
        ),
        (
            "fn aliasedArgvC() = {\n    handle Fail as h { die _m => 1 }\n    let sp = spawnArgv\n    let cb = fn(_p, _k, _d) => { let _ = perform h.die(\"x\") }\n    sp(\"echo hi\", [\"a\"], \"\", [\"null\", \"pipe\", \"pipe\"], cb)\n}\n",
            "h",
            6,
            "C callback",
        ),
    ]);
    ok(&format!(
        "{FAIL_EFFECT}\
         fn shadowRebind() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             let boom = fn() => perform h.die(\"x\")\n\
             let _ = boom()\n\
             let boom = fn() => 7\n\
             boom\n\
         }}\n"
    ));
}

#[test]
fn standalone_instance_expression_is_rejected_in_default_and_ml() {
    let default_parsed = osprey_syntax::parse_program_with_flavor(
        &format!("{FAIL_EFFECT}fn bad() = instance Fail\n"),
        Flavor::Default,
    );
    assert!(
        !default_parsed.errors.is_empty(),
        "standalone `instance Fail` must be rejected in Default"
    );
    assert_ml_errors(&[(
        "effect Fail\n    die : string => int\nbad () = instance Fail\n",
        "instance",
        "not defined",
    )]);
    let ml_handler_cap = osprey_syntax::parse_program_with_flavor(
        "effect Fail\n    die : string => int\nh = handler Fail as audit\n    die _ => 1\n",
        Flavor::Ml,
    );
    assert!(
        !ml_handler_cap.errors.is_empty(),
        "`handler Fail as audit` must be rejected in ML"
    );
}
