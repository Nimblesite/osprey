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
  static const String labelPrefix = 'base';
  String describe() => labelPrefix;
  String label(String prefix, {String suffix = '!'}) => prefix + describe() + suffix;
}
",
    ),
    (
        "lib/mid.dart",
        r"
import 'base.dart';
class Mid extends Base {
  static const String labelPrefix = 'mid<';
  @override
  int count() => 1;
  @override
  String describe() => labelPrefix + super.describe() + '>';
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

const MIXIN_FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_mixin_super"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/animation.dart", "lib/eager.dart", "lib/local.dart", "lib/controller.dart"]
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/animation.dart",
        r"
abstract class Animation {
  String dispose() => 'animation';
  String status();
  String extra();
  String report() => status() + ':' + dispose();
}
",
    ),
    (
        "lib/eager.dart",
        r"
import 'animation.dart';
mixin Eager on Animation {
  @override
  String dispose() => 'eager>' + super.dispose();
  @override
  String status() => 'eager';
}
",
    ),
    (
        "lib/local.dart",
        r"
import 'animation.dart';
mixin Local on Animation {
  @override
  String dispose() => 'local>' + super.dispose();
  String listeners() => 'local listeners';
}
",
    ),
    (
        "lib/controller.dart",
        r"
import 'animation.dart';
import 'eager.dart';
import 'local.dart';
class Controller extends Animation with Eager, Local {
  @override
  String dispose() => 'controller>' + super.dispose();
  @override
  String extra() => listeners() + ' ' + this.status();
}
",
    ),
    (
        "lib/main.dart",
        r"
import 'animation.dart';
import 'controller.dart';

void main() {
  final Animation animation = Controller();
  print('${animation.dispose()} ${animation.status()} ${animation.report()} ${animation.extra()}');
}
",
    ),
];

/// [FLAVOR-DART-SUBCLASS]: `class C extends S with M1, M2` runs as the chain
/// S, M1, M2, C, so `super` in each body reaches the entry before it.
#[test]
fn dart_mixins_linearize_into_the_superclass_chain() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_mixin_{}", std::process::id()));
    std::fs::create_dir_all(root.join("lib"))?;
    for (path, source) in MIXIN_FILES {
        std::fs::write(root.join(path), source)?;
    }
    let runs = ["gc", "arc"].map(|memory| (memory, execute_path(&root, memory)));
    std::fs::remove_dir_all(root)?;
    let disposed = "controller>local>eager>animation";
    let expected = format!("{disposed} eager eager:{disposed} local listeners eager\n");
    for (memory, run) in runs {
        assert_run(&run?, &expected, memory, memory);
    }
    Ok(())
}
