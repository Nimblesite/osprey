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
            let out = on(dir, file, mode);
            assert_eq!(
                out.code,
                Some(status),
                "{file} {mode}: {}{}",
                out.stdout,
                out.stderr
            );
            assert!(out.stderr.contains(error), "{file} {mode}: {}", out.stderr);
            assert_eq!(out.stdout, "", "{file} {mode}");
        }
    }
    assert!(!dir.join("artifact").exists(), "a refused file was built");
    for path in ["tests/a.test.osp", "tests"] {
        let out = suite(dir, path);
        assert_eq!(out.code, Some(1), "test {path}: {}", out.stdout);
        assert!(out.stderr.contains(error), "test {path}: {}", out.stderr);
        assert!(
            out.stdout.contains("# suites: 0 passed, "),
            "{}",
            out.stdout
        );
        assert!(!out.stdout.contains("ok 1"), "test {path}: {}", out.stdout);
    }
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

    // Two suites share the error of their project, and it is printed once.
    let both = suite(&dir, "tests");
    assert_eq!(
        both.stderr.matches(TWO_RELEASES).count(),
        1,
        "{}",
        both.stderr
    );
    both.expect_stdout(
        1,
        &["a.test.osp", "b.test.osp", "# suites: 0 passed, 2 failed"],
        &["ok 1"],
    );
    let said = "2 of 2 suites have errors, so no test ran";
    assert!(both.stderr.contains(said), "{}", both.stderr);

    // The lock names one of them, and everything runs again.
    let digest = "b".repeat(64);
    let release = format!("{{\"digest\":\"sha256:{digest}\",\"epoch\":1,\"ordinal\":2,\"package\":{{\"name\":\"one\",\"scope\":\"demo\"}}}}");
    let lock = format!("{{\"format\":0,\"packages\":[{{\"dependencies\":[],\"release\":{release},\"surface\":[]}}]}}\n");
    drop(place(&dir, "osprey.lock", &lock));
    on(&dir, "src/main.osp", "--run").expect_stdout(0, &["MAIN RAN"], &[]);
}

#[test]
fn an_error_in_a_sibling_file_or_the_manifest_stops_every_file() {
    for (name, path, body, error) in [
        (
            "type",
            "src/bad.osp",
            "namespace app;\nmodule Bad { export fn n() -> int = \"no\" }\n",
            "do not match",
        ),
        (
            "syntax",
            "src/bad.osp",
            "namespace app;\nfn broken( = 1\n",
            "bad.osp:2",
        ),
        (
            "import",
            "src/bad.osp",
            "namespace app;\nimport gone::Gone\nmodule Bad { export fn n() = Gone::n() }\n",
            "gone::Gone",
        ),
        (
            "manifest",
            "osprey.toml",
            "[project]\nname = \"app\"\nsource_roots = [\"nowhere\"]\n",
            "nowhere",
        ),
    ] {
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
    let dir = temp_dir("red_library");
    let manifest =
        "[project]\nname = \"kit\"\nsource_roots = [\"src\"]\ndefault_namespace = \"app\"\n";
    drop(place(&dir, "osprey.toml", manifest));
    drop(place(&dir, "src/kit.osp", LIBRARY));
    let imports = "import app::Kit\ntest(\"two\", fn() => expect(Kit::two(), 2))\n";
    drop(place(&dir, "src/a.test.osp", imports));
    drop(place(&dir, "src/b.test.osp", PASSING_TESTS));
    drop(place(&dir, "try.osp", "print(\"SCRIPT RAN\")\n"));
    suite(&dir, "src").expect_stdout(0, &["# suites: 2 passed, 0 failed"], &[]);
    on(&dir, "try.osp", "--run").expect_stdout(0, &["SCRIPT RAN"], &[]);

    let bad = "namespace app;\nmodule Bad { export fn n() -> int = \"no\" }\n";
    drop(place(&dir, "src/bad.osp", bad));
    suite(&dir, "src").expect_stdout(1, &["# suites: 0 passed, 2 failed"], &["ok 1"]);
    for file in ["src/a.test.osp", "src/b.test.osp", "try.osp"] {
        let out = on(&dir, file, "--run");
        out.expect_stdout(1, &[], &["ok 1", "SCRIPT RAN"]);
        assert!(out.stderr.contains("bad.osp:2"), "{file}: {}", out.stderr);
    }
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
    let checked = on(&dir, "osprey.toml", "--check");
    assert!(
        checked.stderr.contains("warning"),
        "no warning to ignore: {}",
        checked.stderr
    );
    on(&dir, "src/main.osp", "--run").expect_stdout(0, &["MAIN RAN"], &[]);
    suite(&dir, "tests").expect_stdout(0, &["# suites: 2 passed, 0 failed"], &[]);

    // The outline of a file promises nothing about it, so the editor still gets it.
    drop(place(
        &dir,
        "src/bad.osp",
        "namespace app;\nfn broken( = 1\n",
    ));
    assert_eq!(on(&dir, "tests/a.test.osp", "--symbols").code, Some(0));
    assert_eq!(on(&dir, "tests/a.test.osp", "--list-tests").code, Some(0));

    // A file no project holds runs, whatever is wrong in the project beside it.
    let lone = write_in(&temp_dir("red_lone"), "lone.osp", "print(\"LONE RAN\")\n");
    let out = run_args(&[lone.to_str().expect("UTF-8 path"), "--run"]);
    out.expect_stdout(0, &["LONE RAN"], &[]);
}

#[test]
fn one_suite_with_an_error_stops_the_suites_beside_it() {
    let dir = temp_dir("red_suites");
    let marker = dir.join("ran.txt");
    let writes = format!(
        "fn wrote() = match writeFile(\"{}\", \"x\") {{\n  Success _ => true\n  Error {{ message: _ }} => false\n}}\n\
         test(\"writes\", fn() => expect(wrote(), true))\n",
        marker.display()
    );
    drop(write_in(&dir, "a.test.osp", &writes));
    suite(&dir, "").expect_stdout(0, &["# suites: 1 passed, 0 failed"], &[]);
    assert!(marker.exists(), "the suite does not show that it ran");
    std::fs::remove_file(&marker).expect("clear the marker");

    drop(write_in(
        &dir,
        "typebad.test.osp",
        "let n: int = \"nope\"\n",
    ));
    let red = suite(&dir, "");
    red.expect_stdout(
        1,
        &["typebad.test.osp", "# suites: 0 passed, 1 failed"],
        &["a.test.osp"],
    );
    assert!(red.stderr.contains("do not match"), "{}", red.stderr);
    assert!(
        red.stderr
            .contains("1 of 2 suites have errors, so no test ran"),
        "{}",
        red.stderr
    );
    assert!(!marker.exists(), "a suite ran beside one with an error");
}
