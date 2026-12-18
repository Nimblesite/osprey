//! Remaining #687 regressions: Dart lowering's compiler-synthesized signatures
//! (`void main()` / `__dartMain`, widget `*_new`, `State` `*_snapshot`/
//! `*_restore`/`*_widget`/`*_empty`, `Listenable` `*_new`, untyped Dart
//! lambdas receiving expected callback parameter types, and named/redirecting
//! constructors) must never emit `redundant-annotation`, while a user-written
//! redundant type annotation in the same Dart file still warns.
//! Implements [TYPE-WARNINGS-BUNDLED].

use std::path::Path;
use std::process::Command;

const MANIFEST: &str = "[project]
name = \"flutter_synth\"
source_roots = [\"lib\", \"test\"]
dart_sources = [\"lib/base.dart\", \"test/main.dart\"]
entry = \"test/main.dart\"
[modules]
allow_wildcard_imports = true
";

const BASE: &str = "abstract class Animal {
  final String name;
  const Animal(this.name);
  String speak(String greeting);
}

abstract class Listenable {
  void addListener(void Function() listener);
}

class ChangeNotifier implements Listenable {
  @override
  void addListener(void Function() _listener) {}
  void notifyListeners() {}
}

typedef DrawFn = int Function(int x, int y, int w, int h, int c, int d);

int runDraw(DrawFn draw) => draw(1, 2, 3, 4, 5, 6);
";

const CLEAN_MAIN: &str = "import 'package:flutter_synth/base.dart';

class Dog extends Animal {
  final String breed;
  const Dog(super.name, this.breed);
  @override
  speak(String greeting) => '$greeting $name ($breed)';
}

class CounterApp {
  final String title;
  const CounterApp(this.title);
}

class TapCounterState extends State<CounterApp> {
  int count = 0;

  increment() {
    setState(() {
      count = count + 1;
    });
  }

  label() => '${widget.title}:$count';
}

class Model extends ChangeNotifier {
  int value = 0;
  bump() {
    value = value + 1;
    notifyListeners();
  }
}

class Tag {
  final int code;
  const Tag(this.code);
  const Tag.from(this.code);
}

void main() {
  final dog = Dog('Rex', 'Kelpie');
  final app = CounterApp('hi');
  final sum = runDraw((x, y, w, h, c, d) => x + y + w + h + c + d);
  final tag = Tag.from(sum);
  if (tag.code == 0) {
    throw 'zero';
  }
  print(dog.speak('hey'));
  print(app.title);
  print(tag.code);
}
";

fn check_project(dir: &Path, main_src: &str) -> std::io::Result<(bool, String)> {
    std::fs::create_dir_all(dir.join("lib"))?;
    std::fs::create_dir_all(dir.join("test"))?;
    std::fs::write(dir.join("osprey.toml"), MANIFEST)?;
    std::fs::write(dir.join("lib/base.dart"), BASE)?;
    std::fs::write(dir.join("test/main.dart"), main_src)?;
    let out = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(dir)
        .args(["--check", "--warnings-as-errors"])
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stderr).into_owned() + &String::from_utf8_lossy(&out.stdout);
    Ok((out.status.success(), text))
}

fn check_single(path: &Path, source: &str) -> std::io::Result<(bool, String)> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, source)?;
    let out = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(path)
        .args(["--check", "--warnings-as-errors"])
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stderr).into_owned() + &String::from_utf8_lossy(&out.stdout);
    Ok((out.status.success(), text))
}

fn assert_clean(label: &str, ok: bool, text: &str) {
    assert!(
        ok && !text.contains("warning:") && !text.contains("error:"),
        "synthetic Dart warnings leaked in {label}:\n{text}"
    );
}

#[test]
fn dart_widget_state_untyped_lambda_and_void_main_emit_zero_synthetic_warnings(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_synth_687_{}", std::process::id()));
    drop(std::fs::remove_dir_all(&root));

    let (ok, text) = check_project(&root.join("clean"), CLEAN_MAIN)?;
    assert_clean("project", ok, &text);

    // Single-file `void main()` with `throw` (`__dartMain`) + untyped callback
    // passed to a typed field constructor must emit zero warnings.
    let single = "typedef PairFn = int Function(int a, int b);\nclass Runner { final PairFn f; const Runner(this.f); }\nvoid main() {\n  final r = Runner((a, b) => a + b);\n  final total = r.f(2, 3);\n  if (total == 0) { throw 'bad'; }\n  print(total);\n}\n";
    let (ok, text) = check_single(&root.join("single/main.dart"), single)?;
    assert_clean("single file", ok, &text);

    // Negative control: user-written redundant annotations on a lambda param
    // and local binding still warn without leaking synthetic names.
    let noisy = CLEAN_MAIN.replace(
        "final sum = runDraw((x, y, w, h, c, d) => x + y + w + h + c + d);",
        "final int sum = runDraw((int x, y, w, h, c, d) => x + y + w + h + c + d);",
    );
    let (ok, text) = check_project(&root.join("noisy"), &noisy)?;
    assert!(
        !ok && text.contains("on `sum`") && text.contains("on parameter `x`"),
        "expected warnings on user-written `sum` and `x`:\n{text}"
    );
    for forbidden in [
        "__dartMain",
        "Dog_new",
        "TapCounterState_snapshot",
        "TapCounterState_restore",
        "TapCounterState_widget",
        "TapCounterState_empty",
        "Model_snapshot",
        "Model_restore",
        "Tag_from",
        "on `y`",
    ] {
        assert!(!text.contains(forbidden), "`{forbidden}` leaked:\n{text}");
    }

    std::fs::remove_dir_all(&root)?;
    Ok(())
}
