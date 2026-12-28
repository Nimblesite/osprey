use super::{accepted, run_file, temp_dir, temp_osp};
use std::path::Path;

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
             let saved = parseInt(\"bad\")\n\
             let seen = match parseInt(\"bad\") {\n\
                 Success { value } => value\n\
                 Error { message: message } => 0\n\
             }\n\
             print(satAdd(seen, ignore(parseInt(\"42\"))))\n\
         }\n",
    )
    .expect("write the unused Result example");

    let advisory = run_file(&script, &["--check"]);
    advisory.expect_stderr(
        0,
        &[
            "The Result `result` is never checked.",
            "The Result `saved` is never checked.",
            "The failure payload `message` is never read.",
            "3 warnings (unused-result)",
        ],
        &["thrown away"],
    );
    run_file(&script, &["--check", "--warnings-as-errors"])
        .expect_rejected(&["3 warnings (unused-result)"]);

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
fn file_scope_result_binding_obeys_the_lint_level_and_discards_never_compile() {
    let path = lint_project("unused_file_result", "[project]\nname = \"app\"\n");
    let lint_cases = "let dropped = parseInt(\"bad\")\n\
         let retained = parseInt(\"42\")\n\
         let incidental = 7\n\
         print(toString(retained ?: 0))\n";
    std::fs::write(&path, lint_cases).expect("write file-scope lint cases");
    let binding = "The Result `dropped` is never checked.";
    run_file(&path, &["--check"]).expect_stderr(
        0,
        &[binding, "1 warning (unused-result)"],
        &["`retained`", "`incidental`"],
    );
    // [ERROR-RESULT-DISCARD]: a dropped Result is a compile error at every lint
    // level, bare or through `let _ =`, exactly as in v0.40.2.
    let discard = "This `Result` is thrown away, so its error is never checked.";
    std::fs::write(
        &path,
        format!("{lint_cases}let _ = parseInt(\"ignored\")\nparseInt(\"statement\")\n"),
    )
    .expect("write file-scope discards");
    for level in ["allow", "warn", "deny"] {
        std::fs::write(
            path.with_file_name("osprey.toml"),
            format!("[project]\nname = \"app\"\n[lints]\nunused-result = \"{level}\"\n"),
        )
        .expect("configure the unused-result lint");
        let rejected = run_file(&path, &["--check"]);
        assert_eq!(rejected.code, Some(1), "{level}: {}", rejected.stderr);
        assert_eq!(
            rejected.stderr.matches(discard).count(),
            2,
            "{level}: {}",
            rejected.stderr
        );
        for line in [":5:0: ", ":6:0: "] {
            assert!(
                rejected.stderr.contains(line),
                "{level} {line}: {}",
                rejected.stderr
            );
        }
    }
    std::fs::write(
        path.with_file_name("osprey.toml"),
        "[project]\nname = \"app\"\n[lints]\nunused-result = \"deny\"\n",
    )
    .expect("make Result bindings errors");
    std::fs::write(&path, lint_cases).expect("restore file-scope lint cases");
    run_file(&path, &["--check"]).expect_rejected(&[binding, "1 error"]);
}

#[test]
fn namespaced_result_lint_keeps_exported_bindings_and_names_private_ones() {
    let path = lint_project("unused_namespaced_result", "[project]\nname = \"app\"\n");
    std::fs::write(
        &path,
        "namespace demo;\n\
         let droppedPure: Result<int, string> = Success { value: 3 }\n\
         let retained: Result<int, string> = Success { value: 4 }\n\
         module Api {\n\
             /// API value.\n\
             export let surface: Result<int, string> = Success { value: 2 }\n\
         }\n\
         print(toString(retained ?: 0))\n",
    )
    .expect("write namespaced Result cases");
    run_file(&path, &["--check"]).expect_stderr(
        0,
        &[
            "The Result `droppedPure` is never checked.",
            "1 warning (unused-result)",
        ],
        &["`surface`", "`retained`", "__osp"],
    );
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
fn python_and_typescript_unused_result_report_exact_arm_and_alias_lines() {
    let py = lint_project("unused_result_py", "[project]\nname = \"app\"\n").with_extension("py");
    let py_manifest = py.with_file_name("osprey.toml");
    std::fs::write(
        &py,
        concat!(
            "# osprey: flavor=python\n",
            "def check_named(r: Result[int, str]) -> int:\n",
            "    match r:\n",
            "        case Success(value=v):\n",
            "            return v\n",
            "        case Error(message=e):\n",
            "            return 0\n",
            "def check_discard(r: Result[int, str]) -> int:\n",
            "    match r:\n",
            "        case Success(value=v):\n",
            "            return v\n",
            "        case Error:\n",
            "            return 0\n",
            "print(f\"{check_named(parseInt('1'))} {check_discard(parseInt('1'))}\")\n",
        ),
    )
    .expect("write Python unused-result example");
    run_file(&py, &["--check"]).expect_stderr(
        0,
        &[
            "6:8  warning: The failure payload `e` is never read.",
            "1 warning (unused-result)",
        ],
        &["2:0"],
    );
    std::fs::write(
        &py_manifest,
        "[project]\nname = \"app\"\n[lints]\nunused-result = \"deny\"\n",
    )
    .expect("deny unused-result for Python");
    run_file(&py, &["--check"]).expect_rejected(&[
        "6:8  error: The failure payload `e` is never read.",
        "1 error, 0 warnings (unused-result)",
    ]);

    let ts = lint_project("unused_result_ts", "[project]\nname = \"app\"\n").with_extension("ts");
    let ts_manifest = ts.with_file_name("osprey.toml");
    std::fs::write(
        &ts,
        concat!(
            "// osprey: flavor=typescript\n",
            "function checkAlias(r: Result<int, string>): int {\n",
            "  switch (r.kind) {\n",
            "    case \"success\": return r.value;\n",
            "    case \"error\": { const msg = r.error; return 0; }\n",
            "  }\n",
            "}\n",
            "function checkDiscard(r: Result<int, string>): int {\n",
            "  switch (r.kind) {\n",
            "    case \"success\": return r.value;\n",
            "    case \"error\": return 0;\n",
            "  }\n",
            "}\n",
            "print(`${checkAlias(parseInt(\"1\"))} ${checkDiscard(parseInt(\"1\"))}`);\n",
        ),
    )
    .expect("write TypeScript unused-result example");
    run_file(&ts, &["--check"]).expect_stderr(
        0,
        &[
            "5:26  warning: The failure payload `msg` is never read.",
            "1 warning (unused-result)",
        ],
        &["unused-variable"],
    );
    std::fs::write(
        &ts_manifest,
        "[project]\nname = \"app\"\n[lints]\nunused-result = \"deny\"\n",
    )
    .expect("deny unused-result for TypeScript");
    run_file(&ts, &["--check"]).expect_rejected(&[
        "5:26  error: The failure payload `msg` is never read.",
        "1 error, 0 warnings (unused-result)",
    ]);
}

/// [TYPE-ANY-OFF]: silent until a project turns `any` off, and then no use of
/// it builds.
#[test]
fn a_project_that_turns_any_off_refuses_every_use() {
    let path = lint_project("any_off", "[project]\nname = \"app\"\n");
    let program = "fn kind(x: any) = match x {\n    n: int => \"int ${n}\"\n    _ => \"other\"\n}\n\nfn size(held: List<any>) = length(held)\nprint(\"${kind(1)} ${size([])}\")\n";
    std::fs::write(&path, program).expect("write a program that uses any");
    run_file(&path, &["--check", "--warnings-as-errors"]).expect_stderr(0, &[], &["any-type"]);
    std::fs::write(
        path.with_file_name("osprey.toml"),
        "[project]\nname = \"app\"\n[lints]\nany-type = \"deny\"\n",
    )
    .expect("turn any off");
    let refused = run_file(&path, &["--check"]);
    assert_eq!(refused.code, Some(1), "{}", refused.stderr);
    assert_eq!(
        refused.stderr.matches("This type uses `any`").count(),
        2,
        "{}",
        refused.stderr
    );
    for line in [
        "  1:3  error: ",
        "  6:3  error: ",
        "2 errors, 0 warnings (any-type)",
    ] {
        assert!(refused.stderr.contains(line), "{line}: {}", refused.stderr);
    }
    assert!(refused.stderr.contains("(any-type)"), "{}", refused.stderr);
    std::fs::write(&path, "fn kind(x: int) = x\nprint(kind(1))\n").expect("write it without any");
    run_file(&path, &["--check"]).expect_stderr(0, &[], &["any-type"]);
}

/// [TYPE-ANY-OFF], [FLAVOR-CLOJURE-BOUNDARY]: Clojure writes no type, so a file
/// of it is one error, however much it holds, and never one inside the
/// compiler's own code.
#[test]
fn a_project_that_turns_any_off_refuses_a_clojure_file_once() {
    for (name, line, program) in [
        ("greeting", 6, ";; one\n;; two\n\n(ns greeting)\n\n(println \"hi\")\n"),
        ("functions", 1, "(defn twice [x] (* 2 x))\n(def held {:a [1 \"b\"]})\n(println (map twice [1 2]) held)\n"),
        ("caught", 2, "(ns caught)\n(println (try (/ 1 0) (catch Exception e (ex-message e))))\n"),
    ] {
        let path = lint_project(&format!("any_off_clojure_{name}"), "[project]\nname = \"app\"\n");
        let path = path.with_file_name(format!("{name}.clj"));
        std::fs::write(&path, program).expect("write a Clojure program");
        run_file(&path, &["--check", "--warnings-as-errors"]).expect_stderr(0, &[], &["any-type"]);
        let manifest = "[project]\nname = \"app\"\n[lints]\nany-type = \"deny\"\n";
        std::fs::write(path.with_file_name("osprey.toml"), manifest).expect("turn any off");
        let refused = run_file(&path, &["--check"]);
        assert_eq!(refused.code, Some(1), "{name}: {}", refused.stderr);
        for line in [
            &format!("  {line}:0  error: Clojure holds every value as `any`, and this project turns `any` off. Allow `any-type` in `osprey.toml`, or write this file in another flavor."),
            "1 error, 0 warnings (any-type)",
        ] {
            assert!(refused.stderr.contains(line), "{name}: {line}: {}", refused.stderr);
        }
    }
}
