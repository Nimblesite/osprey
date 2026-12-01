//! Multi-file project tests for cross-file Dart subclassing, constructor
//! resolution, and Flutter `StatelessWidget` lowering ([FLAVOR-DART-SUBCLASS]).
use std::fs;
use std::path::Path;

fn write_files(root: &Path, files: &[(&str, &str)]) -> Result<(), String> {
    for (rel, content) in files {
        let full = root.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create dir: {e}"))?;
        }
        fs::write(&full, content).map_err(|e| format!("write {rel}: {e}"))?;
    }
    Ok(())
}

fn load_and_check(name: &str, files: &[(&str, &str)]) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!(
        "osprey_dart_subclass_{name}_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    write_files(&dir, files)?;
    let (config, sources) =
        osprey_project::load(&dir).map_err(|e| format!("load failed: {e:?}"))?;
    let assembled = osprey_project::assemble(&config, &sources)
        .map_err(|e| format!("assemble failed: {e:?}"))?;
    let errors = osprey_types::check_program(&assembled.program);
    let _ = fs::remove_dir_all(&dir);
    if !errors.is_empty() {
        return Err(format!("typecheck failed for {name}: {errors:?}"));
    }
    Ok(())
}

#[test]
fn cross_file_abstract_class_and_subclasses_assemble_and_typecheck() -> Result<(), String> {
    load_and_check(
        "zoo",
        &[
            (
                "osprey.toml",
                r#"
[project]
name = "zoo"
source_roots = ["src"]
dart_sources = ["src/animals.dart", "src/dogs.dart", "src/cats.dart", "src/main.dart"]
entry = "src/main.dart"

[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                "src/animals.dart",
                r"
// osprey: namespace=zoo
// osprey: module=Animals

abstract class Animal {
  final String name;
  const Animal(this.name);
  String speak();
  String describe() => 'Animal($name)';
}
",
            ),
            (
                "src/dogs.dart",
                r"
// osprey: namespace=zoo
// osprey: module=Dogs

import 'animals.dart';

class Dog extends Animal {
  final String breed;
  const Dog(super.name, this.breed);

  @override
  String speak() => '$name barks ($breed)';
}
",
            ),
            (
                "src/cats.dart",
                r"
// osprey: namespace=zoo
// osprey: module=Cats

import 'animals.dart';

class Cat extends Animal {
  const Cat(super.name);

  @override
  String speak() => '$name meows';

  @override
  String describe() => 'Cat($name)';
}
",
            ),
            (
                "src/main.dart",
                r"
// osprey: namespace=zoo
// osprey: module=Main

import 'animals.dart';
import 'dogs.dart';
import 'cats.dart';

String render(Animal a) => '${a.name}: ${a.speak()} | ${a.describe()}';

void main() {
  final List<Animal> pets = [Dog('Rex', 'Lab'), Cat('Mittens')];
  final Dog d = Dog('Fido', 'Poodle');
  print(render(d));
  print(length(pets));
}
",
            ),
        ],
    )
}

#[test]
fn cross_file_stateless_widget_assembles_and_typechecks() -> Result<(), String> {
    load_and_check(
        "widgets",
        &[
            (
                "osprey.toml",
                r#"
[project]
name = "app"
source_roots = ["src"]
dart_sources = ["src/widgets.dart", "src/books_screen.dart", "src/main.dart"]
entry = "src/main.dart"

[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                "src/widgets.dart",
                r"
// osprey: namespace=app
// osprey: module=Widgets

class BuildContext {
  final String theme;
  const BuildContext(this.theme);
}

sealed class Widget {}

class Text extends Widget {
  final String data;
  const Text(this.data);
}

class Stateless extends Widget {
  final String typeName;
  final Widget Function(BuildContext) build;
  const Stateless(this.typeName, this.build);
}

abstract class StatelessWidget extends Widget {
  Widget build(BuildContext context);
}
",
            ),
            (
                "src/books_screen.dart",
                r"
// osprey: namespace=app
// osprey: module=BooksScreen

import 'widgets.dart';

class BooksScreen extends StatelessWidget {
  final String title;
  const BooksScreen({required this.title});

  @override
  Widget build(BuildContext context) {
    return Text('${context.theme}:$title');
  }
}
",
            ),
            (
                "src/main.dart",
                r"
// osprey: namespace=app
// osprey: module=Main

import 'widgets.dart';
import 'books_screen.dart';

void main() {
  final Widget screen = BooksScreen(title: 'Dune');
  final List<Widget> items = [screen, Text('End')];
  print(length(items));
}
",
            ),
        ],
    )
}

#[test]
fn unannotated_package_and_relative_imports_preserve_library_identity() -> Result<(), String> {
    load_and_check("bookstore", &[
        ("osprey.toml", r#"[project]
name = "bookstore"
source_roots = ["lib"]
dart_sources = ["lib/main.dart","lib/src/data/book.dart","lib/src/screens/book.dart"]
[modules]
allow_wildcard_imports = true
"#),
        ("lib/src/data/book.dart", "String title() => 'Dune';"),
        ("lib/src/screens/book.dart", "import '../data/./book.dart' show title;\nString heading() => title();"),
        ("lib/main.dart", "import 'package:bookstore/src/screens/book.dart' show heading;\nvoid main() { print(heading()); }"),
    ])
}

#[test]
fn unchanged_bookstore_models_construct_with_their_declared_defaults() -> Result<(), String> {
    load_and_check("bookstore_models", &[
        ("osprey.toml", r#"[project]
name = "bookstore"
source_roots = ["lib"]
dart_sources = ["lib/main.dart","lib/src/data/book.dart","lib/src/data/author.dart"]
[modules]
allow_wildcard_imports = true
"#),
        ("lib/src/data/author.dart", include_str!("../../../../osprey/examples/bookstore/lib/src/data/author.dart")),
        ("lib/src/data/book.dart", include_str!("../../../../osprey/examples/bookstore/lib/src/data/book.dart")),
        ("lib/main.dart", "import 'src/data/author.dart';\nimport 'src/data/book.dart';\nList<Book> bibliography(Author a) => a.books;\nvoid main() { final a = Author(1, 'Ursula'); final b = Book(2, 'Lathe', false, true, a); print(bibliography(b.author)); }"),
    ])
}

#[test]
fn dart_ordering_operators_dispatch_on_instance_type() -> Result<(), String> {
    load_and_check("dart_ordering", &[
        ("osprey.toml", r#"[project]
name = "ordering"
source_roots = ["lib"]
dart_sources = ["lib/size.dart", "lib/main.dart"]
entry = "lib/main.dart"
[modules]
allow_wildcard_imports = true
"#),
        ("lib/size.dart", r"
class WindowSize {
  const WindowSize(this.order);
  final int order;
  static const WindowSize narrow = WindowSize(0);
  static const WindowSize wide = WindowSize(1);
  bool operator <(WindowSize other) => order < other.order;
  bool operator <=(WindowSize other) => order <= other.order;
  bool operator >(WindowSize other) => order > other.order;
  bool operator >=(WindowSize other) => order >= other.order;
}
"),
        ("lib/main.dart", r"
import 'size.dart';
bool conjunction(bool a, bool b, bool c, bool d, bool e) => a && b && c && d && e;
void main() {
  print(conjunction(
    WindowSize.narrow < WindowSize.wide,
    WindowSize.narrow <= WindowSize.wide,
    WindowSize.wide > WindowSize.narrow,
    WindowSize.wide >= WindowSize.narrow,
    1 <= 2,
  ));
}
"),
    ])
}

#[test]
fn dart_list_spreads_preserve_the_declared_element_type() -> Result<(), String> {
    load_and_check("dart_list_spreads", &[
        ("osprey.toml", r#"[project]
name = "spreads"
source_roots = ["lib"]
entry = "lib/main.dart"
"#),
        ("lib/main.dart", r"
List<int> collect(List<int> values, List<int>? optional) =>
    <int>[0, ...values, ...?optional, 9];
void main() {
  print(collect([1, 2], null));
  print(collect([1, 2], [3, 4]));
}
"),
    ])
}

#[test]
fn dart_switch_guards_can_bind_and_fall_through() -> Result<(), String> {
    load_and_check("dart_switch_guards", &[
        ("osprey.toml", r#"[project]
name = "guards"
source_roots = ["lib"]
entry = "lib/main.dart"
"#),
        ("lib/main.dart", r"
int selector(int value) { print('selector'); return value; }
bool reject() { print('guard'); return false; }
int classify(int value) {
  final candidate = 99;
  return switch (selector(value)) {
    var candidate when candidate < 0 => 1,
    5 when reject() => 2,
    5 => 3,
    _ => candidate,
  };
}
void main() { print([classify(-1), classify(5), classify(10)]); }
"),
    ])
}

#[test]
fn dart_string_throw_is_valid_in_a_guard_block() -> Result<(), String> {
    load_and_check("dart_string_throw", &[
        ("osprey.toml", r#"[project]
name = "throw_example"
source_roots = ["lib"]
entry = "lib/main.dart"
"#),
        ("lib/main.dart", r"
int guarded(bool missing, String message) {
  if (missing) { throw (message); }
  return 7;
}
void main() {
  print([guarded(false, 'present'), guarded(true, 'missing')]);
  print('unreachable');
}
"),
    ])
}

#[test]
fn dart_entry_handles_throws_in_other_libraries() -> Result<(), String> {
    load_and_check("dart_shared_error", &[
        ("osprey.toml", r#"[project]
name = "dart_shared_error"
source_roots = ["lib"]
dart_sources = ["lib/helper.dart", "lib/nested.dart"]
entry = "lib/main.dart"
[modules]
allow_wildcard_imports = true
"#),
        ("lib/helper.dart", "import 'nested.dart';\nint guarded(bool missing) => missing ? failWith('missing') : 7;"),
        ("lib/nested.dart", "int failWith(String message) => throw message;"),
        ("lib/main.dart", "import 'helper.dart';\nvoid main() { print(guarded(false)); final _ = guarded(true); print('unreachable'); }"),
    ])
}

#[test]
fn dart_integer_bitmask_operators_typecheck() -> Result<(), String> {
    load_and_check("dart_bitmask", &[
        ("osprey.toml", r#"[project]
name = "bitmask"
source_roots = ["lib"]
entry = "lib/main.dart"
"#),
        ("lib/main.dart", "int mask(int original, int flag) => original | flag;\nvoid main() { print([mask(16, 4), 3 | 5 & 6, -1 ^ 7, ~7]); }"),
    ])
}

#[test]
fn dart_for_in_can_return_to_the_enclosing_function() -> Result<(), String> {
    load_and_check("dart_for_in", &[
        ("osprey.toml", r#"[project]
name = "dart_loop"
source_roots = ["lib"]
entry = "lib/main.dart"
"#),
        ("lib/main.dart", r"
int firstOver(List<int> items, int limit) {
  for (final int item in items) {
    print(item);
    if (item > limit) { return item; }
  }
  return -1;
}
void main() { print([firstOver([1, 3, 5], 2), firstOver([], 2), firstOver([1, 2], 2)]); }
"),
    ])
}

#[test]
fn unannotated_dart_barrels_resolve_export_cycles_and_diamonds() -> Result<(), String> {
    load_and_check("dart_barrels", &[
        ("osprey.toml", r#"[project]
name = "barrels"
source_roots = ["lib"]
entry = "lib/main.dart"
dart_sources = ["lib/api.dart", "lib/src/intermediate.dart", "lib/src/leaf.dart", "lib/src/filtered.dart"]
[modules]
allow_wildcard_imports = true
"#),
        ("lib/main.dart", "import 'api.dart';\nvoid main() { print(value()); }"),
        ("lib/api.dart", "export 'src/intermediate.dart';\nexport 'src/leaf.dart';\nexport 'src/filtered.dart' hide value;"),
        ("lib/src/intermediate.dart", "export '../api.dart';\nexport 'leaf.dart';"),
        ("lib/src/leaf.dart", "String value() => 'upstream';"),
        ("lib/src/filtered.dart", "String value() => 'hidden';"),
    ])
}

#[test]
fn dart_export_filters_compose_through_library_cycles() -> Result<(), String> {
    load_and_check("dart_export_filters", &[
        ("osprey.toml", r#"[project]
name = "combinators"
source_roots = ["lib"]
entry = "lib/main.dart"
dart_sources = ["lib/api.dart", "lib/nested.dart", "lib/leaf.dart"]
[modules]
allow_wildcard_imports = true
"#),
        ("lib/main.dart", "import 'api.dart';\nvoid main() { print(value()); }"),
        ("lib/api.dart", "export 'nested.dart' show value, other hide other;"),
        ("lib/nested.dart", "export 'leaf.dart';\nexport 'api.dart';"),
        ("lib/leaf.dart", "String value() => 'visible';\nString other() => 'hidden';"),
    ])
}

#[test]
fn dart_import_show_selects_direct_and_reexported_declarations() -> Result<(), String> {
    load_and_check("dart_import_show", &[
        ("osprey.toml", r#"[project]
name = "named_barrels"
source_roots = ["lib"]
entry = "lib/main.dart"
dart_sources = ["lib/api.dart", "lib/leaf.dart"]
[modules]
allow_wildcard_imports = true
"#),
        ("lib/main.dart", "import 'api.dart' show own, active;\nvoid main() { print(own() + active()); }"),
        ("lib/api.dart", "export 'leaf.dart' hide hidden;\nString own() => 'own:';"),
        ("lib/leaf.dart", "String active() => 'active';\nString omitted() => 'omitted';\nString hidden() => 'hidden';"),
    ])
}

#[test]
fn dart_package_config_maps_cross_package_exports_and_relative_imports() -> Result<(), String> {
    load_and_check(
        "dart_package_config",
        &[
            (
                "osprey.toml",
                r#"[project]
name = "workspace"
source_roots = ["lib", "vendor"]
entry = "lib/main.dart"
dart_sources = ["vendor/outer/lib/api.dart", "vendor/core lib/sources/start.dart", "vendor/core lib/sources/src/leaf.dart"]
[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                ".dart_tool/package_config.json",
                r#"{
  "configVersion": 2,
  "packages": [
    {"name": "app", "rootUri": "../", "packageUri": "lib/"},
    {"name": "outer", "rootUri": "../vendor/outer", "packageUri": "lib"},
    {"name": "core", "rootUri": "../vendor/core%20lib", "packageUri": "sources"}
  ]
}"#,
            ),
            (
                "lib/main.dart",
                "import 'package:outer/api.dart' show exposed;\nvoid main() { print(exposed()); }",
            ),
            (
                "vendor/outer/lib/api.dart",
                "export 'package:core/start.dart' show exposed;",
            ),
            (
                "vendor/core lib/sources/start.dart",
                "import 'src/leaf.dart';\nString exposed() => value();",
            ),
            (
                "vendor/core lib/sources/src/leaf.dart",
                "String value() => 'pinned source';",
            ),
        ],
    )
}
