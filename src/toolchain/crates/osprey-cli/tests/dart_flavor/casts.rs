use super::effect_execution::{assert_run, execute_path};

const FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_casts"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/finish.dart", "lib/styles.dart"]
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/finish.dart",
        r"
abstract class Finish {
  Finish();
}
class Holder {
  final Finish? finish;
  Holder(this.finish);
}
abstract class Measure<T> {
  final T value;
  Measure(this.value);
}
",
    ),
    (
        "lib/styles.dart",
        r"
import 'finish.dart';
class Matte extends Finish {
  Matte();
}
class Gloss extends Finish {
  Gloss();
}
class Exact extends Measure<double> {
  Exact(super.value);
}
class Wide extends Measure<num> {
  Wide(super.value);
}
",
    ),
    (
        "lib/main.dart",
        r"
import 'finish.dart';
import 'styles.dart';

Matte check(Finish finish) => finish as Matte;
Holder observe(Holder holder) {
  print('receiver');
  return holder;
}
void main() {
  final Finish first = Matte();
  print(check(first).runtimeType);
  final Holder holder = Holder(Matte());
  final second = (observe(holder) as Holder).finish! as Matte;
  print(second.runtimeType);
  final Measure<num> measure = Exact(2.5);
  final narrowed = measure as Measure<double>;
  print('${narrowed.runtimeType} ${narrowed.value}');
  final Measure<num> wide = Wide(3.0);
  print(wide.runtimeType);
  final Holder other = Holder(Gloss());
  final wrong = other.finish! as Matte;
  print(wrong.runtimeType);
  print('unreachable');
}
",
    ),
];

/// [FLAVOR-DART-CHECKED-CAST]
#[test]
fn dart_cast_checks_the_actual_class_after_a_nullable_field_read(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_cast_{}", std::process::id()));
    std::fs::create_dir_all(root.join("lib"))?;
    for (path, source) in FILES {
        std::fs::write(root.join(path), source)?;
    }
    let runs = ["gc", "arc"].map(|memory| (memory, execute_path(&root, memory)));
    std::fs::remove_dir_all(root)?;
    for (memory, run) in runs {
        assert_run(
            &run?,
            "Matte\nreceiver\nMatte\nExact 2.5\nWide\nUnhandled exception:\ntype 'Gloss' is not a subtype of type 'Matte' in type cast\n",
            memory,
            memory,
        );
    }
    Ok(())
}
