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

const THIS_CAST_AND_IS_FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_this_cast_and_is"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/anim.dart", "lib/ctrl.dart"]
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/anim.dart",
        r"
abstract class Anim<T> {
  final T value;
  Anim(this.value);
  Anim<double> asDouble() {
    assert(this is Anim<double>);
    return this as Anim<double>;
  }
}
",
    ),
    (
        "lib/ctrl.dart",
        r"
import 'anim.dart';
class DoubleCtrl extends Anim<double> {
  DoubleCtrl(super.value);
}
",
    ),
    (
        "lib/main.dart",
        r"
import 'anim.dart';
import 'ctrl.dart';

String checkNullable(double? value, String? label) {
  final a = value is double;
  final b = value is! double;
  final c = value is Null;
  final d = label is String;
  final e = label is! String;
  return '$a $b $c $d $e ${label is dynamic} ${value is! dynamic}';
}

String? observed(String trace, String? value) {
  print(trace);
  return value;
}

void main() {
  final ctrl = DoubleCtrl(4.5);
  final driven = ctrl.asDouble();
  print('${driven.runtimeType} ${driven.value}');
  print(checkNullable(1.5, 'ok'));
  print(checkNullable(null, null));
  print((observed('absent operand', null) as String?) is dynamic);
  print((observed('present operand', 'ok') as String?) is! dynamic);
  final double d = 2.0;
  final int n = 7;
  print('${d is double} ${d is num} ${d is String} ${n is int} ${n is num} ${n is double} ${n is! String}');
}
",
    ),
];

/// [FLAVOR-DART-CHECKED-CAST] [FLAVOR-DART-RUNTIME-TYPE]
#[test]
fn dart_this_vtable_cast_and_nullable_scalar_is_tests() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_this_cast_{}", std::process::id()));
    std::fs::create_dir_all(root.join("lib"))?;
    for (path, source) in THIS_CAST_AND_IS_FILES {
        std::fs::write(root.join(path), source)?;
    }
    let runs = ["gc", "arc"].map(|memory| (memory, execute_path(&root, memory)));
    std::fs::remove_dir_all(root)?;
    for (memory, run) in runs {
        assert_run(
            &run?,
            "DoubleCtrl 4.5\ntrue false false true false true false\nfalse true true false true true false\nabsent operand\ntrue\npresent operand\nfalse\ntrue true false true true false true\n",
            memory,
            memory,
        );
    }
    Ok(())
}
