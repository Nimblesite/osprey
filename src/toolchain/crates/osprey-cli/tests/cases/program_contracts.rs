//! Whole-program contracts through the CLI: written type arguments, exit statuses, JSON stdin, the source graph, warning flags and hunt.

use super::{run_args, run_args_with_stdin, run_file, run_source, temp_dir, temp_osp, Out};
use std::path::Path;
use std::process::Command;

/// `prog` under `mode` plus `extra` flags, asserted accepted under that mode.
fn accepted(prog: &Path, mode: &str, extra: &[&str]) -> Out {
    let args: Vec<&str> = [mode].into_iter().chain(extra.iter().copied()).collect();
    let out = run_file(prog, &args);
    assert_eq!(out.code, Some(0), "{mode}: {}", out.stderr);
    out
}

/// An accepted quiet run prints nothing on stdout: the progress line is gone,
/// so only diagnostics could remain on stderr.
fn assert_quiet_accept(out: &Out) {
    assert_eq!(out.code, Some(0), "stderr={}", out.stderr);
    assert!(out.stdout.trim().is_empty(), "{}", out.stdout);
}

/// The whole call-site type-application pipeline — parse, check, lower, emit,
/// link, run — for the shape that has no other spelling: a binder appearing in
/// no parameter position. [TYPE-GENERICS-APPLY]
#[test]
fn a_written_type_argument_pins_an_instantiation_end_to_end() {
    let o = run_source(
        "turbofish_run",
        "fn identity<T>(x: T) -> T = x\n\
         fn emptyOf<T>() -> List<T> = []\n\
         fn pickOf<T, U>(first: T, second: U) -> T = first\n\
         let n = identity<int>(5)\n\
         let s = identity<string>(\"os\")\n\
         let nested = length(identity<List<int>>([1, 2]))\n\
         let empty = length(emptyOf<int>())\n\
         let kept = pickOf<int, string>(7, \"seven\")\n\
         print(\"n=${n} s=${s} nested=${nested} empty=${empty} kept=${kept}\")\n",
        &["--run"],
    );
    assert_eq!(o.code, Some(0), "stderr={}", o.stderr);
    assert_eq!(o.stdout, "n=5 s=os nested=2 empty=0 kept=7\n");
}

/// The ML twin of the same program prints the same bytes ([FLAVOR-IR-EQUIV]).
#[test]
fn the_ml_written_type_argument_prints_the_same_bytes() {
    let path = std::env::temp_dir().join("osprey_cli_e2e_turbofish_run_ml.ospml");
    drop(std::fs::write(
        &path,
        "identity<T> : T -> T\n\
         identity x = x\n\
         emptyOf<T> : Unit -> List<T>\n\
         emptyOf () = []\n\
         pickOf<T, U> : (T, U) -> T\n\
         pickOf (first, second) = first\n\
         n = identity<int> 5\n\
         s = identity<string> \"os\"\n\
         nested = length (identity<List<int>> [1, 2])\n\
         empty = length (emptyOf<int> ())\n\
         kept = pickOf<int, string> (7, \"seven\")\n\
         print \"n=${n} s=${s} nested=${nested} empty=${empty} kept=${kept}\"\n",
    ));
    let o = run_file(&path, &["--run"]);
    assert_eq!(o.code, Some(0), "stderr={}", o.stderr);
    assert_eq!(o.stdout, "n=5 s=os nested=2 empty=0 kept=7\n");
}

/// A written list that misses the declared binder count is rejected before
/// anything is emitted, naming both counts. [TYPE-GENERICS-APPLY]
#[test]
fn a_written_type_argument_count_mismatch_is_rejected_by_the_cli() {
    let o = run_source(
        "turbofish_arity",
        "fn identity<T>(x: T) -> T = x\n\
         print(\"${identity<int, string>(5)}\")\n",
        &["--check"],
    );
    o.expect_rejected(&[
        "The function `identity` takes 1 type argument, but 2 were given. Pass exactly 1.",
    ]);
}

/// A written argument contradicting the value argument is a type error, not a
/// silently ignored annotation. [TYPE-GENERICS-APPLY]
#[test]
fn a_contradicting_written_type_argument_is_rejected_by_the_cli() {
    let o = run_source(
        "turbofish_contradiction",
        "fn identity<T>(x: T) -> T = x\n\
         print(\"${identity<int>(\\\"text\\\")}\")\n",
        &["--check"],
    );
    o.expect_rejected(&["The types `int` and `string` do not match"]);
}

/// A program ends by returning: `main`'s integer is its exit status in every
/// flavor, and every other shape of program exits 0. [ENTRY-EXIT-STATUS]
#[test]
fn main_returning_an_integer_sets_the_exit_status_in_every_flavor() {
    for (name, source, status, stdout) in [
        (
            "default_3",
            "fn main() -> int = {\n print(\"failing\")\n 3\n}\n",
            3,
            "failing\n",
        ),
        ("default_0", "fn main() -> int = 0\n", 0, ""),
        ("default_255", "fn main() = 255\n", 255, ""),
        ("default_unit", "fn main() = print(\"fine\")\n", 0, "fine\n"),
        ("default_string", "fn main() = \"text\"\n", 0, ""),
        ("default_bool", "fn main() = true\n", 0, ""),
        (
            "default_script",
            "print(\"script\")\nlet x = 4\nprint(\"${x}\")\n",
            0,
            "script\n4\n",
        ),
        (
            "default_computed",
            "fn fails(n) = n > 2\nfn main() = match fails(3) {\n true => 7\n false => 0\n}\n",
            7,
            "",
        ),
    ] {
        let program = temp_osp(&format!("exit_status_{name}"), source);
        let run = run_file(&program, &["--run", "--quiet", "--no-warnings"]);
        assert_eq!(run.code, Some(status), "{name}: stderr={}", run.stderr);
        assert_eq!(run.stdout, stdout, "{name}");
    }
    for (name, extension, source, status) in [
        (
            "ml",
            "ospml",
            "main () =\n    print \"failing\"\n    3\n",
            3,
        ),
        ("ml_unit", "ospml", "main () = print \"fine\"\n", 0),
        (
            "python",
            "py",
            "# osprey: flavor=python\n\ndef main():\n    print(\"failing\")\n    return 3\n",
            3,
        ),
        (
            "python_none",
            "py",
            "# osprey: flavor=python\n\ndef main():\n    print(\"fine\")\n",
            0,
        ),
    ] {
        let directory =
            super::testkit::scratch_dir(&format!("exit_{name}")).expect("create temp dir");
        let program = directory.join(format!("exit.{extension}"));
        std::fs::write(&program, source).expect("write source");
        let run = run_file(&program, &["--run", "--quiet", "--no-warnings"]);
        assert_eq!(run.code, Some(status), "{name}: stderr={}", run.stderr);
        std::fs::remove_dir_all(&directory).expect("remove temp dir");
    }
    // A failed test outranks whatever `main` returned; a passing one defers to it.
    let failed = temp_osp(
        "exit_status_failed_test",
        "fn main() = {\n test(\"no\", fn() => expect(1, 2))\n 0\n}\n",
    );
    assert_eq!(
        run_file(&failed, &["--run", "--quiet", "--no-warnings"]).code,
        Some(1)
    );
    let passed = temp_osp(
        "exit_status_passed_test",
        "fn main() = {\n test(\"yes\", fn() => expect(1, 1))\n 9\n}\n",
    );
    assert_eq!(
        run_file(&passed, &["--run", "--quiet", "--no-warnings"]).code,
        Some(9)
    );
}

/// The GitHub Action's contract: one JSON line on stdin, `key=value` lines on stdout,
/// and the exit status of `main`. [GHA-FERRY-STDIN] [GHA-IO-CONTRACT] [ENTRY-EXIT-STATUS]
#[test]
fn a_json_line_on_stdin_becomes_outputs_and_an_exit_status() {
    let program = temp_osp(
        "gha_ferry",
        "fn member(members, name, position) = match listGet(members, position) {\n\
             Success { value } => match value {\n\
                 JsonMember(key, json) => if key == name { json } else { member(members, name, position + 1) }\n\
             }\n\
             Failure { error: _ } => JsonNull\n\
         }\n\
         fn answer(members) = match member(members, \"who\", 0) {\n\
             JsonString(who) => {\n\
                 print(\"greeting=hello ${who}\\nlength=${length(who)}\")\n\
                 0\n\
             }\n\
             _ => {\n\
                 print(\"error=who is required\")\n\
                 3\n\
             }\n\
         }\n\
         fn run() = match input() {\n\
             Some { value: line } => match jsonDecode(line) {\n\
                 Success { value } => match value {\n\
                     JsonObject(members) => answer(members)\n\
                     _ => 2\n\
                 }\n\
                 Failure { error: _ } => 1\n\
             }\n\
             None => 1\n\
         }\n\
         fn main() = {\n\
             handle Arith { overflow _ _ _ wrapped => wrapped }\n\
             run()\n\
         }\n",
    );
    let path = program.to_str().unwrap_or_default();
    for (line, status, stdout) in [
        (
            "{\"who\":\"Osprey\"}\n",
            0,
            "greeting=hello Osprey\nlength=6\n",
        ),
        (
            "{\"other\":1,\"who\":\"🦅\"}",
            0,
            "greeting=hello 🦅\nlength=4\n",
        ),
        ("{\"other\":1}\n", 3, "error=who is required\n"),
        ("{\"who\":7}\n", 3, "error=who is required\n"),
        ("[1,2]\n", 2, ""),
        ("not json\n", 1, ""),
        ("", 1, ""),
    ] {
        let run = run_args_with_stdin(&[path, "--run", "--quiet", "--no-warnings"], line);
        assert_eq!(run.code, Some(status), "{line}: {}", run.stderr);
        assert_eq!(run.stdout, stdout, "{line}");
    }
}

/// The compiler answers which namespaces, modules and members (functions, externs,
/// types, effects, variables) each source declares, in both flavors, nested and
/// repeated across files. [EDITOR-MODULE-EXPLORER]
#[test]
fn the_source_graph_names_each_sources_namespaces_modules_and_members() {
    let dir = temp_dir("source_graph_declarations");
    std::fs::create_dir_all(dir.join("src")).expect("create project");
    for (file, text) in [
        (
            "osprey.toml",
            "[project]\nname = \"graph\"\nsource_roots = [\"src\"]\nentry = \"src/main.ospml\"\n",
        ),
        (
            "src/main.ospml",
            "namespace app\n\nmodule Outer\n    export module Inner\n        export one = 1\n    export keep x = x\n\neffect Counter\n    increment : int => Unit\n\nlimit = 3\n\nprint \"${Outer::Inner::one} ${Outer::keep limit}\"\n",
        ),
        (
            "src/more.osp",
            "namespace app;\n\nmodule Extra {\n    export fn two() = 2\n    export type Shape = Circle | Square\n}\n\nextern fn strlen(s: string) -> int\n\nlet total = 0\n",
        ),
    ] {
        std::fs::write(dir.join(file), text).expect("write project file");
    }
    let run = run_args(&[
        dir.to_str().unwrap_or_default(),
        "--source-graph",
        "--no-warnings",
    ]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    let graph: serde_json::Value = serde_json::from_str(&run.stdout).expect("graph json");
    let found = graph
        .get("declarations")
        .and_then(serde_json::Value::as_array)
        .expect("declarations")
        .iter()
        .map(|entry| {
            let text = |key: &str| {
                entry
                    .get(key)
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
            };
            (
                text("kind").to_owned(),
                text("name").to_owned(),
                text("source")
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
                entry.get("line").is_some_and(serde_json::Value::is_u64),
            )
        })
        .collect::<Vec<_>>();
    for (kind, name, file) in [
        ("namespace", "app", "main.ospml"),
        ("module", "app::Outer", "main.ospml"),
        ("module", "app::Outer::Inner", "main.ospml"),
        ("namespace", "app", "more.osp"),
        ("module", "app::Extra", "more.osp"),
        ("variable", "app::Outer::Inner::one", "main.ospml"),
        ("function", "app::Outer::keep", "main.ospml"),
        ("effect", "app::Counter", "main.ospml"),
        ("variable", "app::limit", "main.ospml"),
        ("function", "app::Extra::two", "more.osp"),
        ("type", "app::Extra::Shape", "more.osp"),
        ("extern", "app::strlen", "more.osp"),
        ("variable", "app::total", "more.osp"),
    ] {
        let want = (kind.to_owned(), name.to_owned(), file.to_owned(), true);
        assert!(found.contains(&want), "{want:?} missing from {found:?}");
    }
    assert_eq!(
        found.len(),
        13,
        "statements and locals are not declarations: {found:?}"
    );
}

/// `--warnings-as-errors` keeps the warning text and fails; the default stays
/// advisory, `--no-warnings` stays silent, and errors fail as ever.
#[test]
fn warnings_as_errors_fails_only_on_opt_in_and_keeps_the_diagnostics() {
    let warned = temp_osp(
        "strict_warned",
        "fn choose(value, ignored) = value\nprint(choose(1, 2))\n",
    );
    let clean = temp_osp(
        "strict_clean",
        "fn shout(value) = \"${value}!\"\nprint(shout(\"x\"))\n",
    );
    let broken = temp_osp("strict_broken", "fn f() -> string = 1\nprint(f())\n");
    for mode in ["--check", "--run", "--llvm"] {
        let advisory = run_file(&warned, &[mode]);
        advisory.expect_stderr(0, &["The parameter `ignored` is never used. Remove it, and the argument from every call. Only if the signature must stay, rename it `_ignored`."], &[]);

        let strict = run_file(&warned, &[mode, "--warnings-as-errors"]);
        strict.expect_rejected(&["The parameter `ignored` is never used. Remove it, and the argument from every call. Only if the signature must stay, rename it `_ignored`.", "1 warning (unused-parameter)"]);
        assert!(!strict.stdout.contains("ok ("), "{mode}: {}", strict.stdout);

        let skipped = accepted(&warned, mode, &["--no-warnings"]);
        assert!(
            !skipped.stderr.contains("warning"),
            "{mode}: {}",
            skipped.stderr
        );

        drop(accepted(&clean, mode, &["--warnings-as-errors"]));

        let errors = run_file(&broken, &[mode, "--warnings-as-errors"]);
        errors.expect_rejected(&["In the body of `f`, the types `string` and `int` do not match. Change one side so both have the same type."]);
    }
    let output = warned.with_extension("bin");
    let output = output.to_str().unwrap_or_default();
    let refused = run_file(
        &warned,
        &["--compile", "--warnings-as-errors", "-o", output],
    );
    assert_ne!(refused.code, Some(0), "{}", refused.stderr);
    assert!(
        !Path::new(output).exists(),
        "a refused build writes nothing"
    );

    // [DOC-EXPORT-EXAMPLE-REQUIRED] A missing example is a warning by
    // default ([LINT-LEVELS]): it builds, and fails --warnings-as-errors.
    let package = temp_dir("strict_staged_package");
    let manifest = package.join("osprey.toml");
    drop(std::fs::write(
        &manifest,
        "[package]\nname = \"@o/staged\"\n",
    ));
    let staged = package.join("staged.osp");
    drop(std::fs::write(
        &staged,
        "namespace app;\n/// Public API.\nmodule Api {\n    /// Returns the answer.\n    export fn answer() = 42\n}\nprint(Api::answer())\n",
    ));
    let missing_example = "The exported function `Api::answer` has no example.";
    let warned = format!("warning: {missing_example}");
    for mode in ["--check", "--llvm"] {
        accepted(&staged, mode, &[]).expect_stderr(0, &[&warned], &["error:"]);
        run_file(&staged, &[mode, "--warnings-as-errors"]).expect_rejected(&[&warned]);
    }
    // A package raises it to deny in its own [lints] table, and then every
    // mode refuses the export, even without --warnings-as-errors.
    drop(std::fs::write(
        &manifest,
        "[package]\nname = \"@o/staged\"\n\n[lints]\nunexampled-export = \"deny\"\n",
    ));
    let denied = format!("error: {missing_example}");
    run_file(&staged, &["--check"])
        .expect_rejected(&[&denied, "1 error, 0 warnings (unexampled-export)"]);
    run_file(&staged, &["--check", "--no-warnings"]).expect_rejected(&[&denied]);
    // Every building mode fails the same way: CI builds with --llvm, so an
    // audit only --check ran let 1,900 exports ship without examples.
    let built = package.join("staged.bin");
    let built = built.to_str().unwrap_or_default();
    for args in [
        vec!["--llvm"],
        vec!["--llvm", "--quiet", "--no-warnings"],
        vec!["--compile", "-o", built],
        vec!["--run"],
    ] {
        run_file(&staged, &args).expect_rejected(&[&denied]);
    }
    assert!(!Path::new(built).exists(), "a refused build writes nothing");

    // A package completing its documentation lowers the rule explicitly, and
    // strict code generation still holds for every other warning.
    drop(std::fs::write(
        &manifest,
        "[package]\nname = \"@o/staged\"\n\n[lints]\nunexampled-export = \"info\"\n",
    ));
    accepted(&staged, "--check", &[]).expect_stderr(0, &[missing_example], &["error:"]);
    let info = format!("info: {missing_example}");
    accepted(&staged, "--check", &["--warnings-as-errors"]).expect_stderr(
        0,
        &[&info, "0 warnings, 1 info"],
        &["warning: exported"],
    );
    accepted(&staged, "--llvm", &["--warnings-as-errors"]).expect_stderr(
        0,
        &[&info],
        &["error:", "warning: exported"],
    );
}

/// A project directory holding `manifest` and an undocumented export.
fn lint_project(name: &str, manifest: &str) -> std::path::PathBuf {
    let root = temp_dir(name);
    drop(std::fs::write(root.join("osprey.toml"), manifest));
    let script = root.join("api.osp");
    drop(std::fs::write(
        &script,
        "namespace app;\n/// Public API.\nmodule Api {\n    export fn answer() = 42\n}\nprint(Api::answer())\n",
    ));
    script
}

#[test]
fn unused_results_follow_the_configured_lint_level() {
    let script = lint_project("unused_result", "[project]\nname = \"app\"\n");
    let manifest = script.with_file_name("osprey.toml");
    std::fs::write(
        &script,
        "fn ignore(result: Result<int, string>) = 0\n\
         fn main() = {\n\
             parseInt(\"bad\")\n\
             let saved = parseInt(\"bad\")\n\
             let seen = match parseInt(\"bad\") {\n\
                 Success { value } => value\n\
                 Failure { error: message } => 0\n\
             }\n\
             print(satAdd(seen, ignore(parseInt(\"42\"))))\n\
         }\n",
    )
    .expect("write the unused Result example");

    let advisory = run_file(&script, &["--check"]);
    advisory.expect_stderr(
        0,
        &[
            "This statement ignores a `Result`.",
            "The Result `result` is never checked.",
            "The Result `saved` is never checked.",
            "The failure payload `message` is never read.",
            "4 warnings (unused-result)",
        ],
        &[],
    );
    run_file(&script, &["--check", "--warnings-as-errors"])
        .expect_rejected(&["4 warnings (unused-result)"]);

    for (level, code) in [("allow", 0), ("deny", 1)] {
        std::fs::write(
            &manifest,
            format!("[project]\nname = \"app\"\n[lints]\nunused-result = \"{level}\"\n"),
        )
        .expect("configure the unused-result lint");
        let result = run_file(&script, &["--check"]);
        assert_eq!(result.code, Some(code), "{level}: {}", result.stderr);
        assert_eq!(result.stderr.contains("(unused-result)"), level == "deny");
    }
}

#[test]
fn lint_levels_make_package_docs_errors_and_application_docs_silent() {
    // Implements [LINT-LEVELS], [DOC-EXPORT-REQUIRED].
    let undocumented = "The exported function `Api::answer` has no doc comment.";
    let app = lint_project("lint_app", "[project]\nname = \"app\"\n");
    let package = lint_project("lint_package", "[package]\nname = \"@o/api\"\n");
    let relaxed = lint_project(
        "lint_relaxed",
        "[package]\nname = \"@o/api\"\n[lints]\nundocumented-export = \"warn\"\n",
    );
    let strict_app = lint_project(
        "lint_strict_app",
        "[lints]\nundocumented-export = \"deny\"\n",
    );
    let silent = lint_project(
        "lint_silent",
        "[package]\nname = \"@o/api\"\n[lints]\nundocumented-export = \"allow\"\n",
    );
    for mode in ["--check", "--run", "--llvm"] {
        for extra in [&[][..], &["--warnings-as-errors"], &["--no-warnings"]] {
            let quiet = accepted(&app, mode, extra);
            assert!(
                !quiet.stderr.contains(undocumented),
                "{mode} {extra:?}: {}",
                quiet.stderr
            );
            let quiet = accepted(&silent, mode, extra);
            assert!(
                !quiet.stderr.contains(undocumented),
                "{mode} {extra:?}: {}",
                quiet.stderr
            );
            let error = format!("error: {undocumented}");
            for denied in [&package, &strict_app] {
                let refused = run_file(denied, &[&[mode][..], extra].concat());
                refused.expect_rejected(&[&error, "1 error, 0 warnings (undocumented-export)"]);
                assert!(
                    !refused.stdout.contains("ok ("),
                    "{mode}: {}",
                    refused.stdout
                );
            }
        }
        let warned = accepted(&relaxed, mode, &[]);
        assert!(
            warned.stderr.contains(&format!("warning: {undocumented}")),
            "{}",
            warned.stderr
        );
        assert!(
            warned.stderr.contains("1 warning (undocumented-export)"),
            "{}",
            warned.stderr
        );
        run_file(&relaxed, &[mode, "--warnings-as-errors"]).expect_rejected(&[undocumented]);
        let skipped = accepted(&relaxed, mode, &["--no-warnings"]);
        assert!(!skipped.stderr.contains(undocumented), "{}", skipped.stderr);
    }
    let bad = lint_project("lint_bad", "[lints]\nundocumented-export = \"loud\"\n");
    run_file(&bad.with_file_name(""), &["--check"]).expect_rejected(&["unknown lint level `loud`"]);
}

#[test]
fn bare_result_variants_compile_and_select_the_correct_arm() {
    for (index, source) in [
        "let a = match checkedAdd(0, 1) { Success { value } => value Failure { error: _ } => 0 }\nlet b = match checkedAdd(9223372036854775807, 1) { Success => 7 Failure { error: _ } => 9 }\nprint(\"${a},${b}\")\n",
        "type Outcome = Success | Failure\nlet a = match Success { Success => 1 Failure => 0 }\nlet b = match Failure { Success => 7 Failure => 9 }\nprint(\"${a},${b}\")\n",
        "let a = match 1 { Success { value } => value Failure { error: _ } => 0 }\nlet b = match 9 { Success { value } => value Failure { error: _ } => 0 }\nprint(\"${a},${b}\")\n",
        "let a = match checkedAdd(0, 1) { Failure { error: _ } => 0 whole => match whole { Success { value } => value Failure { error: _ } => 0 } }\nlet b = match checkedAdd(9223372036854775807, 1) { Success => 7 Failure { error: _ } => 9 }\nprint(\"${a},${b}\")\n",
        "// osprey: flavor=ml\na = match checkedAdd (0, 1)\n    Success value => value\n    Failure _ => 0\nb = match checkedAdd (9223372036854775807, 1)\n    Success => 7\n    Failure _ => 9\nprint \"${a},${b}\"\n",
    ].iter().enumerate() {
        let source = temp_osp(&format!("bare_result_variants_{index}"), source);
        for memory in ["gc", "arc"] {
            let flavor = if index == 4 { "ml" } else { "default" };
            let output = run_file(&source, &[
                "--run", "--quiet", &format!("--memory={memory}"),
                &format!("--flavor={flavor}"),
            ]);
            assert_eq!(output.code, Some(0), "{}", output.stderr);
            assert_eq!(output.stdout, "1,9\n");
        }
    }
}

#[test]
fn quiet_silences_progress_and_keeps_warnings() {
    // `--quiet` is progress-only. A warning is a diagnostic: it names a defect
    // in the program, so it prints under `--quiet` exactly as it does without.
    let prog = temp_osp(
        "quiet_warn",
        "fn answer(spare) = 42\nlet n: int = answer(0)\nprint(\"v=${n}\")\n",
    );
    for (args, quiet_args, warning) in [
        (vec!["--check"], vec!["--check", "--quiet"], "unused"),
        (vec!["--analyse"], vec!["--analyse", "--quiet"], "redundant"),
    ] {
        let loud = run_file(&prog, &args);
        assert_eq!(loud.code, Some(0), "stderr={}", loud.stderr);
        assert!(loud.stderr.contains(warning), "{}", loud.stderr);
        assert!(loud.stdout.contains(": ok ("), "{}", loud.stdout);
        let o = run_file(&prog, &quiet_args);
        assert_quiet_accept(&o);
        assert_eq!(o.stderr, loud.stderr, "--quiet changed the diagnostics");
    }
}

#[test]
fn no_warnings_skips_the_warning_pass() {
    // The explicit opt-out drops advice: nothing on stderr, nothing computed.
    let o = run_source(
        "no_warn",
        "let n: int = 42\nprint(\"v=${n}\")\n",
        &["--check", "--quiet", "--no-warnings"],
    );
    assert_quiet_accept(&o);
    assert!(o.stderr.trim().is_empty(), "{}", o.stderr);
}

#[test]
fn no_warnings_never_hides_type_errors() {
    // Errors are never advice: the opt-out drops warnings, not the reason a
    // build failed.
    let o = run_source(
        "no_warn_error",
        "fn broken(unused) = missing\n",
        &["--check", "--quiet", "--no-warnings"],
    );
    o.expect_rejected(&["missing"]);
}

#[test]
fn hunt_reports_a_compile_error_before_looking_for_the_engine() {
    // [SYMEX-CLI]: exit 1 for a program that does not compile, 2 for a
    // toolchain problem. The compile verdict comes first, so a machine without
    // KLEE still tells the author about the syntax error instead of about KLEE.
    let prog = temp_osp("hunt_broken", "fn broken( = \n");
    let out = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .args(["hunt", &prog.to_string_lossy(), "--quiet"])
        .env("OSPREY_KLEE", "/nonexistent/klee")
        .output()
        .expect("spawn osprey hunt");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("Osprey cannot read the code"), "{stderr}");
    assert!(!stderr.contains("klee was not found"), "{stderr}");
}
