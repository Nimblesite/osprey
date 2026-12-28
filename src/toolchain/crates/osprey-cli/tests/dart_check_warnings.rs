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
  final seen = <int>[];
  seen.add(1);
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

/// A Dart signature's declared types are its API (`String whisper()`), so
/// in a single file and in a project alike only the unused parameter warns
/// (#708).
const FLAWED_EXPECTED: Expected = &[("6:", "The parameter `volume` is never used.")];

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
        (FLAWED, UNREAD, [FLAWED_EXPECTED, FLAWED_EXPECTED, unread]),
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

/// Every Dart declaration form with its `///` doc (#689): the module's
/// leading block, a typedef, abstract, derived, sealed and mutable classes,
/// and a field. The declarations lowering generates from them (`*_Fields`,
/// `*_new`, `*_Store`, accessors, the vtable closure's return type) are
/// covered by those docs. Implements [FLAVOR-DART-DOCS] and
/// [DOC-EXPORT-COMPANION].
const DOCUMENTED: &str = "// osprey: namespace=docs
// osprey: module=Shapes

/// Shapes, what they are made of, and the callbacks that draw them.

/// Called with nothing when a shape is tapped.
typedef VoidCallback = void Function();

/// The base of every shape.
abstract class Shape {
  /// Builds a shape.
  const Shape();

  /// The shape's area.
  double area();
}

/// A square with one side length.
class Square extends Shape {
  /// The length of each side.
  final double side;

  /// A square of [side].
  const Square(this.side);

  /// The side squared.
  @override
  double area() => side * side;
}

/// What a shape is made of.
sealed class Stuff {}

/// A solid material.
class Solid extends Stuff {
  /// How dense it is.
  final int density;

  /// A solid of [density].
  Solid(this.density);
}

/// A counter whose value changes.
class Counter {
  /// The current count.
  int count = 0;

  /// Starts again from zero.
  void reset() {
    count = 0;
  }
}
";

/// The `///` lines [`DOCUMENTED`] loses in its undocumented twin.
const DROPPED: [&str; 5] = [
    "/// Shapes, what they are made of, and the callbacks that draw them.\n",
    "/// Called with nothing when a shape is tapped.\n",
    "/// A square with one side length.\n",
    "/// A solid material.\n",
    "/// The current count.\n",
];

const SHAPES: &str = "[project]
name = \"docs\"
source_roots = [\"lib\"]
dart_sources = [\"lib/shapes.dart\"]

[package]
name = \"@osprey/docs\"
license = \"MIT\"
summary = \"Dart docs on every declaration form\"
";

#[test]
fn dart_docs_reach_every_declaration_and_cover_what_lowering_generates(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_docs_{}", std::process::id()));
    drop(std::fs::remove_dir_all(&root));
    let undocumented = DROPPED
        .iter()
        .fold(DOCUMENTED.to_owned(), |text, line| text.replace(line, ""));
    let documented: Expected = &[
        (
            "28:",
            "The exported function `Shapes::Square_area` has no example.",
        ),
        (
            "49:",
            "The exported function `Shapes::Counter_reset` has no example.",
        ),
    ];
    let bare: Expected = &[
        (
            "2:",
            "The module `Shapes` exports code but has no doc comment.",
        ),
        (
            "5:",
            "The exported type `Shapes::VoidCallback` has no doc comment.",
        ),
        (
            "16:",
            "The exported type `Shapes::Square` has no doc comment.",
        ),
        (
            "25:",
            "The exported function `Shapes::Square_area` has no example.",
        ),
        (
            "31:",
            "The exported type `Shapes::Solid_Data` has no doc comment.",
        ),
        ("41:", "`Shapes::Counter_dartGet_count` has no doc comment."),
        (
            "44:",
            "The exported function `Shapes::Counter_reset` has no example.",
        ),
    ];
    for (name, text, expected) in [
        ("documented", DOCUMENTED, documented),
        ("undocumented", undocumented.as_str(), bare),
    ] {
        let dir = root.join(name);
        let files = [
            (dir.join("osprey.toml"), SHAPES.to_owned()),
            (dir.join("lib/shapes.dart"), text.to_owned()),
        ];
        let (passed, output) = check(&files, &dir)?;
        assert_only(&dir, passed, &output, expected);
        for generated in [
            "_Fields",
            "_new",
            "_Store",
            "_alloc",
            "_dartSet_",
            "<lambda>",
        ] {
            assert!(
                !output.contains(generated),
                "{name}: {generated} reported:\n{output}"
            );
        }
    }
    std::fs::remove_dir_all(&root)?;
    Ok(())
}

/// Exact #687 regression: Dart lowering's compiler-synthesized annotations
/// (`__store`, `__acc`, `__item`, `__dart#cascade`, typed list / cast / init
/// helpers) and the bundled `dart_core` namespace across multiple folders must
/// produce zero warnings, while a user-written redundant annotation on a
/// Dart-library type still warns in source form without `__osp_…`.
#[test]
fn dart_lowering_synthetics_and_bundled_folders_never_warn_or_mangle(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_synth_{}", std::process::id()));
    drop(std::fs::remove_dir_all(&root));
    std::fs::create_dir_all(&root)?;
    let root = std::fs::canonicalize(&root)?;
    let manifest = "[project]\nname = \"bookstore\"\nsource_roots = [\"lib\", \"test\"]\ndart_sources = [\"lib/src/data/author.dart\", \"lib/src/data/library.dart\", \"test/library_test.dart\"]\nentry = \"test/library_test.dart\"\n[modules]\nallow_wildcard_imports = true\n";
    let author = "class Author {\n  String name;\n  List<String> titles = [];\n  Author(this.name);\n  void addTitle(String title) {\n    titles.add(title);\n  }\n}\n";
    let library = "import 'author.dart';\n\nclass Library {\n  List<Author> authors = [];\n  Library();\n  void addAuthor(String name, String title) {\n    final author = Author(name)..addTitle(title);\n    authors.add(author);\n  }\n  void seed(Library target) {\n    final same = target..addAuthor('Ada', 'Notes')..addAuthor('Grace', 'Compilers');\n    print(same.authors.length);\n  }\n}\n";
    let clean_test = "import 'package:bookstore/src/data/author.dart';\nimport 'package:bookstore/src/data/library.dart';\n\nmain() {\n  final lib = Library();\n  lib.seed(lib);\n  if (lib.authors.length == 0) {\n    throw 'empty';\n  }\n  final extra = <int>[1, 2];\n  final solo = Author('Solo');\n  final tag = lib.authors.length > 0 ? solo.name : null;\n  print(tag!);\n  print(extra[0]);\n}\n";
    let file = |p: &str, t: &str| (root.join(p), t.to_owned());

    let clean_files = vec![
        file("clean/osprey.toml", manifest),
        file("clean/lib/src/data/author.dart", author),
        file("clean/lib/src/data/library.dart", library),
        file("clean/test/library_test.dart", clean_test),
    ];
    let (passed, text) = check(&clean_files, &root.join("clean"))?;
    assert_only(&root.join("clean"), passed, &text, &[]);

    let noisy_test = "import 'package:bookstore/src/data/author.dart';\nimport 'package:bookstore/src/data/library.dart';\n\nmain() {\n  final lib = Library()..addAuthor('Ada', 'Notes');\n  final Author first = Author('Solo');\n  print(lib.authors.length);\n  print(first.name);\n}\n";
    let noisy_files = vec![
        file("noisy/osprey.toml", manifest),
        file("noisy/lib/src/data/author.dart", author),
        file("noisy/lib/src/data/library.dart", library),
        file("noisy/test/library_test.dart", noisy_test),
    ];
    let (passed, text) = check(&noisy_files, &root.join("noisy"))?;
    assert_only(
        &root.join("noisy"),
        passed,
        &text,
        &[(
            "6:",
            "The type `bookstore::src/data/author.dart::Library::Author` on `first` is not needed because Osprey already infers it. Remove it.",
        )],
    );
    assert!(
        !text.contains("__osp_")
            && !text.contains("__store")
            && !text.contains("__acc")
            && !text.contains("__item")
            && !text.contains("__dart#")
            && !text.contains("dart_core"),
        "Dart warning leaked compiler internals:\n{text}"
    );

    let single = "class Counter {\n  int value;\n  Counter(this.value);\n  bump() {\n    value = value + 1;\n  }\n}\n\nclass Point {\n  final int x;\n  Point(int v) : x = v;\n}\n\nmain() {\n  final Counter c = Counter(0);\n  final same = c..bump()..bump();\n  final p = Point(same.value);\n  print(p.x);\n}\n";
    let (passed, text) = check(
        &[file("single/main.dart", single)],
        &root.join("single/main.dart"),
    )?;
    assert_only(
        &root.join("single/main.dart"),
        passed,
        &text,
        &[(
            "15:",
            "The type `single::Counter` on `c` is not needed because Osprey already infers it. Remove it.",
        )],
    );
    assert!(
        !text.contains("__dart#cascade")
            && !text.contains("__store")
            && !text.contains("__acc")
            && !text.contains("__item")
            && !text.contains("__dart.fieldInit"),
        "Single-file Dart warning leaked compiler internals:\n{text}"
    );

    // The fault messages lowering inserts (#744) are the compiler's own, so
    // however often they appear none is a repeated literal of the user's.
    let faults = "/// A sum of every checked read.\nint total(List<int> xs, int? maybe, double d) {\n  final a = xs[0] + xs[1] + xs[2] + xs[3];\n  final b = maybe! + maybe! + maybe!;\n  final c = d.toInt() + d.floor() + d.round() + d.ceil();\n  final e = xs.first + xs.last + xs.first;\n  return a + b + c + e;\n}\n\nmain() {\n  print(total([1, 2, 3, 4], 5, 2.5));\n}\n";
    let (passed, text) = check(
        &[file("faults/main.dart", faults)],
        &root.join("faults/main.dart"),
    )?;
    assert_only(&root.join("faults/main.dart"), passed, &text, &[]);

    // A loop or branch join rebinds every local it carries; that rebinding
    // is the compiler's, never an unused variable of the user's (#715), nor is
    // a `var` both branches overwrite (#745) or a callback parameter its
    // function type fixes (#746), while a local never read still warns.
    let joins = "/// The last hue seen.\ndouble bisect(List<double> hues) {\n  var left = 0.0;\n  var right = 0.0;\n  var started = false;\n  for (var n = 0; n < hues.length; n++) {\n    final h = hues[n];\n    if (!started) {\n      left = h;\n      started = true;\n      continue;\n    }\n    if (h > left) {\n      right = h;\n    } else {\n      left = h;\n    }\n  }\n  var j = 0;\n  while (j < 2) {\n    j++;\n  }\n  final spare = 3;\n  var plane = -1;\n  if (hues.length > 2) {\n    plane = 1;\n  } else {\n    plane = 2;\n  }\n  final zeros = hues.map((h) => 0.0).toList();\n  return plane + zeros.length + 0.5;\n}\n\nmain() {\n  print(bisect([1.0, 3.0, 2.0]));\n}\n";
    let (passed, text) = check(
        &[file("joins/main.dart", joins)],
        &root.join("joins/main.dart"),
    )?;
    assert_only(
        &root.join("joins/main.dart"),
        passed,
        &text,
        &[("23:", "The variable `spare` is never used.")],
    );

    std::fs::remove_dir_all(&root)?;
    Ok(())
}

/// Exact #685 regression: a Dart file importing a sibling barrel (`rendering.dart`
/// with `export 'widgets.dart' show RenderView;`) or a selective sibling `show`
/// gets zero false `unused-import` warnings, while a genuinely unused Dart
/// import warns using the import as the user wrote it.
#[test]
fn dart_unused_import_respects_dart_barrels_siblings_and_written_spelling(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_imports_{}", std::process::id()));
    drop(std::fs::remove_dir_all(&root));
    let manifest = "[project]\nname = \"dart_imports\"\nsource_roots = [\"lib\"]\ndart_sources = [\"lib/widgets.dart\", \"lib/rendering.dart\", \"lib/idle.dart\", \"lib/gestures.dart\", \"lib/main.dart\"]\nentry = \"lib/main.dart\"\n[modules]\nallow_wildcard_imports = true\n";
    let widgets = "// osprey: namespace=flutter\n// osprey: module=Widgets\nclass RenderView { final int width; RenderView(this.width); }\nclass Widget { final int id; Widget(this.id); }\nclass Unused { final int z; Unused(this.z); }\n";
    let rendering = "// osprey: namespace=flutter\n// osprey: module=Rendering\nimport 'widgets.dart';\nexport 'widgets.dart' show RenderView;\nclass RenderObject { final int size; RenderObject(this.size); }\n";
    let idle = "// osprey: namespace=other\n// osprey: module=Idle\nint nothing() => 0;\n";
    let clean_gestures = "// osprey: namespace=flutter\n// osprey: module=Gestures\nimport 'widgets.dart';\nimport 'rendering.dart';\nint measure() => RenderObject(2).size + Widget(1).id;\n";
    let clean_main = "// osprey: namespace=flutter\n// osprey: module=Main\nimport 'widgets.dart' show RenderView;\nimport 'gestures.dart';\nmain() { print(measure() + RenderView(10).width); }\n";
    let file = |p: &str, t: &str| (root.join(p), t.to_owned());

    let clean_files = vec![
        file("clean/osprey.toml", manifest),
        file("clean/lib/widgets.dart", widgets),
        file("clean/lib/rendering.dart", rendering),
        file("clean/lib/idle.dart", idle),
        file("clean/lib/gestures.dart", clean_gestures),
        file("clean/lib/main.dart", clean_main),
    ];
    let (passed, text) = check(&clean_files, &root.join("clean"))?;
    assert_only(&root.join("clean"), passed, &text, &[]);

    let noisy_main = "// osprey: namespace=flutter\n// osprey: module=Main\nimport 'widgets.dart' show RenderView;\nimport 'widgets.dart' show Unused;\nimport 'package:other/idle.dart' as idle;\nimport 'gestures.dart';\nmain() { print(measure() + RenderView(10).width); }\n";
    let noisy_files = vec![
        file("noisy/osprey.toml", manifest),
        file("noisy/lib/widgets.dart", widgets),
        file("noisy/lib/rendering.dart", rendering),
        file("noisy/lib/idle.dart", idle),
        file("noisy/lib/gestures.dart", clean_gestures),
        file("noisy/lib/main.dart", noisy_main),
    ];
    let (passed, text) = check(&noisy_files, &root.join("noisy"))?;
    assert_only(
        &root.join("noisy"),
        passed,
        &text,
        &[
            (
                "4:",
                "The import `'widgets.dart' show Unused` is never used. Remove it.",
            ),
            (
                "5:",
                "The import `'package:other/idle.dart' as idle` is never used. Remove it.",
            ),
        ],
    );
    assert!(
        !text.contains("already in this file's namespace")
            && !text.contains("flutter::Widgets")
            && !text.contains("other::Idle"),
        "Dart import warning leaked lowered Osprey spelling:\n{text}"
    );

    std::fs::remove_dir_all(&root)?;
    Ok(())
}
