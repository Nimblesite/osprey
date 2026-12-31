//! `osprey --deps`: what a program reads, or a refusal.

use super::run_source;

#[test]
fn deps_refuses_a_file_that_did_not_parse() {
    // [STAGE-SIGNALS-EXACT] A dependency set is only exact if it is derived
    // from a program that exists. Parsing is best-effort, so a broken file
    // still yields a partial tree, and reading dependencies off it prints
    // FEWER than the source asks for — with no way to tell that apart from a
    // view that genuinely reads nothing. A wrongly empty dirty set is a
    // subtree that never rebuilds, which is the one bug [STAGE-SIGNALS-DIRTY]
    // exists to remove, so `--deps` must refuse rather than under-report.
    let out = run_source(
        "deps_unparsed",
        "static effect Signal<T> { read: fn( -> T }\n",
        &["--deps"],
    );
    assert_eq!(
        out.code,
        Some(1),
        "a file that did not parse must not report a dependency set; stdout={} stderr={}",
        out.stdout,
        out.stderr
    );
    assert!(
        out.stderr.contains("Osprey cannot read the code"),
        "the refusal must name the syntax error; stderr={}",
        out.stderr
    );
    assert!(
        out.stdout.trim().is_empty(),
        "no dependency line may be printed from a partial tree; stdout={}",
        out.stdout
    );

    let invalid = run_source(
        "deps_unknown_effect",
        "static effect Signal { read: fn() -> int }\nfn value() = perform Missing.read()\n",
        &["--deps"],
    );
    invalid.expect_stderr(
        1,
        &["The effect `Missing` is not declared here. Check its spelling, or declare or import it."],
        &[],
    );
    assert!(
        invalid.stdout.trim().is_empty(),
        "stdout={}",
        invalid.stdout
    );

    // The positive control: the same shape, parsing, still reports and exits 0.
    let ok = run_source(
        "deps_parsed",
        "type Count = { value: int }\nstatic effect Signal<T> { read: fn() -> T }\n         fn counterLabel() = \"count: ${(perform Signal<Count>.read()).value}\"\n",
        &["--deps"],
    );
    ok.expect_stdout(0, &["counterLabel: Signal<Count>.read"], &[]);

    let open = run_source(
        "deps_open_callback",
        "static effect Signal { read: fn() -> int }\nfn invoke(callback) = callback()\nfn reading() = perform Signal.read()\nfn widget() = invoke(reading)\n",
        &["--deps"],
    );
    open.expect_stdout(0, &["invoke: <unknown>", "widget: Signal.read"], &[]);
}
