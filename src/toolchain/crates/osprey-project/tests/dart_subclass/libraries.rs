use super::load_and_check;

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
    load_and_check(
        "dart_export_filters",
        &[
            (
                "osprey.toml",
                r#"[project]
name = "combinators"
source_roots = ["lib"]
entry = "lib/main.dart"
dart_sources = ["lib/api.dart", "lib/nested.dart", "lib/leaf.dart"]
[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                "lib/main.dart",
                "import 'api.dart';\nvoid main() { print(value()); }",
            ),
            (
                "lib/api.dart",
                "export 'nested.dart' show value, other hide other;",
            ),
            ("lib/nested.dart", "export 'leaf.dart';\nexport 'api.dart';"),
            (
                "lib/leaf.dart",
                "String value() => 'visible';\nString other() => 'hidden';",
            ),
        ],
    )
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
    let files = [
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
                "String value() => 'pinned source';\nbool unused(Object o) => o is Function;\nextension Lazy on List<int> {\n  Iterable<int> get doubled sync* {\n    for (final n in this) {\n      yield n * 2;\n    }\n  }\n}",
            ),
        ];
    load_and_check("dart_package_config", &files)?;
    reached_dependency_code_still_fails(files)
}

/// Dependency tree-shaking ([FLAVOR-DART-REACHABILITY]): the unsupported
/// `unused` passes above only because nothing reaches it; once the program
/// calls it, its diagnostic fails the program.
fn reached_dependency_code_still_fails<const N: usize>(
    mut files: [(&str, &str); N],
) -> Result<(), String> {
    let Some(start) = files
        .iter_mut()
        .find(|(path, _)| *path == "vendor/core lib/sources/start.dart")
    else {
        return Err("missing test start".to_owned());
    };
    *start = (
        "vendor/core lib/sources/start.dart",
        "import 'src/leaf.dart';\nString exposed() => unused(1) ? value() : value();",
    );
    let failure = load_and_check("dart_package_config_reached", &files)
        .err()
        .ok_or("expected the reached dependency function to fail")?;
    if !failure.contains("leaf.dart\"), line: Some(2)")
        || !failure.contains("FLAVOR-DART-RUNTIME-TYPE")
    {
        return Err(failure);
    }
    Ok(())
}

#[test]
fn dart_redirecting_factory_forwards_to_a_cross_library_subclass() -> Result<(), String> {
    load_and_check(
        "dart_redirecting_factory",
        &[
            (
                "osprey.toml",
                r#"[project]
name = "redirect"
source_roots = ["lib"]
entry = "lib/main.dart"
dart_sources = ["lib/base.dart", "lib/details.dart"]
[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                "lib/base.dart",
                r"
import 'details.dart';

abstract class Product {
  Product();
  factory Product.configured(int amount, {String label, int precision}) = Measured;
  String describe();
}
",
            ),
            (
                "lib/details.dart",
                r"
import 'base.dart';

class Measured extends Product {
  Measured(this.number, {this._label = 'default', this.precision = 1});
  final int number;
  final String _label;
  final int precision;
  String describe() => '${_label}=${number}:${precision}';
}
",
            ),
            (
                "lib/main.dart",
                r"
import 'base.dart';

void main() {
  print(Product.configured(3).describe());
  print(Product.configured(8, label: 'height', precision: 2).describe());
  print(Product.configured(13, precision: 3).describe());
}
",
            ),
        ],
    )
}

#[test]
fn dart_runtime_identity_resolves_vtable_ancestors_and_siblings() -> Result<(), String> {
    load_and_check(
        "dart_runtime_identity",
        &[
            (
                "osprey.toml",
                r#"[project]
name = "runtime_identity"
source_roots = ["lib"]
entry = "lib/main.dart"
dart_sources = ["lib/animal.dart", "lib/pets.dart"]
[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                "lib/animal.dart",
                "abstract class Animal { String sound(); }\nabstract class Pet {}",
            ),
            (
                "lib/pets.dart",
                r"
import 'animal.dart';
class Cat extends Animal implements Pet { String sound() => 'meow'; }
class Lynx extends Cat { String sound() => 'growl'; }
class Dog extends Animal { String sound() => 'woof'; }
",
            ),
            (
                "lib/main.dart",
                r"
import 'animal.dart';
import 'pets.dart';

String describe(Animal animal) =>
  '${animal.runtimeType}:${animal is Animal}:${animal is Cat}:${animal is Lynx}:${animal is! Dog}:${animal is Pet}:${animal.sound()}';

Animal sample() {
  print('evaluated once');
  return Lynx();
}

void main() {
  print(describe(Cat()));
  print(describe(Dog()));
  print(describe(Lynx()));
  print(sample() is Cat);
  final Animal lynx = Lynx();
  print(lynx.runtimeType == Lynx);
}
",
            ),
        ],
    )
}

#[test]
// [FLAVOR-DART-GENERIC-VTABLES]
fn dart_vtables_preserve_closed_type_arguments_across_libraries() -> Result<(), String> {
    load_and_check(
        "dart_generic_vtables",
        &[
            (
                "osprey.toml",
                r#"[project]
name = "generic_vtables"
source_roots = ["lib"]
entry = "lib/main.dart"
dart_sources = ["lib/source.dart", "lib/values.dart"]
[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                "lib/source.dart",
                r"
abstract class Source<T> {
  Source(this.raw);
  final T raw;
  T read() => raw;
}

abstract class Carrier<V> {}

abstract class Forwarded<U> extends Source<U> implements Carrier<List<U>> {
  Forwarded(super.raw);
}
",
            ),
            (
                "lib/values.dart",
                r"
import 'source.dart';

class Decimal extends Forwarded<double> {
  Decimal(super.raw);
}

class Measure extends Forwarded<num> {
  Measure(super.raw);
}

class Word extends Forwarded<String> {
  Word(super.raw);
}
",
            ),
            (
                "lib/main.dart",
                r"
import 'source.dart';
import 'values.dart';

double readNumber(Source<double> source) => source.read();
String readWord(Source<String> source) => source.read();

String numericType(Source<num> source) =>
  '${source.runtimeType}:${source is Source<double>}:${source is Source<num>}:${source is Carrier<List<double>>}';
String wordType(Source<String> source) =>
  '${source.runtimeType}:${source is Source<String?>}:${source is! Source<double>}:${source is Carrier<List<num>>}';

void main() {
  print(readNumber(Decimal(2.5)));
  print(readWord(Word('value')));
  print(numericType(Decimal(2.5)));
  print(numericType(Measure(2.5)));
  print(wordType(Word('value')));
}
",
            ),
        ],
    )
}

/// [FLAVOR-DART-GENERIC-VTABLES]
#[test]
fn dart_generic_concrete_subclass_retains_constructor_and_receiver_types() -> Result<(), String> {
    let files = [
        (
            "osprey.toml",
            r#"[project]
name = "generic_subclass"
source_roots = ["lib"]
entry = "lib/main.dart"
dart_sources = ["lib/reader.dart", "lib/wrapped.dart"]
[modules]
allow_wildcard_imports = true
"#,
        ),
        (
            "lib/reader.dart",
            r"
import 'wrapped.dart';

abstract class Reader<T> {
  const Reader({required this.raw});
  const factory Reader.create({required T raw, String label}) = Reified<T>;
  final T raw;
  T read();
  String describe() => 'reader';
  bool acceptsDouble() => this is Reader<double>;
  bool rejectsText() => this is! Reader<String>;
  bool acceptsNumber() => this is Reader<num>;
}
",
        ),
        (
            "lib/wrapped.dart",
            r"
import 'reader.dart';

class Wrapped<U> extends Reader<U> {
  Wrapped({required super.raw});
  factory Wrapped.copy({required U raw}) = Wrapped<U>;
  U read() => raw;
  bool acceptsDouble() => false;
  bool rejectsText() => false;
  bool acceptsNumber() => false;
}

class Decimal extends Reader<double> {
  Decimal({required super.raw});
  double read() => raw;
}

class TextReader extends Reader<String> {
  TextReader({required super.raw});
  String read() => raw;
}

class Reified<U> extends Reader<U> {
  final String label;
  const Reified({required super.raw, this.label = 'default'});
  U read() => raw;
  String describe() => label;
}
",
        ),
        (
            "lib/main.dart",
            r"
import 'reader.dart';
import 'wrapped.dart';

int readInt(Reader<int> value) => value.read();
String readText(Reader<String> value) => value.read();
String observeFactoryArg(String value) {
  print(value);
  return value;
}

void main() {
  final Wrapped<int> number = Wrapped<int>(raw: 42);
  final Wrapped<String> text = Wrapped<String>(raw: 'reified');
  print(readInt(number));
  print(readText(text));
  print(readInt(Wrapped(raw: 7)));
  print(readInt(Wrapped<int>.copy(raw: 9)));
  final Reader<double> decimal = Decimal(raw: 2.5);
  final Reader<String> word = TextReader(raw: 'word');
  print('${decimal.acceptsDouble()} ${decimal.rejectsText()} ${decimal.acceptsNumber()}');
  print('${word.acceptsDouble()} ${word.rejectsText()} ${word.acceptsNumber()}');
  final Reified<double> genericDecimal = Reified<double>(raw: 3.5);
  final Reified<int> genericInteger = Reified(raw: 8);
  final Reified<String> genericText = Reified<String>(raw: 'text');
  print('${genericDecimal.acceptsDouble()} ${genericDecimal.rejectsText()} ${genericDecimal.acceptsNumber()}');
  print('${genericInteger.acceptsDouble()} ${genericInteger.rejectsText()} ${genericInteger.acceptsNumber()}');
  print('${genericText.acceptsDouble()} ${genericText.rejectsText()} ${genericText.acceptsNumber()}');
  final Reader<double> factoryDecimal = const Reader<double>.create(raw: 4.5);
  final Reader<String> factoryText = Reader.create(
    label: observeFactoryArg('label'),
    raw: observeFactoryArg('raw'),
  );
  print('${factoryDecimal.acceptsDouble()} ${factoryDecimal.rejectsText()} ${factoryDecimal.acceptsNumber()}');
  print('${factoryText.acceptsDouble()} ${factoryText.rejectsText()} ${factoryText.acceptsNumber()}');
  print('${factoryDecimal.describe()}:${factoryText.describe()}');
  print('${decimal is Decimal} ${word is Decimal} ${word is! TextReader} ${number is Wrapped<int>}');
}
",
        ),
    ];
    load_and_check("dart_generic_subclass", &files)?;
    generic_runtime_type_is_refused(files)
}

/// A family with a generic concrete class keeps its tag for `is`, but
/// `runtimeType` would drop the type arguments ([FLAVOR-DART-RUNTIME-TYPE]).
fn generic_runtime_type_is_refused<const N: usize>(
    mut files: [(&str, &str); N],
) -> Result<(), String> {
    let Some(main) = files.iter_mut().find(|(path, _)| *path == "lib/main.dart") else {
        return Err("missing test main".to_owned());
    };
    *main = (
        "lib/main.dart",
        "import 'reader.dart';\nimport 'wrapped.dart';\nvoid main() {\n  final Reader<double> decimal = Decimal(raw: 2.5);\n  print(decimal.runtimeType);\n}",
    );
    let failure = load_and_check("dart_generic_runtime_type", &files)
        .err()
        .ok_or("expected `runtimeType` of a generic family to be refused")?;
    if !failure.contains("line: Some(5)")
        || !failure.contains("`runtimeType` of a value whose class may be generic")
    {
        return Err(failure);
    }
    Ok(())
}

/// [FLAVOR-DART-CONSTRUCTOR-INITIALIZERS]
#[test]
fn dart_constructor_initializers_feed_a_cross_library_vtable() -> Result<(), String> {
    load_and_check(
        "dart_vtable_initializers",
        &[
            (
                "osprey.toml",
                r#"[project]
name = "vtable_initializers"
source_roots = ["lib"]
entry = "lib/main.dart"
dart_sources = ["lib/base.dart", "lib/item.dart"]
[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                "lib/base.dart",
                r"
abstract class Base {
  const Base();
  String describe();
}
",
            ),
            (
                "lib/item.dart",
                r"
import 'base.dart';

class Item extends Base {
  final String value;
  final String suffix;
  Item(String name, this.suffix) : value = '${name}!';
  String describe() => '${value}${suffix}';
}
",
            ),
            (
                "lib/main.dart",
                r"
import 'base.dart';
import 'item.dart';

String makeItem(Base Function(String, String) create) =>
    create('constructor', 'ok').describe();

void main() { print(makeItem(Item.new)); }
",
            ),
        ],
    )
}

#[test]
fn dart_test_file_outside_lib_resolves_package_imports() -> Result<(), String> {
    load_and_check(
        "dart_test_outside_lib",
        &[
            (
                "osprey.toml",
                r#"[project]
name = "bookstore"
source_roots = ["."]
entry = "test/library_test.dart"
dart_sources = ["lib/src/data/book.dart", "test/library_test.dart"]
[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                ".dart_tool/package_config.json",
                r#"{
  "configVersion": 2,
  "packages": [
    {"name": "bookstore", "rootUri": "../", "packageUri": "lib/"}
  ]
}"#,
            ),
            (
                "lib/src/data/book.dart",
                "String bookTitle() => 'Left Hand of Darkness';",
            ),
            (
                "test/library_test.dart",
                "import 'package:bookstore/src/data/book.dart';\nvoid main() { print(bookTitle()); }",
            ),
        ],
    )
}

#[test]
fn dart_runtime_top_level_final_and_getter_work_across_libraries() -> Result<(), String> {
    load_and_check(
        "dart_runtime_top_var",
        &[
            (
                "osprey.toml",
                r#"[project]
name = "catalog"
source_roots = ["."]
entry = "lib/main.dart"
dart_sources = ["lib/store.dart", "lib/main.dart"]
[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                "lib/store.dart",
                r"
class Store {
  final String label;
  Store(this.label);
  String describe() => label;
}
Store makeStore(String name) => Store(name);
final defaultStore = makeStore('books');
String get storeSummary => defaultStore.describe();
",
            ),
            (
                "lib/main.dart",
                r"
import 'store.dart';
void main() {
  print(defaultStore.describe());
  print(storeSummary);
}
",
            ),
        ],
    )
}

#[test]
fn dart_implicit_default_constructor_initializes_declared_field_defaults() -> Result<(), String> {
    load_and_check(
        "dart_implicit_default_ctor",
        &[
            (
                "osprey.toml",
                r#"[project]
name = "bag"
source_roots = ["."]
entry = "lib/main.dart"
dart_sources = ["lib/bag.dart", "lib/main.dart"]
[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                "lib/bag.dart",
                r"
class Bag {
  final List<int> items = [];
  final String label = 'empty';
}
",
            ),
            (
                "lib/main.dart",
                r"
import 'bag.dart';
void main() {
  final bag = Bag();
  print(bag.label);
}
",
            ),
        ],
    )
}

#[test]
fn dart_list_iterable_properties_methods_and_int_parse_typecheck() -> Result<(), String> {
    load_and_check(
        "dart_list_stdlib",
        &[
            (
                "osprey.toml",
                r#"[project]
name = "list_stdlib"
source_roots = ["."]
entry = "lib/main.dart"
dart_sources = ["lib/main.dart"]
[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                "lib/main.dart",
                r"
class Shelf {
  final List<String> titles;
  Shelf(this.titles);
}

void main() {
  final shelves = <Shelf>[Shelf(<String>['Left Hand', 'Lathe'])];
  final firstShelf = shelves.first;
  final count = firstShelf.titles.length;
  final matched = firstShelf.titles.firstWhere(
    (t) => t == 'Lathe',
    orElse: () => 'missing',
  );
  final filtered = [...firstShelf.titles.where((t) => t != 'Lathe')];
  final idx = int.parse('1');
  print('$count $matched ${filtered.first} ${firstShelf.titles[idx]} ${shelves.isEmpty} ${shelves.isNotEmpty}');
}
",
            ),
        ],
    )
}
