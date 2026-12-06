use super::effect_execution::{assert_run, execute_path};

const FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_fresh_cascade"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/shape.dart", "lib/square.dart"]
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/shape.dart",
        r"
abstract class Shape {
  Shape({this.tolerance = 1});
  int tolerance;
  int area();
}
",
    ),
    (
        "lib/square.dart",
        r"
import 'shape.dart';
class Square extends Shape {
  Square(this.side, {super.tolerance});
  final int side;
  @override
  int area() => side * side + tolerance;
}
",
    ),
    (
        "lib/main.dart",
        r"
import 'shape.dart';
import 'square.dart';

const int extra = 7;

void main() {
  final square = Square(3)..tolerance = 5;
  final Shape plain = Square(2);
  print('${square.area()} ${plain.area()} ${(Square(4)..tolerance = extra).area()}');
}
",
    ),
];

/// [FLAVOR-DART-CASCADE-ASSIGN]: a cascade field write on a just-constructed
/// object passes the constructor's initializing formal.
#[test]
fn cascade_field_writes_on_a_fresh_object_set_its_initializing_formal(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_fresh_{}", std::process::id()));
    std::fs::create_dir_all(root.join("lib"))?;
    for (path, source) in FILES {
        std::fs::write(root.join(path), source)?;
    }
    let runs = ["gc", "arc"].map(|memory| (memory, execute_path(&root, memory)));
    std::fs::remove_dir_all(root)?;
    for (memory, run) in runs {
        assert_run(&run?, "14 5 23\n", memory, memory);
    }
    Ok(())
}
