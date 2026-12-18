//! `osprey --check --warnings-as-errors` on Dart reports only what the user
//! wrote (#664): never the bundled `dart_core` library's annotations, which
//! landed on lines the user's file does not have, never its undocumented
//! exports, and never the receiver `this` every lowered method takes.
//! Implements [TYPE-WARNINGS-BUNDLED].

use std::path::{Path, PathBuf};
use std::process::Command;

type Expected = &'static [(&'static str, &'static str)];

const CLEAN: &str = "class Greeter {
  final String name;
  Greeter(this.name);
  hello() => 'hello';
  greet() => 'hi ' + name;
}

main() {
  final g = Greeter('kite');
  final uri = Uri.parse('https://ospreylang.dev/docs/start?x=1#intro');
  print(g.hello());
  print(g.greet());
  print(uri.resolve('../blog').toString());
}
";

/// [`CLEAN`] plus an unused parameter (line 6) and a redundant return type
/// (line 7): the two warnings the user can act on.
const FLAWED: &str = "class Greeter {
  final String name;
  Greeter(this.name);
  hello() => 'hello';
  greet() => 'hi ' + name;
  shout(volume) => 'loud';
  String whisper() => 'psst';
}

main() {
  final g = Greeter('kite');
  final uri = Uri.parse('https://ospreylang.dev/docs/start?x=1#intro');
  print(g.hello());
  print(g.greet() + g.shout(3) + g.whisper());
  print(uri.resolve('../blog').toString());
}
";

const FLAWED_EXPECTED: Expected = &[
    ("6:", "The parameter `volume` is never used."),
    ("7:", "The return type `string` on"),
];

/// In a project `whisper` is an exported member, whose signature is API, so
/// only the unused parameter remains.
const FLAWED_PROJECT: Expected = &[("6:", "The parameter `volume` is never used.")];

const PROJECT: &str = "[project]
name = \"dart_check_warnings\"
entry = \"lib/main.dart\"
source_roots = [\"lib\"]
dart_sources = [\"lib/main.dart\"]
";

const PACKAGE: &str = "[project]
name = \"dart_check_package\"
source_roots = [\"lib\"]
dart_sources = [\"lib/greeter.dart\"]

[package]
name = \"@osprey/dart-check-package\"
license = \"MIT\"
summary = \"A Dart package with one documented class\"
";

/// A documented library: every export says what it is for. `hello` never
/// reads its receiver.
const LIBRARY: &str = "/// Greets one name, and resolves links against the Osprey site.
class Greeter {
  /// Who this greets.
  final String name;

  /// A greeter for [name].
  Greeter(this.name);

  /// Says hello without reading [name].
  hello() => 'hello';

  /// Says hi to [name], linking the docs.
  greet() => 'hi ' + name + Uri.parse('https://ospreylang.dev/').resolve('a').toString();
}
";

/// [`LIBRARY`] with one method that never reads its parameter (line 16).
const UNREAD: &str = "/// Greets one name, and resolves links against the Osprey site.
class Greeter {
  /// Who this greets.
  final String name;

  /// A greeter for [name].
  Greeter(this.name);

  /// Says hello without reading [name].
  hello() => 'hello';

  /// Says hi to [name], linking the docs.
  greet() => 'hi ' + name + Uri.parse('https://ospreylang.dev/').resolve('a').toString();

  /// Shouts, whatever the volume.
  shout(volume) => 'loud';
}
";

/// Each layout: its files and the path `osprey` checks.
fn layouts(root: &Path, program: &str, library: &str) -> Vec<(Vec<(PathBuf, String)>, PathBuf)> {
    let file = |path: &str, text: &str| (root.join(path), text.to_owned());
    vec![
        (
            vec![file("single/main.dart", program)],
            root.join("single/main.dart"),
        ),
        (
            vec![
                file("project/osprey.toml", PROJECT),
                file("project/lib/main.dart", program),
            ],
            root.join("project"),
        ),
        (
            vec![
                file("package/osprey.toml", PACKAGE),
                file("package/lib/greeter.dart", library),
            ],
            root.join("package"),
        ),
    ]
}

fn check(files: &[(PathBuf, String)], target: &Path) -> std::io::Result<(bool, String)> {
    for (path, text) in files {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, text)?;
    }
    let run = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(target)
        .args(["--check", "--warnings-as-errors"])
        .output()?;
    let text =
        String::from_utf8_lossy(&run.stderr).into_owned() + &String::from_utf8_lossy(&run.stdout);
    Ok((run.status.success(), text))
}

fn assert_only(target: &Path, passed: bool, text: &str, expected: Expected) {
    let shown = |marker: &str| text.lines().filter(|line| line.contains(marker)).count();
    let at = target.display();
    assert!(
        !text.contains("dart_core") && !text.contains("Core::"),
        "{at}: bundled library leaked:\n{text}"
    );
    assert!(!text.contains("`this`"), "{at}: receiver reported:\n{text}");
    assert_eq!(
        shown("warning:") + shown("error:"),
        expected.len(),
        "{at}:\n{text}"
    );
    for (line, message) in expected {
        let found = text
            .lines()
            .any(|row| row.trim_start().starts_with(line) && row.contains(message));
        assert!(found, "{at}: missing {line} {message}:\n{text}");
    }
    assert_eq!(passed, expected.is_empty(), "{at}:\n{text}");
}

#[test]
fn dart_check_reports_only_the_users_own_code() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_check_{}", std::process::id()));
    let unread: Expected = &[("16:", "The parameter `volume` is never used.")];
    let runs: [(&str, &str, [Expected; 3]); 2] = [
        (CLEAN, LIBRARY, [&[], &[], &[]]),
        (FLAWED, UNREAD, [FLAWED_EXPECTED, FLAWED_PROJECT, unread]),
    ];
    for (program, library, expectations) in runs {
        for ((files, target), expected) in layouts(&root, program, library)
            .into_iter()
            .zip(expectations)
        {
            let (passed, text) = check(&files, &target)?;
            assert_only(&target, passed, &text, expected);
        }
    }
    std::fs::remove_dir_all(&root)?;
    Ok(())
}
