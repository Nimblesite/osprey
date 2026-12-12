//! [EFFECTS-INSTANCE] Second-class capability escape, lexical carrier scoping,
//! shadowing, assignment, channel send, C callback, spawn and return tests.
use crate::testutil::{bad, ok};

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

#[test]
fn lexical_carriers_do_not_leak_across_scopes_or_shadowing_or_plain_results() {
    let sibling_scopes = format!(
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
    );
    ok(&sibling_scopes);
}

#[test]
fn capability_storage_by_declaration_or_handler_arm_assignment_reports_source_name() {
    let mut_carrier = format!(
        "{FAIL_EFFECT}\
         fn stash() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             let boom = fn() => perform h.die(\"x\")\n\
             mut slot = boom\n\
             slot()\n\
         }}\n"
    );
    assert_escape(&mut_carrier, "h", 5, "`mut`");

    let arm_assign = format!(
        "{FAIL_EFFECT}\
         effect Save {{ save: fn() -> Unit }}\n\
         fn stashInArm() = {{\n\
             mut stolen = fn() => 0\n\
             handle Fail as h {{ die _m => 1 }}\n\
             let boom = fn() => perform h.die(\"x\")\n\
             handle Save {{\n\
                 save => {{ stolen = boom }}\n\
             }}\n\
             perform Save.save()\n\
             stolen()\n\
         }}\n"
    );
    assert_escape(&arm_assign, "h", 8, "assignment");
}

#[test]
fn capability_carrying_closures_cannot_escape_regions_or_functions() {
    let region_lambda = format!(
        "{FAIL_EFFECT}\
         fn makeClosure() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             fn() => perform h.die(\"x\")\n\
         }}\n"
    );
    assert_escape(&region_lambda, "h", 4, "escapes");

    let region_carrier = format!(
        "{FAIL_EFFECT}\
         fn makeCarrier() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             let boom = fn() => perform h.die(\"x\")\n\
             boom\n\
         }}\n"
    );
    assert_escape(&region_carrier, "h", 5, "escapes");

    let fn_closure = format!(
        "{FAIL_EFFECT}\
         type Box = {{ run: fn() -> int !Fail }}\n\
         fn leak(c: instance Fail) = fn() => perform c.die(\"x\")\n\
         fn leakBox(c: instance Fail) = {{\n\
             let f = fn() => perform c.die(\"x\")\n\
             Box {{ run: f }}\n\
         }}\n"
    );
    assert_escape(&fn_closure, "c", 3, "returns");
    let box_only = format!(
        "{FAIL_EFFECT}\
         type Box = {{ run: fn() -> int !Fail }}\n\
         fn leakBox(c: instance Fail) = {{\n\
             let f = fn() => perform c.die(\"x\")\n\
             Box {{ run: f }}\n\
         }}\n"
    );
    assert_escape(&box_only, "c", 5, "returns");
}

#[test]
fn spawn_channel_send_and_c_callbacks_reject_capabilities_at_escape_site() {
    let spawn_direct = format!(
        "{FAIL_EFFECT}\
         fn detach() = {{\n\
             handle Fail as h {{ die _m => 5 }}\n\
             await(spawn perform h.die(\"x\"))\n\
         }}\n"
    );
    assert_escape(&spawn_direct, "h", 4, "`spawn`");

    let spawn_carrier = format!(
        "{FAIL_EFFECT}\
         fn detachCarrier() = {{\n\
             handle Fail as h {{ die _m => 5 }}\n\
             let boom = fn() => perform h.die(\"x\")\n\
             await(spawn boom())\n\
         }}\n"
    );
    assert_escape(&spawn_carrier, "h", 5, "`spawn`");

    let send_carrier = format!(
        "{FAIL_EFFECT}\
         fn sendCarrier() = match Channel(1) {{\n\
             Success {{ value: ch }} => {{\n\
                 handle Fail as h {{ die _m => 1 }}\n\
                 let boom = fn() => perform h.die(\"x\")\n\
                 send(ch, boom)\n\
             }}\n\
             Failure {{ error: _ }} => {{}}\n\
         }}\n"
    );
    assert_escape(&send_carrier, "h", 6, "`send`");

    let extern_cb = format!(
        "{FAIL_EFFECT}\
         extern fn run_cb(cb: fn(int) -> int) -> int\n\
         fn toC() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             let boom = fn(_n) => perform h.die(\"x\")\n\
             run_cb(boom)\n\
         }}\n"
    );
    assert_escape(&extern_cb, "h", 6, "C callback");

    let builtin_cb = format!(
        "{FAIL_EFFECT}\
         fn toProcess() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             let cb = fn(_p, _k, _d) => {{ let _ = perform h.die(\"x\") }}\n\
             spawnProcess(\"echo hi\", cb)\n\
         }}\n"
    );
    assert_escape(&builtin_cb, "h", 5, "C callback");

    let select_send = format!(
        "{FAIL_EFFECT}\
         fn selectSend() = match Channel(1) {{\n\
             Success {{ value: ch }} => {{\n\
                 handle Fail as h {{ die _m => 1 }}\n\
                 let boom = fn() => perform h.die(\"x\")\n\
                 select {{ send(ch, boom) => 0 }}\n\
             }}\n\
             Failure {{ error: _ }} => 0\n\
         }}\n"
    );
    assert_escape(&select_send, "h", 6, "`send`");
}

#[test]
fn ml_flavor_enforces_capability_escape_rules_with_source_names() {
    let source = r#"effect Fail
    die : string => int
makeClosure () =
    handle Fail as h
        die _m => 1
    \() => perform h.die "x"
"#;
    let errors = crate::testutil::typecheck(osprey_syntax::Flavor::Ml, source);
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("`h`") && e.message.contains("escapes")),
        "{errors:?}"
    );

    let ml_curried_ok = r#"effect Store
    get : string => int
fetch : instance Store -> string -> int
fetch cap key = perform cap.get key
both : instance Store -> instance Store -> int
both first second = wrapAdd (perform first.get "a") (perform second.get "b")
passed () =
    handle Store as left
        get _ => 1
    handle Store as right
        get _ => 2
    wrapAdd (fetch left "a") (both left right)
"#;
    let ok_errors = crate::testutil::typecheck(osprey_syntax::Flavor::Ml, ml_curried_ok);
    assert!(ok_errors.is_empty(), "unexpected ML errors: {ok_errors:?}");

    let ml_partial_escape = r"effect Store
    get : string => int
fetch : instance Store -> string -> int
fetch cap key = perform cap.get key
escaped () =
    handle Store as left
        get _ => 1
    fetch left
";
    let partial_errors = crate::testutil::typecheck(osprey_syntax::Flavor::Ml, ml_partial_escape);
    assert!(
        partial_errors
            .iter()
            .any(|e| e.message.contains("`left`") && e.message.contains("escapes")),
        "expected partial-application escape error, got: {partial_errors:?}"
    );

    let ml_curried_leak = r#"effect Store
    get : string => int
bothLeak : instance Store -> instance Store -> (Unit -> int)
bothLeak first second = \() => wrapAdd (perform first.get "a") (perform second.get "b")
"#;
    let leak_errors = crate::testutil::typecheck(osprey_syntax::Flavor::Ml, ml_curried_leak);
    assert!(
        leak_errors
            .iter()
            .any(|e| e.message.contains("returns") && e.message.contains("capability")),
        "expected curried leak error, got: {leak_errors:?}"
    );
}

#[test]
fn generic_calls_constructors_matches_and_local_fns_cannot_smuggle_capabilities() {
    let via_id = format!(
        "{FAIL_EFFECT}\
         fn id<T>(x: T) -> T = x\n\
         fn escapeId() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             id(fn() => perform h.die(\"x\"))\n\
         }}\n"
    );
    assert_escape(&via_id, "h", 5, "escapes");

    let via_positional_ctor = format!(
        "{FAIL_EFFECT}\
         type Box = Box {{ run: fn() -> int !Fail }}\n\
         fn escapeBox() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             Box(fn() => perform h.die(\"x\"))\n\
         }}\n"
    );
    assert_escape(&via_positional_ctor, "h", 5, "escapes");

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

    let via_match_return = format!(
        "{FAIL_EFFECT}\
         fn escapeMatch() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             match (fn() => perform h.die(\"x\")) {{\n\
                 f => f\n\
             }}\n\
         }}\n"
    );
    assert_escape(&via_match_return, "h", 5, "escapes");
}

#[test]
fn matches_local_fns_pipes_and_masks_cannot_smuggle_capabilities() {
    let via_match_spawn_and_send = format!(
        "{FAIL_EFFECT}\
         fn escapeMatchSpawn() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             match (fn() => perform h.die(\"x\")) {{\n\
                 f => await(spawn f())\n\
             }}\n\
         }}\n"
    );
    assert_escape(&via_match_spawn_and_send, "h", 5, "`spawn`");

    let via_local_fn = format!(
        "{FAIL_EFFECT}\
         fn escapeLocalFn() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             fn leak() = perform h.die(\"x\")\n\
             leak\n\
         }}\n"
    );
    assert_escape(&via_local_fn, "h", 5, "escapes");

    let via_box_send = format!(
        "{FAIL_EFFECT}\
         type Box = Box {{ run: fn() -> int !Fail }}\n\
         fn escapeBoxSend() = match Channel(1) {{\n\
             Success {{ value: ch }} => {{\n\
                 handle Fail as h {{ die _m => 1 }}\n\
                 send(ch, Box(fn() => perform h.die(\"x\")))\n\
             }}\n\
             Failure {{ error: _ }} => {{}}\n\
         }}\n"
    );
    assert_escape(&via_box_send, "h", 6, "`send`");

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

    let via_pipe = format!(
        "{FAIL_EFFECT}\
         fn id<T>(x: T) -> T = x\n\
         fn escapePipe() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             (fn() => perform h.die(\"x\")) |> id\n\
         }}\n"
    );
    assert_escape(&via_pipe, "h", 5, "escapes");

    let via_mask = format!(
        "{FAIL_EFFECT}\
         effect Other {{ ping: fn() -> int }}\n\
         fn escapeMask() = {{\n\
             handle Fail as h {{ die _m => 1 }}\n\
             mask Other {{ fn() => perform h.die(\"x\") }}\n\
         }}\n"
    );
    assert_escape(&via_mask, "h", 5, "escapes");

    let plain_apply_allowed = format!(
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
    );
    ok(&plain_apply_allowed);
}

#[test]
fn capability_cannot_escape_through_handler_return_clause_arms_or_inner_regions() {
    for (source, cap, line) in [
        ("effect Ping { ping: fn() -> int }\nfn leakReturn(tag: int) = {\n  handle Ping as h { ping => tag\n    return _v => fn() => perform h.ping() }\n  0\n}\n", "h", 4),
        ("effect Ping { control ping: fn() -> int }\nfn leakArm() = {\n  handle Ping as h { ping => fn() => perform h.ping() }\n  let _ = perform h.ping()\n  fn() => 0\n}\n", "h", 3),
        ("effect Outer { ask: fn() -> int }\neffect Inner { control trig: fn() -> int }\nfn escapeOuterArm() = {\n  handle Outer as out { ask => 99 }\n  { handle Inner as inn { trig => fn() => perform out.ask() }\n    let _ = perform inn.trig()\n    fn() => 0 }\n}\n", "out", 5),
        ("effect Outer { ask: fn() -> int }\neffect Inner { trig: fn() -> int }\nfn escapeOuterRet() = {\n  handle Outer as out { ask => 99 }\n  { handle Inner as inn { trig => 1\n      return _v => fn() => perform out.ask() }\n    0 }\n}\n", "out", 6),
        ("effect Fail { die: fn(string) -> int }\nfn escapeMutual() = {\n  handle Fail as h { die _m => 1 }\n  fn first() = second()\n  fn second() = perform h.die(\"x\")\n  first\n}\n", "h", 6),
    ] {
        assert_escape(source, cap, line, "escapes");
    }
    let both = "effect Outer { ask: fn() -> int }\neffect Inner { control trig: fn() -> int }\nfn escapeBoth() = {\n  handle Outer as out { ask => 99 }\n  { handle Inner as inn { trig => fn() => perform inn.trig() }\n    fn() => perform out.ask() }\n}\n";
    assert_escape(both, "inn", 5, "escapes");
    assert_escape(both, "out", 6, "escapes");
    for ml in [
        "effect Ping\n    ping : Unit => int\nleakRet () =\n    handle Ping as h\n        ping => 1\n        return _v => \\() => perform h.ping ()\n    0\n",
        "effect Ping\n    control ping : Unit => int\nleakArm () =\n    handle Ping as h\n        ping => \\() => perform h.ping ()\n    _ = perform h.ping ()\n    \\() => 0\n",
    ] {
        let errs = crate::testutil::typecheck(osprey_syntax::Flavor::Ml, ml);
        assert!(errs.iter().any(|e| e.message.contains("`h`") && e.message.contains("escapes")), "{errs:?}");
    }
    for (source, cap, line) in [
        ("effect Ping { ask: fn() -> int\n  control give: fn(fn() -> int) -> int }\nfn smuggleArm() = {\n  handle Ping as h { ask => 1\n    give cb => cb }\n  let _ = perform h.give(fn() => perform h.ask())\n  fn() => 0\n}\n", "h", 6),
        ("effect Save { save: fn(fn() -> int) -> Unit }\neffect Ping { ask: fn() -> int }\nfn smuggleMut() = {\n  mut box = fn() => 0\n  handle Save { save f => { box = f } }\n  { handle Ping as h { ask => 99 }\n    perform Save.save(fn() => perform h.ask()) }\n  box()\n}\n", "h", 7),
    ] {
        assert_escape(source, cap, line, "perform");
    }
    ok("effect Ping { ping: fn() -> int }\neffect Log { log: fn(int) -> Unit }\nfn consumed() -> int = {\n  handle Ping as h { ping => 7\n return f => f() }\n  fn() => perform h.ping()\n}\nfn discarded() = {\n  handle Ping as h { ping => 7\n return _f => fn() => 42 }\n  fn() => perform h.ping()\n}\nfn plainPerformArg() -> int = {\n  handle Log { log _n => 0 }\n  handle Ping as h { ping => 7 }\n  perform Log.log(perform h.ping())\n  0\n}\n");
}
