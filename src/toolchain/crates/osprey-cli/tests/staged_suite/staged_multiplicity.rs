//! Multiplicity — the second axis of `docs/specs/language/0017-AlgebraicEffects.md`
//! ([MULTI-AXIS]).
//!
//! Stage says WHEN a request is answered; multiplicity says HOW MANY TIMES. A
//! handler that resumes twice re-runs the remainder of the handled
//! computation, so a body that sends an email sends it twice; a handler that
//! never resumes ends the computation where it stands. Those are different
//! programs, they cost different amounts to represent, and they run on
//! different targets — so an effect row that cannot tell them apart is
//! under-specified.
//!
//! The stage axis lives in `staged_effects.rs`; the two share
//! `common::staging` because they are two axes of one declaration.

use super::staging;

use osprey_syntax::Flavor;
use staging::{assert_rejected, compile_for_target, compile_staged};

// --- Multiplicity: the second axis of the same declaration [MULTI-AXIS] -----

/// The `__osprey_coro_suspend` call sites in `source`'s IR — one per `perform`
/// that pays for a continuation.
fn suspend_sites(source: &str) -> usize {
    compile_staged(source)
        .lines()
        .filter(|line| line.contains("call") && line.contains("__osprey_coro_suspend"))
        .count()
}

/// One effect, one arm that resumes and one that never does. `MIXED_ABORT`
/// declares the non-resuming operation `abort`; `MIXED_UNDECLARED` is the same
/// program without the keyword, and is the control that proves the assertion
/// below can fail.
const MIXED_ABORT: &str = r#"
effect Job {
    control step: fn(int) -> int
    control abort quit: fn(string) -> never
}
fn run() = {
    let a = perform Job.step(1)
    let b = perform Job.quit("stop")
    satAdd(a, b)
}
fn main() = {
    let v = {
        handle Job {
            step n => resume(n)
            quit reason => 0
        }
        run()
    }
    print("v=${v}")
}
"#;

/// `MIXED_ABORT` with the `abort` keyword (and so the explicit `control`) removed.
fn mixed_undeclared() -> String {
    MIXED_ABORT.replacen(
        "control abort quit: fn(string) -> never",
        "quit: fn(string) -> int",
        1,
    )
}

#[test]
fn the_undeclared_control_pays_for_a_continuation_at_every_perform_site() {
    // [MULTI-COST] The cost table is a contract, not an aspiration, in the same
    // way [STAGE-RESIDUE] is: an `abort` perform site must not allocate a
    // continuation, because the declaration says the arm never resumes.
    //
    // That saving is the evidence-passing item of docs/plans/safety/error-model.md
    // (Abort lowering). What is measurable NOW is the baseline it must beat: without the keyword, BOTH perform sites
    // pay, including the one whose arm never resumes. Pinning it here means the
    // phase-4 measurement is a comparison against a recorded number rather than
    // against a memory.
    assert_eq!(
        suspend_sites(&mixed_undeclared()),
        2,
        "without the keyword every perform site of a resuming region pays for a continuation"
    );
}

/// Every multiplicity violation the checker rejects: the program, the needles
/// its diagnostics must all contain, and what the rejection means.
const REJECTED: &[(&str, &[&str], &str)] = &[
    // resuming an undeclared operation twice is a compile error.
    // [MULTI-COMPAT] [MULTI-HANDLE-ONCE] The one place this axis narrows. An
    // undecorated operation is `once`, which is what the runtime already
    // enforces, so a program that resumes one continuation twice aborts at run
    // time TODAY ("fatal: continuation already resumed") and must be rejected
    // at compile time instead — the same program rejected earlier, not a
    // program that stops working.
    //
    // The check must be syntactic over the arm, never deferred to the runtime
    // guard in src/toolchain/compiler/runtime/effects_coro.c: that guard is a defensive
    // backstop, and a language that can see the arm has no excuse to use it as
    // the normal rejection path.
    (
        r#"
effect Choose { control pick: fn() -> int }
fn both() = satAdd(perform Choose.pick(), 1)
fn main() = {
    let total = {
        handle Choose {
            pick => {
                let a = resume(10)
                let b = resume(20)
                satAdd(a, b)
            }
        }
        both()
    }
    print("total=${total}")
}
"#,
        &["Choose.pick", "once"],
        "expected a compile-time one-shot rejection naming the operation",
    ),
    // an abort arm that resumes is rejected.
    // [MULTI-HANDLE-ABORT] An arm for an `abort` operation must not resume:
    // its value answers the whole region and the `perform` never returns.
    (
        r#"
effect Fail { control abort fail: fn(string) -> never }
fn risky() = perform Fail.fail("nope")
fn main() = {
    let outcome = {
        handle Fail {
            fail reason => resume(0)
        }
        risky()
    }
    print("outcome=${outcome}")
}
"#,
        &["Fail.fail", "abort"],
        "expected the abort-arm rejection naming the arm",
    ),
    // [MULTI-DECL-ABORT-RESULT] an abort operation returns `never`; any other
    // declared result is rejected at the declaration, naming the type.
    (
        "effect Job { control abort quit: fn(string) -> Result<int, string> }\nfn main() = print(\"\")\n",
        &["Job.quit", "`abort`", "`Result<int, string>`", "Declare its result `never`"],
        "expected the abort result-type rejection",
    ),
    // multiplicity on a static operation is rejected.
    // [MULTI-AXIS-STATIC] Static effects sit outside the lattice:
    // [STAGE-STATIC-TAIL] pins them at exactly-once-in-tail-position, the one
    // point where a continuation need not exist. Accepting a multiplicity
    // there would imply a choice the stage has already made.
    (
        r#"
static effect Parallel { control once forEach: fn(int) -> int }
fn main() = {
    let v = {
        handle static Parallel {
            forEach n => n
        }
        perform Parallel.forEach(4)
    }
    print("${v}")
}
"#,
        &["Parallel.forEach", "multiplicity"],
        "expected multiplicity-on-static rejection",
    ),
    // [MULTI-DEFERRED] Multishot is a non-goal: `control many` is rejected at
    // its declaration, naming the operation, before any handler is checked.
    (
        r#"
effect Choice { control many pick: fn(int) -> int }
fn main() = {
    let best = {
        handle Choice {
            pick option => resume(option)
        }
        perform Choice.pick(3)
    }
    print("best=${best}")
}
"#,
        &[
            "Choice.pick",
            "`many`",
            "multishot continuations are not supported",
        ],
        "expected the deferred `many` declaration to be rejected",
    ),
    // [MULTI-DEFERRED] `replayable` only governs replay, so it goes with `many`.
    (
        r#"
effect Journal { replayable note: fn(string) -> Unit }
fn main() = {
    handle Journal {
        note t => print(t)
    }
    perform Journal.note("x")
}
"#,
        &["Journal.note", "`replayable`", "Remove `replayable`"],
        "expected the deferred `replayable` marker to be rejected",
    ),
];

/// [FLAVOR-PYTHON-HANDLER] All three frontends must name the same operation
/// and reject it for the same reason, including through a named handler.
#[test]
fn multiplicity_rejections_agree_across_three_flavors() {
    for (case, sources) in [
        (
            "once",
            [
                "effect Choose { control pick: fn() -> int }\nfn trial() = {\nhandle Choose { pick => satAdd(resume(1), resume(2)) }\nperform Choose.pick()\n}\nprint(trial())\n",
                "effect Choose\n    control pick : Unit => int\ntrial () =\n    handle Choose\n        pick => satAdd (resume 1) (resume 2)\n    perform Choose.pick ()\nprint (trial ())\n",
                "@effect\nclass Choose:\n    @control\n    def pick() -> int: ...\n@handler(Choose)\nclass choose:\n    def pick():\n        return satAdd(resume(1), resume(2))\nprint(choose(lambda: perform(Choose.pick())))\n",
            ],
        ),
        (
            "abort",
            [
                "effect Fail { control abort stop: fn() -> never }\nfn trial() = {\nhandle Fail { stop => resume(1) }\nperform Fail.stop()\n}\nprint(trial())\n",
                "effect Fail\n    control abort stop : Unit => never\ntrial () =\n    handle Fail\n        stop => resume 1\n    perform Fail.stop ()\nprint (trial ())\n",
                "from typing import NoReturn\n@effect\nclass Fail:\n    @control\n    @abort\n    def stop() -> NoReturn: ...\n@handler(Fail)\nclass fail:\n    def stop():\n        return resume(1)\nprint(fail(lambda: perform(Fail.stop())))\n",
            ],
        ),
        (
            "abort result",
            [
                "effect Fail { control abort stop: fn() -> int }\nfn trial() = {\nhandle Fail { stop => 1 }\nperform Fail.stop()\n}\nprint(trial())\n",
                "effect Fail\n    control abort stop : Unit => int\ntrial () =\n    handle Fail\n        stop => 1\n    perform Fail.stop ()\nprint (trial ())\n",
                "@effect\nclass Fail:\n    @control\n    @abort\n    def stop() -> int: ...\n@handler(Fail)\nclass fail:\n    def stop():\n        return 1\nprint(fail(lambda: perform(Fail.stop())))\n",
            ],
        ),
        (
            "static",
            [
                "static effect Choice { control once pick: fn() -> int }\nfn trial() = {\nhandle static Choice { pick => 3 }\nperform Choice.pick()\n}\nprint(trial())\n",
                "static effect Choice\n    control once pick : Unit => int\ntrial () =\n    handle static Choice\n        pick => 3\n    perform Choice.pick ()\nprint (trial ())\n",
                "@static_effect\nclass Choice:\n    @control\n    @once\n    def pick() -> int: ...\n@static_handler(Choice)\nclass choose:\n    def pick():\n        return 3\nprint(choose(lambda: perform(Choice.pick())))\n",
            ],
        ),
        (
            "deferred",
            [
                "effect Choice { control many pick: fn() -> int }\neffect Audit { write: fn(int) -> Unit }\nfn work() = { let n = perform Choice.pick()\nperform Audit.write(n)\nn }\nfn trial() = { handle Audit { write n => print(n) }\nhandle Choice { pick => resume(1) }\nwork() }\nprint(trial())\n",
                "effect Choice\n    control many pick : Unit => int\neffect Audit\n    write : int => Unit\nwork () =\n    n = perform Choice.pick ()\n    perform Audit.write n\n    n\ntrial () =\n    handle Audit\n        write n => print n\n    handle Choice\n        pick => resume 1\n    work ()\nprint (trial ())\n",
                "@effect\nclass Choice:\n    @control\n    @many\n    def pick() -> int: ...\n@effect\nclass Audit:\n    def write(n: int) -> None: ...\n@handler(Choice)\nclass choose:\n    def pick():\n        return resume(1)\n@handler(Audit)\nclass silent:\n    def write(n):\n        print(n)\ndef work():\n    n = perform(Choice.pick())\n    perform(Audit.write(n))\n    return n\nprint(silent(lambda: choose(work)))\n",
            ],
        ),
    ] {
        let [default, ml, python] = sources;
        let expected = staging::diagnostics(default, Flavor::Default);
        assert!(
            !expected.is_empty(),
            "{case}: Default accepted the invalid use"
        );
        for (source, flavor) in [(ml, Flavor::Ml), (python, Flavor::Python)] {
            assert_eq!(
                staging::diagnostics(source, flavor),
                expected,
                "{case}: {flavor}"
            );
        }
    }
}

#[test]
fn every_multiplicity_violation_is_rejected_naming_its_operation() {
    for (source, needles, why) in REJECTED {
        assert_rejected(source, Flavor::Default, needles, why);
    }
}

const ONCE_ON_WASM: &str = r#"
effect Async { control once await: fn(int) -> int }
fn pipeline() = satAdd(perform Async.await(1), 1)
fn main() = {
    let v = {
        handle Async {
            await t => resume(t)
        }
        pipeline()
    }
    print("v=${v}")
}
"#;

#[test]
fn wasm32_names_the_once_continuation_it_cannot_yet_run() {
    // [MULTI-WASM] The stack-switching proposal specifies ONE-SHOT
    // continuations, so a `once` continuation is what wasm32 acquires when
    // that proposal lands. Until then the rejection names the operation.
    let (ok, err) = compile_for_target(ONCE_ON_WASM, "wasm32");
    assert!(!ok, "wasm32 cannot run Async.await's continuation yet");
    assert!(
        err.contains("Async.await"),
        "the rejection must name Async.await, got: {err}"
    );
}

/// Extract the LLVM IR of `@run` from a compiled module.
fn run_fn_ir(ir: &str) -> &str {
    let start = ir.find("define internal i64 @run(").unwrap_or(0);
    let body = ir.get(start..).unwrap_or(ir);
    body.split_inclusive("\n}").next().unwrap_or(body)
}

fn targets_label(line: &str, label: &str) -> bool {
    let needle = format!("label %{label}");
    line.match_indices(&needle).any(|(position, matched)| {
        line.get(position + matched.len()..).is_some_and(|suffix| {
            suffix
                .chars()
                .next()
                .is_none_or(|c| matches!(c, ',' | ' ' | '\t'))
        })
    })
}

/// True when `@run`'s block containing `satAdd` (`add i128`) has an incoming branch edge.
fn sat_add_block_is_reachable(fn_ir: &str) -> bool {
    let mut current = "";
    let mut sat_add = None;
    for line in fn_ir.lines().map(str::trim) {
        if let Some(lbl) = line.strip_suffix(':') {
            current = lbl;
        } else if line.contains("add i128") {
            sat_add = Some(current);
            break;
        }
    }
    sat_add.is_some_and(|lbl| {
        fn_ir
            .lines()
            .map(str::trim)
            .any(|l| l.starts_with("br ") && targets_label(l, lbl))
    })
}

#[test]
fn an_abort_perform_has_no_returning_edge() {
    // [MULTI-DECL-ABORT-RESULT] [MULTI-COST-ABORT] `Job.quit` returns `never`:
    // evidence-passing abort lowering routes it through `@__osprey_abort_lookup`
    // and transfers unconditionally to `%__abort.exit` so the `satAdd` block
    // after it has no incoming edge. The undeclared control is the falsifier:
    // there `quit` returns an `int`, uses handler dispatch, and keeps its
    // returning edge into `satAdd`.
    let abort_ir = compile_staged(MIXED_ABORT);
    let abort_run = run_fn_ir(&abort_ir);
    assert!(abort_run.contains("@__osprey_abort_lookup"));
    assert!(abort_run
        .lines()
        .any(|l| l.trim() == "br label %__abort.exit"));
    assert!(!sat_add_block_is_reachable(abort_run));

    let ret_ir = compile_staged(&mixed_undeclared());
    let ret_run = run_fn_ir(&ret_ir);
    assert!(!ret_run.contains("@__osprey_abort_lookup"));
    assert!(sat_add_block_is_reachable(ret_run));
}

/// The kernel model's verdict for one runtime declaration: `declError` in
/// `src/toolchain/benchmarks/proof/error-model/MultiDeferredAndUseProofs.lean` (1c).
/// `modifierError` speaks first; only then does an `abort` need `never`.
fn abort_result_verdict(modifier: &str, never: bool) -> Option<&'static str> {
    (modifier == "control abort" && !never).then_some("Declare its result `never`")
}

#[test]
fn abort_result_rule_matches_the_kernel_model() {
    // [MULTI-DECL-ABORT-RESULT] Every writable runtime modifier crossed with a
    // `never`, a scalar and a `Result` result: the abort row fires exactly when
    // the kernel model says, and never for any other modifier.
    let mut checked = 0;
    for modifier in ["", "control", "control once", "control abort"] {
        for (result, never) in [
            ("never", true),
            ("int", false),
            ("Result<int, string>", false),
        ] {
            let source =
                format!("effect Job {{ {modifier} quit: fn(string) -> {result} }}\nprint(\"\")\n");
            let found = staging::diagnostics(&source, Flavor::Default);
            let case = format!("`{modifier}` -> {result}");
            match abort_result_verdict(modifier, never) {
                Some(fragment) => {
                    assert!(found.contains(fragment), "{case}: {found}");
                    assert!(
                        found.contains("Job.quit") && found.contains(&format!("`{result}`")),
                        "{case}: {found}"
                    );
                }
                None => assert!(!found.contains("is declared `abort`"), "{case}: {found}"),
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 12);
}

#[test]
fn finally_rule_matches_the_kernel_model() {
    // [EFFECTS-FINALLY-TOTAL] `finallyAdmissible` in
    // src/toolchain/benchmarks/proof/error-model/DocAuditProofs.lean admits only a
    // value operation: an unhandled `abort` or `once` (bare `control` is `once`)
    // is rejected, and the same operation handled inside the clause is not.
    let mut checked = 0;
    for (modifier, result, admissible) in [
        ("", "int", true),
        ("control", "int", false),
        ("control once", "int", false),
        ("control abort", "never", false),
    ] {
        for inside in [false, true] {
            let call = if inside {
                "{ handle Op { go => 0 } perform Op.go() }"
            } else {
                "perform Op.go()"
            };
            let source = format!(
                "effect Op {{ {modifier} go: fn() -> {result} }}\neffect Log {{ note: fn(string) -> Unit }}\nfn run() = {{\nhandle Log {{\nnote line => print(line)\nfinally => print(\"closed ${{{call}}}\")\n}}\nperform Log.note(\"x\")\n}}\nfn main() = {{\nhandle Op {{ go => 0 }}\nrun()\n}}\n"
            );
            let found = staging::diagnostics(&source, Flavor::Default);
            let rejected = found.contains("The `finally` clause performs `Op.go`");
            assert_eq!(
                rejected,
                !(admissible || inside),
                "`{modifier}` inside={inside}: {found}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 8);
}

#[test]
fn never_bottom_rule_matches_the_kernel_model() {
    // [TYPE-NEVER-BOTTOM] `assignAll` in
    // src/toolchain/benchmarks/proof/error-model/MultiDeferredAndUseProofs.lean: two
    // elements drawn from `never`, `int` and `string`, written as a list and
    // passed through a generic call, are accepted exactly when no two values
    // disagree; a `never` decides nothing.
    let value = |kind| match kind {
        0 => "perform Refuse.refuse(\"x\")",
        1 => "1",
        _ => "\"s\"",
    };
    let mut checked = 0;
    for (left, right) in (0..3).flat_map(|l| (0..3).map(move |r| (l, r))) {
        let accepted = left == 0 || right == 0 || left == right;
        let (l, r) = (value(left), value(right));
        for expr in [format!("[{l}, {r}]"), format!("pair({l}, {r})")] {
            let source = format!(
                "effect Refuse {{ control abort refuse: fn(string) -> never }}\nfn pair(a, b) = [a, b]\nfn probe() = {{\n    handle Refuse {{\n        refuse why => why\n    }}\n    toString({expr})\n}}\nprint(probe())\n"
            );
            let found = staging::diagnostics(&source, Flavor::Default);
            assert_eq!(found.is_empty(), accepted, "{expr}: {found}");
            checked += 1;
        }
    }
    assert_eq!(checked, 18);
}

#[test]
fn boundary_rules_match_the_kernel_model() {
    // [ERR-FIBER] `spawnAdmissible` and `cCallbackAdmissible` in
    // src/toolchain/benchmarks/proof/error-model/DocAuditProofs.lean: a `spawn` body or
    // a C callback may still need a value operation, but an unhandled `abort`
    // or `once` (bare `control` is `once`) is rejected even under a handler
    // around it, and the same operation handled inside is not.
    let mut checked = 0;
    for (modifier, result, admissible) in [
        ("", "int", true),
        ("control", "int", false),
        ("control once", "int", false),
        ("control abort", "never", false),
    ] {
        for inside in [false, true] {
            let body = if inside {
                "{ handle Op { go => 0 } perform Op.go() }"
            } else {
                "perform Op.go()"
            };
            for (crossing, rejection) in [
                (
                    format!("await(spawn {body})"),
                    "The `spawn` body performs `Op.go`",
                ),
                (
                    format!("register(fn(n: int) -> int => {body}, 1)"),
                    "The C callback performs `Op.go`",
                ),
            ] {
                let source = format!(
                    "effect Op {{ {modifier} go: fn() -> {result} }}\nextern fn register(cb: fn(int) -> int, token: int) -> int\nfn main() = {{\nhandle Op {{ go => 1 }}\nprint(\"${{{crossing}}}\")\n}}\n"
                );
                let found = staging::diagnostics(&source, Flavor::Default);
                let case = format!("`{modifier}` inside={inside} {crossing}");
                assert_eq!(
                    found.contains(rejection),
                    !(admissible || inside),
                    "{case}: {found}"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 16);
}
