//! An error anywhere in a project stops every file of it, and an error in one suite stops every
//! suite of the run [COMPILER-RED-FILE] [TESTING-RED-STOPS] (#1003).

use super::test_runner::{write_in, PASSING_TESTS};
use super::{run_args, temp_dir, Out};
use std::path::{Path, PathBuf};

const MANIFEST: &str = "[project]\nname = \"app\"\nsource_roots = [\"src\"]\n\
default_namespace = \"app\"\nentry = \"src/main.osp\"\n";
const DEPENDENCY: &str = "\n[dependencies]\n\"@demo/one\" = { version = \"0.1.0\" }\n";
const MAIN: &str = "namespace app;\nfn main() = print(\"MAIN RAN\")\n";
const LIBRARY: &str = "namespace app;\nmodule Kit { export fn two() = 2 }\n";
const TWO_RELEASES: &str = "Found 2 installed releases of `@demo/one`";
/// The exit code of an error, and of a manifest too broken to read the invocation's settings from.
const REFUSED: i32 = 1;
const UNREADABLE: i32 = 2;
const RUNNING: [&str; 4] = ["--run", "--check", "--compile", "--llvm"];

/// Write `body` at `path` below `dir`, with its folders.
fn place(dir: &Path, path: &str, body: &str) -> PathBuf {
    // A failed write surfaces as a wrong answer from the test that needs the file.
    let folder = Path::new(path).parent().map(|parent| dir.join(parent));
    drop(folder.map(std::fs::create_dir_all));
    write_in(dir, path, body)
}

/// A project with an app, and two suites outside its source roots.
fn app(name: &str, manifest: &str) -> PathBuf {
    let dir = temp_dir(name);
    drop(place(&dir, "osprey.toml", manifest));
    drop(place(&dir, "src/main.osp", MAIN));
    drop(place(&dir, "src/kit.osp", LIBRARY));
    drop(place(&dir, "tests/a.test.osp", PASSING_TESTS));
    drop(place(&dir, "tests/b.test.osp", PASSING_TESTS));
    dir
}

fn install_release(dir: &Path, digit: &str) {
    let release = format!(".osprey/packages/@demo/one/{}", digit.repeat(64));
    let manifest =
        "[project]\nname = \"one\"\nsource_roots = [\"src\"]\ndefault_namespace = \"one\"\n";
    drop(place(dir, &format!("{release}/osprey.toml"), manifest));
    let source = "namespace one;\nmodule One { export fn one() = 1 }\n";
    drop(place(dir, &format!("{release}/src/one.osp"), source));
}

fn text(dir: &Path, file: &str) -> String {
    dir.join(file).display().to_string()
}

fn on(dir: &Path, file: &str, mode: &str) -> Out {
    let artifact = text(dir, "artifact");
    let path = text(dir, file);
    let mut args = vec![path.as_str(), mode];
    if mode == "--compile" {
        args.extend(["-o", &artifact]);
    }
    run_args(&args)
}

fn suite(dir: &Path, path: &str) -> Out {
    run_args(&["test", &text(dir, path)])
}

/// Every way to run a file of `dir` is refused with `error`, and nothing of it ran.
fn assert_nothing_runs(dir: &Path, status: i32, error: &str) {
    for file in ["src/main.osp", "tests/a.test.osp"] {
        for mode in RUNNING {
            assert_refused(
                &on(dir, file, mode),
                status,
                error,
                &format!("{file} {mode}"),
            );
        }
    }
    assert!(!dir.join("artifact").exists(), "a refused file was built");
    for path in ["tests/a.test.osp", "tests"] {
        let out = suite(dir, path);
        assert!(out.stderr.contains(error), "test {path}: {}", out.stderr);
        out.expect_stdout(1, &["# suites: 0 passed, "], &["ok 1"]);
    }
}

fn assert_refused(out: &Out, status: i32, error: &str, how: &str) {
    let said = format!("{how}: {}{}", out.stdout, out.stderr);
    assert_eq!(out.code, Some(status), "{said}");
    assert!(out.stderr.contains(error), "{said}");
    assert_eq!(out.stdout, "", "{how}");
}

#[test]
fn two_installed_releases_and_no_lock_stop_every_file() {
    let dir = app("red_two_releases", &format!("{MANIFEST}{DEPENDENCY}"));
    install_release(&dir, "a");
    let green = on(&dir, "src/main.osp", "--run");
    green.expect_stdout(0, &["MAIN RAN"], &[]);
    suite(&dir, "tests").expect_stdout(0, &["# suites: 2 passed, 0 failed"], &[]);

    install_release(&dir, "b");
    assert_nothing_runs(&dir, REFUSED, TWO_RELEASES);

    // The lock names one of them, and everything runs again.
    lock_release(&dir, "b");
    on(&dir, "src/main.osp", "--run").expect_stdout(0, &["MAIN RAN"], &[]);
}

fn lock_release(dir: &Path, digit: &str) {
    let digest = digit.repeat(64);
    let release = format!("{{\"digest\":\"sha256:{digest}\",\"epoch\":1,\"ordinal\":2,\"package\":{{\"name\":\"one\",\"scope\":\"demo\"}}}}");
    let lock = format!("{{\"format\":0,\"packages\":[{{\"dependencies\":[],\"release\":{release},\"surface\":[]}}]}}\n");
    drop(place(dir, "osprey.lock", &lock));
}

#[test]
fn an_error_that_two_suites_share_is_printed_once() {
    let dir = app("red_shared", &format!("{MANIFEST}{DEPENDENCY}"));
    install_release(&dir, "a");
    install_release(&dir, "b");
    let both = suite(&dir, "tests");
    let said = &both.stderr;
    assert_eq!(said.matches(TWO_RELEASES).count(), 1, "{said}");
    let shown = ["a.test.osp", "b.test.osp", "# suites: 0 passed, 2 failed"];
    both.expect_stdout(1, &shown, &["ok 1"]);
    let refusal = "2 of 2 suites have errors, so no test ran";
    assert!(said.contains(refusal), "{said}");
}

/// A mistake in one file: its name, the file, what it says, and a part of the error.
const MISTAKES: [(&str, &str, &str, &str); 4] = [
    ("type", "src/bad.osp", BAD, "do not match"),
    ("syntax", "src/bad.osp", UNREAD, "bad.osp:2"),
    ("import", "src/bad.osp", LOST, "gone::Gone"),
    ("manifest", "osprey.toml", NOWHERE, "nowhere"),
];
const BAD: &str = "namespace app;\nmodule Bad { export fn n() -> int = \"no\" }\n";
const UNREAD: &str = "namespace app;\nfn broken( = 1\n";
const LOST: &str = "namespace app;\nimport gone::Gone\nmodule Bad { export fn n() = Gone::n() }\n";
const NOWHERE: &str = "[project]\nname = \"app\"\nsource_roots = [\"nowhere\"]\n";

#[test]
fn an_error_in_a_sibling_file_or_the_manifest_stops_every_file() {
    for (name, path, body, error) in MISTAKES {
        let dir = app(&format!("red_sibling_{name}"), MANIFEST);
        on(&dir, "tests/a.test.osp", "--run").expect_stdout(0, &["ok 1 - adds"], &[]);
        drop(place(&dir, path, body));
        assert_nothing_runs(&dir, REFUSED, error);
    }
}

/// A suite in a source root runs against its project [TESTING-FILE-PROJECT], so that project's
/// error stops it, a script beside it and the project's other suite.
#[test]
fn an_error_stops_the_suites_and_scripts_of_a_library() {
    let dir = library();
    suite(&dir, "src").expect_stdout(0, &["# suites: 2 passed, 0 failed"], &[]);
    on(&dir, "try.osp", "--run").expect_stdout(0, &["SCRIPT RAN"], &[]);

    drop(place(&dir, "src/bad.osp", BAD));
    suite(&dir, "src").expect_stdout(1, &["# suites: 0 passed, 2 failed"], &["ok 1"]);
    for file in ["src/a.test.osp", "src/b.test.osp", "try.osp"] {
        let out = on(&dir, file, "--run");
        out.expect_stdout(1, &[], &["ok 1", "SCRIPT RAN"]);
        assert!(out.stderr.contains("bad.osp:2"), "{file}: {}", out.stderr);
    }
}

/// A project with no app, two suites in its source root and a script beside it.
fn library() -> PathBuf {
    let dir = temp_dir("red_library");
    let manifest =
        "[project]\nname = \"kit\"\nsource_roots = [\"src\"]\ndefault_namespace = \"app\"\n";
    let imports = "import app::Kit\ntest(\"two\", fn() => expect(Kit::two(), 2))\n";
    drop(place(&dir, "osprey.toml", manifest));
    drop(place(&dir, "src/kit.osp", LIBRARY));
    drop(place(&dir, "src/a.test.osp", imports));
    drop(place(&dir, "src/b.test.osp", PASSING_TESTS));
    drop(place(&dir, "try.osp", "print(\"SCRIPT RAN\")\n"));
    dir
}

#[test]
fn a_manifest_that_cannot_be_read_stops_every_file() {
    let dir = app("red_toml", MANIFEST);
    drop(place(&dir, "osprey.toml", "[project\n"));
    assert_nothing_runs(&dir, UNREADABLE, "osprey.toml:1");
}

#[test]
fn a_warning_or_an_error_outside_the_project_stops_nothing() {
    let dir = app("red_warning", MANIFEST);
    let warned =
        "namespace app;\nmodule Loud { export fn n(x: int) -> int = { let unused = 3\n x } }\n";
    drop(place(&dir, "src/loud.osp", warned));
    let checked = on(&dir, "osprey.toml", "--check").stderr;
    assert!(checked.contains("warning"), "nothing to ignore: {checked}");
    on(&dir, "src/main.osp", "--run").expect_stdout(0, &["MAIN RAN"], &[]);
    suite(&dir, "tests").expect_stdout(0, &["# suites: 2 passed, 0 failed"], &[]);

    // A file no project holds runs, whatever is wrong in the project beside it.
    let lone = temp_dir("red_lone");
    drop(write_in(&lone, "lone.osp", "print(\"LONE RAN\")\n"));
    on(&lone, "lone.osp", "--run").expect_stdout(0, &["LONE RAN"], &[]);
}

/// The outline of a file promises nothing about it, so the editor still gets it.
#[test]
fn an_error_in_a_sibling_file_leaves_the_editor_its_outline() {
    let dir = app("red_outline", MANIFEST);
    drop(place(&dir, "src/bad.osp", UNREAD));
    for mode in ["--symbols", "--list-tests"] {
        assert_eq!(on(&dir, "tests/a.test.osp", mode).code, Some(0), "{mode}");
    }
}

/// A suite that leaves `marker` behind when it runs.
fn marking(marker: &Path) -> String {
    format!(
        "fn wrote() = match writeFile(\"{}\", \"x\") {{\n  Success _ => true\n  Error {{ message: _ }} => false\n}}\n\
         test(\"writes\", fn() => expect(wrote(), true))\n",
        marker.display()
    )
}

#[test]
fn one_suite_with_an_error_stops_the_suites_beside_it() {
    let dir = temp_dir("red_suites");
    let marker = dir.join("ran.txt");
    drop(write_in(&dir, "a.test.osp", &marking(&marker)));
    suite(&dir, "").expect_stdout(0, &["# suites: 1 passed, 0 failed"], &[]);
    assert!(marker.exists(), "the suite does not show that it ran");
    std::fs::remove_file(&marker).expect("clear the marker");

    let typed = "let n: int = \"nope\"\n";
    drop(write_in(&dir, "typebad.test.osp", typed));
    let red = suite(&dir, "");
    let shown = ["typebad.test.osp", "# suites: 0 passed, 1 failed"];
    red.expect_stdout(1, &shown, &["a.test.osp"]);
    let refusal = "1 of 2 suites have errors, so no test ran";
    assert!(red.stderr.contains("do not match"), "{}", red.stderr);
    assert!(red.stderr.contains(refusal), "{}", red.stderr);
    assert!(!marker.exists(), "a suite ran beside one with an error");
}
