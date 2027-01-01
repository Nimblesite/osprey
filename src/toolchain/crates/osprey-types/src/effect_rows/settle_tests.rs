//! Fixed-program recursive provenance must settle without erasing finite chains.
use super::{advance_return, ReturnHistory, Solve, Value};
use crate::effect_rows::{Callable, Index, Instances, KnownCallable, Summary};
use std::collections::BTreeSet;

const FUNCTION: usize = 0;
const SWEEPS: usize = 64;
const SETTLED_TAIL: usize = 8;
const RECURSIVE_STEP: &str =
    "type Step={next:fn()->Step}\nfn step()=Step{next:fn()=>step()}\nlet first=step()\n";

/// One unfolding of `type Step={next:fn()->Step}; fn step()=Step{next:fn()=>step()}`.
/// Parameter indices belong to fixed declarations; creating a new index each
/// sweep would demand stabilization of changing programs rather than one program.
fn fresh_return(depth: usize) -> Value {
    (0..depth).fold(Value::default(), |returned, _| Value {
        fields: [(
            "next".to_owned(),
            crate::effect_rows::Shared::new(returned_step(returned)),
        )]
        .into_iter()
        .collect(),
        ..Value::default()
    })
}

fn returned_step(returned: Value) -> Value {
    Value::from_callable(Callable::Known(crate::effect_rows::Shared::new(
        KnownCallable {
            parameters: Vec::new(),
            summary: Summary::default(),
            returned: Some(crate::effect_rows::Shared::new(returned)),
        },
    )))
}

/// Sweep `element` through `history`, returning each sweep's joined return.
fn swept_returns(
    element: impl Fn(usize) -> Value,
    history: &mut ReturnHistory,
) -> Vec<Option<Value>> {
    let mut before: Option<Value> = None;
    let mut returned = Vec::new();
    for sweep in 0..SWEEPS {
        let _ = advance_return(&mut before, element(sweep), FUNCTION, history);
        returned.push(before.clone());
    }
    returned
}

/// Every pair of returns in the settled tail must agree: the program reached a
/// fixed point instead of drifting for `SWEEPS` sweeps.
fn assert_settled(returned: &[Option<Value>], moving: &str) {
    let tail = returned.get(SWEEPS - SETTLED_TAIL..).unwrap_or_default();
    assert!(
        tail.windows(2).all(|pair| pair.first() == pair.last()),
        "{moving} after {SWEEPS} sweeps never reaches a fixed point"
    );
}

/// The `functions - 1` declarations that hand off to the next one, one per
/// line — the spine of every long-cycle test below.
fn chained(functions: usize, declaration: impl Fn(usize) -> String) -> String {
    (0..functions - 1)
        .map(declaration)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn recursive_returns_settle_at_existing_provenance_limits() {
    crate::effect_rows_tests::assert_accepted(RECURSIVE_STEP);
    let mut history = ReturnHistory::default();
    let returned = swept_returns(fresh_return, &mut history);
    assert_settled(&returned, "a return still moving");
}

#[test]
fn finite_returned_function_spines_keep_their_precise_provenance() {
    for depth in [20, 30] {
        let links = chained(depth, |index| format!("fn link{index}()=link{}", index + 1));
        let calls = "()".repeat(depth);
        let last = depth - 1;
        crate::effect_rows_tests::assert_accepted(&format!(
            "{links}\nfn link{last}()=7\nlet answer=link0{calls}\n"
        ));
    }
}

/// Fields one fixed declaration can return: a finite domain, so the sequence
/// below draws only on shapes the same program could produce.
const FIELDS: usize = 10;

/// A return whose every sweep differs from all earlier ones, as the proof
/// kernel's mutually recursive descent produced: sweep `n` returns the fields
/// set in the Gray code of `n`, so no value repeats within `2^FIELDS` sweeps
/// and no revisit ever triggers the join.
fn never_revisiting_return(sweep: usize) -> Value {
    let gray = sweep ^ (sweep >> 1);
    Value {
        fields: (0..FIELDS)
            .filter(|field| gray & (1 << field) != 0)
            .map(|field| {
                (
                    format!("field{field}"),
                    crate::effect_rows::Shared::new(Value::channel(field)),
                )
            })
            .collect(),
        ..Value::default()
    }
}

#[test]
fn recursive_returns_that_never_revisit_still_settle() {
    let mut history = ReturnHistory::new([FUNCTION].into());
    let returned = swept_returns(never_revisiting_return, &mut history);
    assert_settled(&returned, "a return that never revisits is still moving");
}

/// `relay0 … relay{n-1}` hand a callback around one cycle of `n` functions,
/// closed by the last relay's fallback call back to the first.
fn mutual_relay(functions: usize, handled: bool) -> String {
    let relays = chained(functions, |index| {
        format!("fn relay{index}(stop)=relay{}(stop)", index + 1)
    });
    let last = functions - 1;
    let call = "let callback=relay0(true)\ncallback()";
    let body = if handled {
        format!("handle Alarm {{ ring => 7 }}\n{call}")
    } else {
        call.to_owned()
    };
    format!(
        "effect Alarm{{ring:fn()->int}}\n{relays}\n\
         fn relay{last}(stop)=if stop {{ fn()=>perform Alarm.ring() }} else {{ relay0(true) }}\n\
         let answer={{\n{body}\n}}\n"
    )
}

#[test]
fn long_mutual_recursion_cycles_keep_their_precise_callback() {
    for functions in [4, 20, 30] {
        crate::effect_rows_tests::assert_accepted(&mutual_relay(functions, true));
        crate::effect_rows_tests::assert_rejected_with(
            &mutual_relay(functions, false),
            &["Alarm.ring"],
        );
    }
}

/// `spine0 … spine{n-1}` each return a closure calling the next, so the entry
/// unwraps `n - 1` closures; the last spine's fallback reaches back to the
/// first, making all of them one cycle whose return grows for `n` sweeps.
fn mutual_spine(functions: usize, tail: &str, handled: bool) -> String {
    let spines = chained(functions, |index| {
        format!("fn spine{index}(stop)=fn()=>spine{}(true)", index + 1)
    });
    let last = functions - 1;
    let call = format!("spine0(true){}", "()".repeat(last));
    let body = if handled {
        format!("handle Alarm {{ ring => 7 }}\n{call}")
    } else {
        call
    };
    format!(
        "effect Alarm{{ring:fn()->int}}\nfn finish(callback)=0\n{spines}\n\
         fn spine{last}(stop)={{\nlet ignored=if stop {{ 0 }} else {{ finish(spine0(true)) }}\n{tail}\n}}\n\
         let answer={{\n{body}\n}}\n"
    )
}

#[test]
fn long_recursive_spines_keep_their_precise_provenance() {
    for functions in [4, 20, 30] {
        crate::effect_rows_tests::assert_accepted(&mutual_spine(functions, "7", false));
        crate::effect_rows_tests::assert_accepted(&mutual_spine(
            functions,
            "perform Alarm.ring()",
            true,
        ));
        crate::effect_rows_tests::assert_rejected_with(
            &mutual_spine(functions, "perform Alarm.ring()", false),
            &["Alarm.ring"],
        );
    }
}

fn nested_try(depth: usize, inner: &str) -> String {
    (0..depth).fold(inner.to_owned(), |acc, _| {
        format!(
            "(match try ({acc}) {{ Success {{ value }} => value  Error {{ message: _ }} => 0 }})"
        )
    })
}

fn nested_try_let(depth: usize, inner: &str) -> String {
    (0..depth).fold(inner.to_owned(), |acc, _| {
        format!(
            "match try {{\nlet r = {acc}\nr\n}} {{ Success {{ value }} => value  Error {{ message: _ }} => 0 }}"
        )
    })
}

#[test]
fn nested_try_scales_without_exponential_blowup() {
    for depth in [8, 16, 24] {
        let accepted = format!(
            "fn f(x: int) -> int = {}\nlet answer = f(1)\n",
            nested_try(depth, "x + 1")
        );
        crate::effect_rows_tests::assert_accepted(&accepted);
    }
    for depth in [8, 16] {
        let accepted = format!(
            "fn f(x: int) -> int = {}\nlet answer = f(1)\n",
            nested_try_let(depth, "x + 1")
        );
        crate::effect_rows_tests::assert_accepted(&accepted);
    }
    for source in [
        nested_try(16, "x + perform Alarm.ring()"),
        nested_try_let(16, "x + perform Alarm.ring()"),
    ] {
        let unhandled = format!(
            "effect Alarm {{ ring: fn() -> int }}\nfn f(x: int) -> int = {source}\nlet answer = f(1)\n"
        );
        crate::effect_rows_tests::assert_rejected_with(&unhandled, &["Alarm.ring"]);
    }
}

#[test]
fn return_clause_callback_and_block_assignment_keep_exact_provenance() {
    let return_calls_param = "\
        effect Alarm { ring: fn() -> int }\n\
        effect Ask { control abort stop: fn() -> never }\n\
        let answer = {\n\
            handle Ask {\n\
                stop => 0\n\
                return cb => cb()\n\
            }\n\
            fn() => perform Alarm.ring()\n\
        }\n";
    crate::effect_rows_tests::assert_rejected_with(return_calls_param, &["Alarm.ring"]);
    let nested_send = "\
        effect Alarm { ring: fn() -> int }\n\
        let answer = match Channel(1) {\n\
            Success { value: channel } => {\n\
                let _ = try {\n\
                    let inner = {\n\
                        send(channel, fn() => perform Alarm.ring())\n\
                        1\n\
                    }\n\
                    inner + 1\n\
                }\n\
                let received = recv(channel)\n\
                received()\n\
            }\n\
            Error { message: _ } => 0\n\
        }\n";
    crate::effect_rows_tests::assert_rejected_with(nested_send, &["Alarm.ring"]);
}

#[test]
fn resuming_and_aborting_arms_keep_exact_continuation_and_parameter_provenance() {
    let via_param = "\
        effect Alarm { ring: fn() -> int }\n\
        effect Ask { control get: fn(fn() -> int) -> int  control abort stop: fn() -> never }\n\
        let answer = {\n\
            handle Ask {\n\
                get cb => resume(cb())\n\
                stop => 0\n\
            }\n\
            perform Ask.get(fn() => perform Alarm.ring())\n\
        }\n";
    crate::effect_rows_tests::assert_rejected_with(via_param, &["Alarm.ring"]);
    let via_resume = "\
        effect Alarm { ring: fn() -> int }\n\
        effect Ask { control first: fn() -> int  control second: fn() -> int  control abort stop: fn() -> never }\n\
        let answer = {\n\
            handle Ask {\n\
                first => {\n\
                    let after = resume(1)\n\
                    after()\n\
                }\n\
                second => {\n\
                    let after = resume(2)\n\
                    after()\n\
                }\n\
                stop => 0\n\
            }\n\
            let _ = perform Ask.first()\n\
            let _ = perform Ask.second()\n\
            fn() => perform Alarm.ring()\n\
        }\n";
    crate::effect_rows_tests::assert_rejected_with(via_resume, &["Alarm.ring"]);
}

const C_BOUNDARY_HEADER: &str = "effect Boom { control abort stop: fn() -> never }\n\
                                 extern fn c_run(cb: fn(int) -> int) -> int ![]\n";

fn assert_boundary_control(label: &str, body: &str, kind: &str, line: u32) {
    let source = format!("{C_BOUNDARY_HEADER}{body}");
    let errors = crate::testutil::check(&source);
    let found = errors
        .iter()
        .find(|e| e.message.contains(kind) && e.message.contains("Boom.stop"));
    let Some(error) = found else {
        panic!("{label}: expected {kind} Boom.stop diagnostic, got {errors:?}");
    };
    assert_eq!(
        error.position.map(|pos| pos.line),
        Some(line),
        "{label}: wrong line in {error:?}"
    );
}

#[test]
fn c_callbacks_and_spawn_reject_control_across_aliases_forwards_and_builtins_with_exact_lines() {
    assert_boundary_control(
        "local lambda alias",
        "fn main() = {\n    handle Boom { stop => 0 }\n    let cb = fn(_x) => perform Boom.stop()\n    c_run(cb)\n}\n",
        "C callback",
        6,
    );
    assert_boundary_control(
        "resolved function alias",
        "fn bad(_x) = perform Boom.stop()\nfn main() = {\n    handle Boom { stop => 0 }\n    let alias = bad\n    c_run(alias)\n}\n",
        "C callback",
        7,
    );
    assert_boundary_control(
        "forwarded extern parameter",
        "fn forward(cb) = c_run(cb)\nfn relay(cb) = forward(cb)\nfn main() = {\n    handle Boom { stop => 0 }\n    let bad = fn(_x) => perform Boom.stop()\n    relay(bad)\n}\n",
        "C callback",
        8,
    );
    assert_boundary_control(
        "builtin spawnProcess callback",
        "fn main() = {\n    handle Boom { stop => 0 }\n    let cb = fn(_p, _k, _d) => { let _ = perform Boom.stop() }\n    let _ = spawnProcess(\"echo hi\", cb)\n    0\n}\n",
        "C callback",
        6,
    );
    // [BUILTIN-PROCESS-SPAWN-ARGV] The callback is the fifth parameter.
    assert_boundary_control(
        "builtin spawnArgv callback",
        "fn main() = {\n    handle Boom { stop => 0 }\n    let cb = fn(_p, _k, _d) => { let _ = perform Boom.stop() }\n    let _ = spawnArgv(\"echo hi\", [\"a\"], \"\", [\"null\", \"pipe\", \"pipe\"], cb)\n    0\n}\n",
        "C callback",
        6,
    );
    assert_boundary_control(
        "builtin httpListen callback",
        "fn main() = {\n    handle Boom { stop => 0 }\n    let reply = fn(_m, _p, _h, _b) => perform Boom.stop()\n    let _ = httpListen(1, reply)\n    0\n}\n",
        "C callback",
        6,
    );
    assert_boundary_control(
        "spawn body control line",
        "fn main() = {\n    handle Boom { stop => 0 }\n    let _ = 1\n    await(spawn perform Boom.stop())\n}\n",
        "`spawn`",
        6,
    );
    let clean = format!(
        "{C_BOUNDARY_HEADER}\
         fn forward(cb) = c_run(cb)\n\
         fn handled(_x) = {{\n    handle Boom {{ stop => 0 }}\n    perform Boom.stop()\n}}\n\
         fn main() = {{\n\
             let _ = forward(fn(x) => wrapAdd(x, 1))\n\
             let _ = c_run(handled)\n\
             let spawned = spawnProcess(\"echo hi\", fn(_p, _k, _d) => print(\"ok\"))\n\
             let argv = spawnArgv(\"echo hi\", [\"a\"], \"\", [\"null\", \"pipe\", \"pipe\"], fn(_p, _k, _d) => print(\"ok\"))\n\
             0\n\
         }}\n"
    );
    crate::effect_rows_tests::assert_accepted(&clean);
}

#[test]
fn c_callbacks_reject_lambda_wrapped_params_and_unresolved_dynamic_callbacks() {
    assert_boundary_control(
        "lambda wrapper around parameter",
        "fn wrap(cb) = c_run(fn(x) => cb(x))\nfn main() = {\n    handle Boom { stop => 0 }\n    wrap(fn(_x) => perform Boom.stop())\n}\n",
        "C callback",
        6,
    );
    assert_boundary_control(
        "two-level lambda wrapper around parameter",
        "fn wrap1(cb) = c_run(fn(x) => cb(x))\nfn wrap2(f) = wrap1(fn(y) => f(y))\nfn main() = {\n    handle Boom { stop => 0 }\n    wrap2(fn(_x) => perform Boom.stop())\n}\n",
        "C callback",
        7,
    );
    assert_boundary_control(
        "record-field callback invoked inside C wrapper",
        "type Hooks = { onTick: fn(int) -> int }\nfn register(h: Hooks) = c_run(fn(x) => h.onTick(x))\nfn main() = {\n    handle Boom { stop => 0 }\n    register(Hooks { onTick: fn(_x) => perform Boom.stop() })\n}\n",
        "C callback",
        7,
    );
    assert_boundary_control(
        "piped callback to extern",
        "fn main() = {\n    handle Boom { stop => 0 }\n    (fn(_x) => perform Boom.stop()) |> c_run\n}\n",
        "C callback",
        5,
    );

    let dynamic_from_list = format!(
        "{C_BOUNDARY_HEADER}\
         fn id(x: int) -> int = x\n\
         fn main() = {{\n\
             handle Boom {{ stop => 0 }}\n\
             let cbs = [fn(_x) => perform Boom.stop()]\n\
             c_run(listGet(cbs, 0) ?: id)\n\
         }}\n"
    );
    let errors = crate::testutil::check(&dynamic_from_list);
    assert!(
        errors.iter().any(|e| e.message.contains("C callback")),
        "expected C callback rejection for dynamic listGet callback, got: {errors:?}"
    );

    let unknown_from_extern = format!(
        "{C_BOUNDARY_HEADER}\
         extern fn foreign_cb() -> fn(int) -> int ![]\n\
         fn main() = c_run(foreign_cb())\n"
    );
    let errors = crate::testutil::check(&unknown_from_extern);
    assert!(
        errors.iter().any(|e| e.message.contains("C callback")),
        "expected C callback rejection for opaque extern callback, got: {errors:?}"
    );

    let clean_wrapped = format!(
        "{C_BOUNDARY_HEADER}\
         fn wrap(cb) = c_run(fn(x) => cb(x))\n\
         fn wrapHandled(cb) = c_run(fn(x) => {{\n\
             handle Boom {{ stop => 0 }}\n\
             cb(x)\n\
         }})\n\
         fn main() = {{\n\
             let _ = wrap(fn(x) => wrapAdd(x, 1))\n\
             wrapHandled(fn(_x) => perform Boom.stop())\n\
         }}\n"
    );
    crate::effect_rows_tests::assert_accepted(&clean_wrapped);
}

#[test]
fn sparse_sweep_leaves_unread_return_trees_in_place() {
    let parsed = osprey_syntax::parse_program("fn active()=1\nfn unused()=2\n");
    assert_eq!(parsed.errors, []);
    let index = Index::collect(&parsed.program);
    let callees = crate::effect_rows::recursion::Callees::of(&index);
    let solve = Solve {
        index: &index,
        instances: &Instances::default(),
        statements: &parsed.program.statements,
        callees: &callees,
    };
    let trees = |unread| {
        let mut rows = vec![Summary::default(); 2];
        let mut returns = vec![None, Some(unread)];
        let mut reads = crate::effect_rows::worklist::Inputs::new(2);
        crate::effect_rows::provenance::measured_clones(|| {
            solve.sweep(
                BTreeSet::from([0]),
                (&mut rows, &mut returns),
                &mut ReturnHistory::default(),
                &mut reads,
                &mut None,
            )
        })
    };
    assert_eq!(
        trees(Value::default()),
        trees(crate::effect_rows::model_values::snapshot_value())
    );
}
