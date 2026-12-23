//! A project that marks a module `// osprey: types=passthrough` builds and runs
//! through the real `osprey` binary whichever way it names the checker
//! ([TYPES-DISCIPLINE-REGISTRY]): a `path` dependency, or the release the
//! package client installed under `.osprey/packages`. The checker, not HM,
//! rejects a broken module, and a checker whose source roots cannot be read
//! is a discipline error naming its manifest.

#![expect(
    clippy::expect_used,
    reason = "test assertions: a failed scratch copy is a test failure, not a production panic"
)]

use super::{repo_root::repo_root, testkit};

use std::path::{Path, PathBuf};
use std::process::Command;

const BROKEN_EXPORT: &str = "    export broken () = 1 + \"x\"\n";

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create copy");
    for entry in std::fs::read_dir(from).expect("list fixture").flatten() {
        let (source, name) = (entry.path(), entry.file_name());
        if name == ".osprey" {
            continue;
        }
        if source.is_dir() {
            copy_tree(&source, &to.join(&name));
        } else {
            let _bytes = std::fs::copy(&source, to.join(&name)).expect("copy fixture file");
        }
    }
}

fn fixture(name: &str) -> PathBuf {
    repo_root()
        .join("src/osprey/examples/disciplines")
        .join(name)
}

/// The round-trip project and its checker, side by side in a fresh directory.
fn workspace(tag: &str) -> PathBuf {
    let dir = testkit::scratch_dir(&format!("discipline_{tag}")).expect("scratch dir");
    copy_tree(&fixture("roundtrip"), &dir.join("roundtrip"));
    copy_tree(&fixture("passthrough"), &dir.join("passthrough"));
    dir
}

fn osprey(project: &Path, mode: &str) -> (Option<i32>, String, String) {
    std::fs::create_dir_all(std::env::temp_dir().join("osprey_discipline_cwd")).expect("work dir");
    let output = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(project)
        .args([mode, "--memory=gc"])
        // `--compile` leaves its binary in the working directory.
        .current_dir(std::env::temp_dir().join("osprey_discipline_cwd"))
        .output()
        .expect("run osprey");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn edit(path: &Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(path).expect("read manifest");
    assert!(text.contains(from), "{} lacks {from}", path.display());
    std::fs::write(path, text.replace(from, to)).expect("write manifest");
}

const PATH_DEPENDENCY: &str = "\"@osprey/passthrough\" = { path = \"../passthrough\" }";

#[test]
fn a_path_dependency_checker_runs_the_round_trip_and_rejects_a_planted_type_error() {
    let dir = workspace("path");
    let project = dir.join("roundtrip");
    let expected = std::fs::read_to_string(project.join("expectedoutput")).expect("golden");
    let (code, stdout, stderr) = osprey(&project, "--run");
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, expected, "the disciplined module runs unchanged");
    assert!(
        project.join(".osprey").is_dir(),
        "the checker build is cached"
    );
    let (again, rerun, _) = osprey(&project, "--run");
    assert_eq!(
        (again, rerun),
        (Some(0), expected),
        "a cached checker gives the same run"
    );
    let count = project.join("src/count.ospml");
    let mut text = std::fs::read_to_string(&count).expect("read module");
    text.push_str(BROKEN_EXPORT);
    std::fs::write(&count, text).expect("plant error");
    let (code, stdout, stderr) = osprey(&project, "--check");
    assert_ne!(
        code,
        Some(0),
        "a planted type error is never accepted: {stdout}"
    );
    testkit::shows(
        &stderr,
        &["count.ospml:20:25: passthrough/check: The types `string` and `int` do not match."],
    );
    drop(std::fs::remove_dir_all(dir));
}

#[test]
fn an_installed_checker_release_runs_like_a_path_dependency_and_is_not_compiled_as_source() {
    let dir = workspace("installed");
    let project = dir.join("roundtrip");
    let release = project.join(".osprey/packages/@osprey/passthrough/1.0.0");
    copy_tree(&dir.join("passthrough"), &release);
    std::fs::remove_dir_all(dir.join("passthrough")).expect("remove path checker");
    let versioned = "\"@osprey/passthrough\" = { version = \"1.0.0\" }";
    edit(&project.join("osprey.toml"), PATH_DEPENDENCY, versioned);
    let expected = std::fs::read_to_string(project.join("expectedoutput")).expect("golden");
    let (code, stdout, stderr) = osprey(&project, "--run");
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(
        stdout, expected,
        "the installed checker accepts the same module"
    );
    assert!(!stderr.contains("discipline-error"), "stderr: {stderr}");
    drop(std::fs::remove_dir_all(dir));
}

#[test]
fn a_checker_whose_source_roots_cannot_be_read_is_a_discipline_error_naming_its_manifest() {
    let dir = workspace("roots");
    let project = dir.join("roundtrip");
    let manifest = dir.join("passthrough/src/osprey.toml");
    for broken in ["[project\nname =", "[project]\nsource_roots = 7\n"] {
        std::fs::write(&manifest, broken).expect("write checker manifest");
        let (code, stdout, stderr) = osprey(&project, "--check");
        assert_eq!(code, Some(1), "stdout: {stdout}");
        testkit::shows(
            &stderr,
            &[
                "count.ospml: discipline-error: checker `@osprey/passthrough` of discipline `passthrough` cannot read the source roots of",
                "passthrough/src/osprey.toml: ",
            ],
        );
    }
    drop(std::fs::remove_dir_all(dir));
}

/// The same out-of-range call in each flavor. No project gives a lone file a
/// checker, so running it would print a number its header promises to refuse.
const LONE: [(&str, &str); 5] = [
    ("half.osp", "// osprey: types=NAME\n\n// @bound p in 0..100\nfn half(p) = p\n\nprint(\"${half(101)}\")\n"),
    ("half.ospml", "// osprey: types=NAME\n\n// @bound p in 0..100\nhalf p = p\n\nprint \"${half 101}\"\n"),
    ("half.py", "# osprey: flavor=python\n# osprey: types=NAME\n\n# @bound p in 0..100\ndef half(p: int) -> int:\n    return p\n\nprint(half(101))\n"),
    ("half.ts", "// osprey: flavor=typescript\n// osprey: types=NAME\n\n// @bound p in 0..100\nfunction half(p: number): number {\n  return p;\n}\nconsole.log(half(101.0));\n"),
    ("half.dart", "// osprey: types=NAME\n\n// @bound p in 0..100\nint half(int p) {\n  return p;\n}\nvoid main() {\n  print(half(101));\n}\n"),
];

/// A header naming a discipline is a promise that a checker read the file. A
/// file outside a project has none, so every mode that vouches for the program
/// refuses it. [TYPES-DISCIPLINE-SELECT] (#781)
#[test]
fn a_lone_file_never_ignores_its_type_discipline() {
    let dir = testkit::scratch_dir("discipline_lone").expect("scratch dir");
    for (name, text) in LONE {
        let file = dir.join(name);
        let line = text
            .lines()
            .position(|l| l.contains("types="))
            .expect("header")
            + 1;
        for discipline in ["bounded", "nosuch"] {
            std::fs::write(&file, text.replace("NAME", discipline)).expect("write source");
            for mode in ["--check", "--run", "--llvm", "--compile"] {
                let (code, stdout, stderr) = osprey(&file, mode);
                assert_eq!(
                    code,
                    Some(1),
                    "{name} {discipline} {mode}: {stdout}{stderr}"
                );
                assert_eq!(
                    stdout, "",
                    "{name} {discipline} {mode} vouched for the file"
                );
                let expected = format!(
                    "{name}:{line}: Nothing checks the `{discipline}` guarantees in this file, because it is not part of a project. \
                     Add an `osprey.toml` that lists the package providing `{discipline}` under [dependencies], and check the project."
                );
                assert!(stderr.contains(&expected), "{name} {mode}: {stderr}");
            }
            let (code, symbols, _) = osprey(&file, "--symbols");
            assert_eq!(code, Some(0), "{name}: an editor still reads the outline");
            assert!(symbols.contains("half"), "{name}: {symbols}");
        }
        std::fs::write(&file, text.replace("NAME", "")).expect("write source");
        let (code, stdout, stderr) = osprey(&file, "--check");
        assert_eq!((code, stdout.as_str()), (Some(1), ""), "{name}: {stderr}");
        let expected = format!(
            "{name}:{line}: The `types=` header names no type discipline. \
             Write a name after it, such as `types=bounded`, or remove the header."
        );
        assert!(stderr.contains(&expected), "{name}: {stderr}");
        std::fs::write(&file, text.replace("NAME", "hm")).expect("write source");
        let (code, stdout, stderr) = osprey(&file, "--run");
        assert_eq!(code, Some(0), "{name} hm: {stderr}");
        assert!(stdout.starts_with("101"), "{name} hm: {stdout}");
    }
    std::fs::remove_dir_all(&dir).expect("remove scratch dir");
}

/// The one line a module of `count` unread contracts is told on stderr.
fn unread(at: &str, count: usize, mark: &str) -> String {
    let lines = if count == 1 {
        "contract line".to_owned()
    } else {
        format!("{count} contract lines")
    };
    format!(
        "{at}: warning: Nothing checks the {lines} in this module, because it names no type discipline. \
         Name one at the top of the file with `{mark} osprey: types=<name>`, or write \
         `{mark} osprey: types=hm` to leave its contracts unchecked.\n"
    )
}

/// Without a header nothing reads a contract, so the module is told so where
/// the line stands, whichever word opens it, and still builds and runs as it
/// did. `--warnings-as-errors` does not count it (#828).
#[test]
fn a_contract_line_no_checker_reads_is_warned_about() {
    let dir = testkit::scratch_dir("discipline_unread").expect("scratch dir");
    for (name, text) in LONE {
        let file = dir.join(name);
        let mark = if text.starts_with('#') { "#" } else { "//" };
        let bare = text.replace(&format!("{mark} osprey: types=NAME\n"), "");
        for contract in [
            "@bound p in 0..100",
            "@Requires 0 <= p && p < 101",
            "@ensures result == p",
            "@law half(p) <= p",
            "@demands",
        ] {
            let written = bare.replace("@bound p in 0..100", contract);
            std::fs::write(&file, &written).expect("write source");
            let line = written.lines().position(|l| l.contains(contract));
            let line = line.expect("contract line") + 1;
            let expected = unread(&format!("{name}:{line}:0"), 1, mark);
            let modes: &[&str] = if contract == "@bound p in 0..100" {
                &["--check", "--run", "--llvm", "--compile"]
            } else {
                &["--check"]
            };
            for mode in modes {
                let (code, stdout, stderr) = osprey(&file, mode);
                assert_eq!(code, Some(0), "{name} {mode}: {stderr}");
                assert!(stderr.contains(&expected), "{name} {mode}: {stderr}");
                assert_eq!(stderr.matches("Nothing checks").count(), 1, "{stderr}");
                assert!(
                    !stdout.contains("Nothing checks"),
                    "{name} {mode}: {stdout}"
                );
                if *mode == "--run" {
                    assert!(stdout.starts_with("101"), "{name}: {stdout}");
                }
            }
        }
        for prose in [
            "see @bound p in 0..100",
            "@boundary of p",
            "@bounds_checked",
            "@example half(2)",
            "requires p",
        ] {
            let written = bare.replace("@bound p in 0..100", prose);
            std::fs::write(&file, written).expect("write source");
            let (code, stdout, stderr) = osprey(&file, "--run");
            assert_eq!(code, Some(0), "{name} `{prose}`: {stderr}");
            assert!(stdout.starts_with("101"), "{name} `{prose}`: {stdout}");
            assert!(
                !stderr.contains("Nothing checks"),
                "{name} `{prose}`: {stderr}"
            );
        }
    }
    std::fs::remove_dir_all(&dir).expect("remove scratch dir");
}

/// The project check reads every module, and so does a check of one file of it;
/// each module is told once with its count, a string that holds a contract is no
/// comment, and neither gate on warnings changes the exit code.
#[test]
fn a_project_warns_once_for_each_module_no_checker_reads() {
    let dir = testkit::scratch_dir("discipline_unread_project").expect("scratch dir");
    let manifest =
        "[project]\nname = \"unread\"\nsource_roots = [\"src\"]\nentry = \"src/main.ospml\"\n";
    std::fs::create_dir_all(dir.join("src")).expect("source folder");
    std::fs::write(dir.join("osprey.toml"), manifest).expect("write manifest");
    let main = "namespace unread\n\nmain () = print \"${Palette::swatch 5}\"\n";
    std::fs::write(dir.join("src/main.ospml"), main).expect("write entry");
    let palette = dir.join("src/palette.ospml");
    let module = "namespace unread\n\nmodule Palette\n    /// Doc.\n    // @requires slot >= 0\n    export swatch slot = slot\n\n    //@ensures result >= 0\n    export other slot = \"${slot} // @bound slot in 0..9\"\n";
    std::fs::write(&palette, module).expect("write module");
    let expected = unread("palette.ospml:5:4", 2, "//");
    for checked in [&dir, &palette] {
        let (code, _, stderr) = osprey(checked, "--check");
        assert_eq!(code, Some(0), "{stderr}");
        assert!(stderr.contains(&expected), "{stderr}");
        assert_eq!(stderr.matches("Nothing checks").count(), 1, "{stderr}");
    }
    let (code, stdout, stderr) = osprey(&dir, "--run");
    assert_eq!((code, stdout.as_str()), (Some(0), "5\n"), "{stderr}");
    assert!(stderr.contains(&expected), "{stderr}");
    for (flag, said) in [("--warnings-as-errors", 1), ("--no-warnings", 0)] {
        let out = Command::new(env!("CARGO_BIN_EXE_osprey"))
            .arg(&dir)
            .args(["--run", "--quiet", flag])
            .output()
            .expect("run osprey");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{flag}: {stderr}");
        assert_eq!(out.stdout, b"5\n", "{flag}");
        assert_eq!(
            stderr.matches("Nothing checks").count(),
            said,
            "{flag}: {stderr}"
        );
    }
    let hushed = format!("// osprey: types=hm\n{module}");
    std::fs::write(&palette, hushed).expect("write module");
    let (code, stdout, stderr) = osprey(&dir, "--run");
    assert_eq!((code, stdout.as_str()), (Some(0), "5\n"), "{stderr}");
    assert!(!stderr.contains("Nothing checks"), "{stderr}");
    std::fs::remove_dir_all(&dir).expect("remove scratch dir");
}

/// An installed package's contract line is its author's to correct, so whoever
/// uses the package is not told about it; a line of their own, after code this
/// time, is (#828).
#[test]
fn an_installed_package_s_unread_contract_is_not_its_user_s_warning() {
    let dir = testkit::scratch_dir("discipline_unread_installed").expect("scratch dir");
    let release = dir.join(".osprey/packages/@o/shade/shade");
    std::fs::create_dir_all(dir.join("src")).expect("source folder");
    std::fs::create_dir_all(release.join("src")).expect("release folder");
    let manifest = "[project]\nname = \"app\"\nsource_roots = [\"src\"]\nentry = \"src/main.ospml\"\n\n[dependencies]\n\"@o/shade\" = { epoch = 1, min_release = 1 }\n";
    std::fs::write(dir.join("osprey.toml"), manifest).expect("write manifest");
    let package =
        "[project]\nname = \"shade\"\nsource_roots = [\"src\"]\n\n[package]\nname = \"@o/shade\"\n";
    std::fs::write(release.join("osprey.toml"), package).expect("write package manifest");
    let module = "namespace shade\n\nmodule Shade\n    // @requires slot >= 0\n    export darker slot = slot\n";
    std::fs::write(release.join("src/shade.ospml"), module).expect("write package module");
    let main = dir.join("src/main.ospml");
    let entry = "namespace app\n\nimport shade::Shade\n\nmain () = print \"${Shade::darker 5}\"";
    std::fs::write(&main, format!("{entry}\n")).expect("write entry");
    let (code, stdout, stderr) = osprey(&dir, "--run");
    assert_eq!((code, stdout.as_str()), (Some(0), "5\n"), "{stderr}");
    assert!(!stderr.contains("Nothing checks"), "{stderr}");
    std::fs::write(&main, format!("{entry} // @ensures nothing\n")).expect("write entry");
    let (code, stdout, stderr) = osprey(&dir, "--run");
    assert_eq!((code, stdout.as_str()), (Some(0), "5\n"), "{stderr}");
    assert!(
        stderr.contains(&unread("main.ospml:5:37", 1, "//")),
        "{stderr}"
    );
    assert_eq!(stderr.matches("Nothing checks").count(), 1, "{stderr}");
    std::fs::remove_dir_all(&dir).expect("remove scratch dir");
}

/// However an editor or a hand spells the header, it still asks for a checker.
#[test]
fn every_spelling_of_the_header_is_read() {
    let dir = testkit::scratch_dir("discipline_spelling").expect("scratch dir");
    let file = dir.join("half.osp");
    for header in [
        "\u{feff}// osprey: types=bounded\r\n",
        "//osprey: types=bounded\n",
        "//  osprey:  types = bounded\n",
        "//osprey:types=bounded\n",
        "\n// a note first\n\t// osprey: types=bounded\n",
    ] {
        std::fs::write(&file, format!("{header}print(\"ran\")\n")).expect("write source");
        let (code, stdout, stderr) = osprey(&file, "--run");
        assert_eq!(
            (code, stdout.as_str()),
            (Some(1), ""),
            "{header:?}: {stderr}"
        );
        assert!(
            stderr.contains("Nothing checks the `bounded` guarantees"),
            "{header:?}: {stderr}"
        );
    }
    std::fs::write(&file, "// osprey: typesetting=bounded\nprint(\"ran\")\n")
        .expect("write source");
    let (code, stdout, stderr) = osprey(&file, "--run");
    assert_eq!(
        (code, stdout.as_str()),
        (Some(0), "ran\n"),
        "another word: {stderr}"
    );
    std::fs::remove_dir_all(&dir).expect("remove scratch dir");
}

/// One file of a project is checked by that project's disciplines, by the
/// file's header or the manifest's `types`, in the words the project check
/// uses. [TYPES-DISCIPLINE-SELECT] (#839)
#[test]
fn one_file_of_a_project_is_checked_by_its_discipline() {
    let dir = testkit::scratch_dir("discipline_one_file").expect("scratch dir");
    let project = dir.join("rates");
    copy_tree(&fixture("bounded_roundtrip"), &project);
    let checker = repo_root().join("src/osprey/packages/bounded");
    let manifest = project.join("osprey.toml");
    edit(
        &manifest,
        "../../../packages/bounded",
        &checker.display().to_string().replace('\\', "/"),
    );
    let (file, main) = (
        project.join("src/percent.ospml"),
        project.join("src/main.ospml"),
    );
    let (code, _, stderr) = osprey(&file, "--check");
    assert_eq!(code, Some(0), "an honest file still checks: {stderr}");
    let honest = std::fs::read_to_string(&file).expect("read module");
    let refused = "bounded/unknown: argument `total` to `scale` has no bound";
    edit(&file, "scale (25, total)", "scale (total, 4)");
    let (_, _, whole) = osprey(&project, "--check");
    assert!(whole.contains(refused), "{whole}");
    for mode in ["--check", "--run", "--llvm", "--compile"] {
        let (code, stdout, stderr) = osprey(&file, mode);
        assert_eq!((code, stdout.as_str()), (Some(1), ""), "{mode}: {stderr}");
        assert_eq!(stderr, whole, "{mode} says what the project check says");
    }
    let inside = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .current_dir(project.join("src"))
        .args(["percent.ospml", "--check", "--memory=gc"])
        .output()
        .expect("run osprey inside the project");
    let said = String::from_utf8_lossy(&inside.stderr);
    assert!(
        !inside.status.success() && said.contains(refused),
        "a bare file name: {said}"
    );
    // The manifest selects the discipline for a file with no header.
    edit(&file, "// osprey: types=bounded\n", "");
    edit(&manifest, "[project]\n", "[project]\ntypes = \"bounded\"\n");
    edit(
        &main,
        "namespace roundtrip\n",
        "// osprey: types=hm\nnamespace roundtrip\n",
    );
    let (code, _, stderr) = osprey(&file, "--check");
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains(refused), "{stderr}");
    std::fs::write(&file, honest).expect("restore module");
    let (code, stdout, stderr) = osprey(&main, "--run");
    assert_eq!(
        code,
        Some(1),
        "a plain file still stands alone: {stdout}{stderr}"
    );
    std::fs::remove_dir_all(&dir).expect("remove scratch dir");
}
