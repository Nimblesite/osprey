use super::effect_execution::{assert_run, execute_path};

const FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_super_calls"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/base.dart", "lib/mid.dart", "lib/leaf.dart"]
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/base.dart",
        r"
abstract class Base {
  int count();
  int twice() => count() * 2;
  int thrice() => this.count() * 3;
  String describe() => 'base';
  String label(String prefix, {String suffix = '!'}) => prefix + describe() + suffix;
}
",
    ),
    (
        "lib/mid.dart",
        r"
import 'base.dart';
class Mid extends Base {
  @override
  int count() => 1;
  @override
  String describe() => 'mid<' + super.describe() + '>';
}
",
    ),
    (
        "lib/leaf.dart",
        r"
import 'base.dart';
import 'mid.dart';
class Leaf extends Mid {
  @override
  int count() => super.count() + 10;
  @override
  String describe() => 'leaf<' + super.describe() + '>';
  @override
  String label(String prefix, {String suffix = '!'}) =>
      super.label('[' + prefix, suffix: suffix + ']');
}
",
    ),
    (
        "lib/main.dart",
        r"
import 'base.dart';
import 'mid.dart';
import 'leaf.dart';

void main() {
  final Base leaf = Leaf();
  final Base mid = Mid();
  print('${leaf.count()} ${leaf.twice()} ${leaf.thrice()} ${mid.twice()} ${leaf.describe()} ${mid.describe()}');
  print('${leaf.label('a')} ${leaf.label('b', suffix: '#')} ${mid.label('c')}');
  const int max = 9223372036854775807;
  print('${max + 1} ${max * 2} ${-max - 2}');
  final double nan = 0 / 0;
  print('${1 / 0 > 1e308} ${-1 / 0 < -1e308} ${nan == nan}');
}
",
    ),
];

/// [FLAVOR-DART-SUBCLASS] [FLAVOR-DART-ARITH]
#[test]
fn dart_super_and_self_calls_dispatch_like_dart_and_int_arithmetic_wraps(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_super_{}", std::process::id()));
    std::fs::create_dir_all(root.join("lib"))?;
    for (path, source) in FILES {
        std::fs::write(root.join(path), source)?;
    }
    let runs = ["gc", "arc"].map(|memory| (memory, execute_path(&root, memory)));
    std::fs::remove_dir_all(root)?;
    for (memory, run) in runs {
        assert_run(
            &run?,
            "11 22 33 2 leaf<mid<base>> mid<base>\n[aleaf<mid<base>>!] [bleaf<mid<base>>#] cmid<base>!\n-9223372036854775808 -2 9223372036854775807\ntrue true false\n",
            memory,
            memory,
        );
    }
    Ok(())
}
