use super::load_and_check;

/// [FLAVOR-DART-INDEX-OPERATORS]
#[test]
fn dart_index_operators_dispatch_through_the_declared_base() -> Result<(), String> {
    load_and_check(
        "dart_index_vtable",
        &[
            (
                "osprey.toml",
                r#"[project]
name = "indexed"
source_roots = ["lib"]
entry = "lib/main.dart"
dart_sources = ["lib/indexed.dart", "lib/entries.dart"]
[modules]
allow_wildcard_imports = true
"#,
            ),
            (
                "lib/indexed.dart",
                r"
abstract class Indexed {
  Indexed();
  int operator [](int index);
  void operator []=(int index, int value);
}
",
            ),
            (
                "lib/entries.dart",
                r"
import 'indexed.dart';
class Entries extends Indexed {
  Entries();
  int operator [](int index) => index;
  void operator []=(int index, int value) { print('write $index=$value'); }
}
",
            ),
            (
                "lib/main.dart",
                r"
import 'indexed.dart';
import 'entries.dart';
void main() {
  final Indexed source = Entries();
  final Indexed alias = source..[2] = 42;
  print(alias[2]);
}
",
            ),
        ],
    )
}
