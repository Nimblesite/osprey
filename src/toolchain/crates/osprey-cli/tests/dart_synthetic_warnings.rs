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

const PRIVATE_STORE_MANIFEST: &str = "[project]
name = \"p701\"
entry = \"lib/main.dart\"
source_roots = [\".\", \"lib\", \"pkg/lib\"]
dart_sources = [\"lib/main.dart\", \"pkg/lib/pkg.dart\", \"pkg/lib/src/base.dart\", \"pkg/lib/src/a.dart\"]
[modules]
allow_wildcard_imports = true
";

const PRIVATE_STORE_PKG_CONFIG: &str = "{
  \"configVersion\": 2,
  \"packages\": [
    {\"name\": \"app\", \"rootUri\": \"../\", \"packageUri\": \"lib/\"},
    {\"name\": \"pkg\", \"rootUri\": \"../pkg\", \"packageUri\": \"lib/\"}
  ]
}
";

const PRIVATE_STORE_BASE: &str = "abstract class Node {
  int step(int delta);
}
";

const PRIVATE_STORE_LIB_A: &str = "import 'base.dart';

class _Handler {
  _Handler({required int seed}) : _seed = seed;
  final int _seed;
  final List<int> _history = <int>[];
  int run() {
    _history.add(_seed);
    return _history.length;
  }
}

class _CounterNode extends Node {
  int _total = 0;
  @override
  int step(int delta) {
    _total = _total + delta;
    return _total;
  }
}

class _Metrics {
  static int calls = 0;
  static int bump() => _Metrics.calls = _Metrics.calls + 1;
}

int _secret_run() => 99;

class Parser {
  Parser({required int seed}) : _handler = _Handler(seed: seed), _node = _CounterNode();
  final _Handler _handler;
  final Node _node;
  int parse() => _handler.run();
  int advance(int delta) => _node.step(delta);
  int metric() => _Metrics.bump();
  int hidden() => _secret_run();
}
";

const PRIVATE_STORE_MAIN: &str = "import 'package:pkg/pkg.dart';

void main() {
  final p = Parser(seed: 7);
  final a = p.parse();
  final b = p.parse();
  final c = p.advance(3);
  final d = p.advance(4);
  final m1 = p.metric();
  final m2 = p.metric();
  print('$a:$b:$c:$d:$m1:$m2:${p.hidden()}');
}
";

fn write_private_store_project(root: &Path, main_src: &str) -> std::io::Result<()> {
    for sub in [".dart_tool", "lib", "pkg/lib/src"] {
        std::fs::create_dir_all(root.join(sub))?;
    }
    std::fs::write(root.join("osprey.toml"), PRIVATE_STORE_MANIFEST)?;
    std::fs::write(
        root.join(".dart_tool/package_config.json"),
        PRIVATE_STORE_PKG_CONFIG,
    )?;
    std::fs::write(root.join("pkg/lib/pkg.dart"), "export 'src/a.dart';\n")?;
    std::fs::write(root.join("pkg/lib/src/base.dart"), PRIVATE_STORE_BASE)?;
    std::fs::write(root.join("pkg/lib/src/a.dart"), PRIVATE_STORE_LIB_A)?;
    std::fs::write(root.join("lib/main.dart"), main_src)?;
    Ok(())
}

fn run_project(dir: &Path, memory: &str) -> std::io::Result<std::process::Output> {
    Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(dir)
        .args(["--run", "--quiet", &format!("--memory={memory}")])
        .env("OSPREY_ARC_DEBUG", "1")
        .output()
}

fn check_dir(dir: &Path) -> std::io::Result<(bool, String)> {
    let out = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(dir)
        .arg("--check")
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stderr).into_owned() + &String::from_utf8_lossy(&out.stdout);
    Ok((out.status.success(), text))
}

fn assert_private_store_runs(dir: &Path) -> std::io::Result<()> {
    for memory in ["gc", "arc"] {
        let out = run_project(dir, memory)?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "#701 {memory} run failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert_eq!(stdout.trim(), "1:2:3:7:1:2:99", "#701 {memory} mismatch");
        if memory == "arc" {
            assert!(
                stderr.contains("0 live objects"),
                "#701 ARC leaked:\n{stderr}"
            );
        }
    }
    Ok(())
}

/// #701 regression: private Dart classes in another library export their
/// compiler-synthesized entry runners (`*_Store_run`, `*_Cells_Store_run`,
/// `*_Cell_run`) so `main()` installs them cleanly under GC and ARC, while
/// user-written private declarations (including `*_run`) stay private.
#[test]
fn dart_private_class_store_runners_export_across_libraries_under_gc_and_arc(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_p701_{}", std::process::id()));
    drop(std::fs::remove_dir_all(&root));

    let ok_dir = root.join("ok");
    write_private_store_project(&ok_dir, PRIVATE_STORE_MAIN)?;
    let (ok, text) = check_dir(&ok_dir)?;
    assert!(ok, "#701 project check failed:\n{text}");
    for forbidden in [
        "private imported member",
        "_Store_run",
        "_Cell_run",
        "dartInitializer",
    ] {
        assert!(!text.contains(forbidden), "`{forbidden}` leaked:\n{text}");
    }
    assert_private_store_runs(&ok_dir)?;

    let bad_dir = root.join("bad_private");
    let bad_main = "import 'package:pkg/src/a.dart';\nvoid main() { print(_secret_run()); }\n";
    write_private_store_project(&bad_dir, bad_main)?;
    let (bad_ok, bad_text) = check_dir(&bad_dir)?;
    assert!(
        !bad_ok,
        "user-written private function `_secret_run` must remain private:\n{bad_text}"
    );

    std::fs::remove_dir_all(&root)?;
    Ok(())
}

const STATIC_AND_TOP_SETTERS_SOURCE: &str = r"// osprey: flavor=dart
class Config {
  static int _level = 0;

  static void put(int x) {
    _level = x;
  }

  static int bump(int delta) {
    _level += delta;
    final prev = _level++;
    return prev;
  }

  static int shadow(int _level) {
    _level = 99;
    return _level;
  }

  static int read() {
    return _level;
  }

  static int get level => _level;

  static set level(int x) {
    _level = x;
  }

  static void setViaOwnSetter(int x) {
    level = x;
  }
}

class _TopBox {
  static int _v = 0;
}

int get top => _TopBox._v;

void set top(int x) {
  _TopBox._v = x;
}

void main() {
  Config.put(3);
  final a = Config.read();
  final prev = Config.bump(2);
  final afterBump = Config.read();
  final shadowed = Config.shadow(7);
  final afterShadow = Config.read();
  Config._level = 8;
  final afterQual = Config.read();
  Config.level = 11;
  Config.level += 4;
  final fromExpr = (Config.level = 18);
  Config.setViaOwnSetter(20);
  top = 30;
  top += 5;
  final topExpr = (top = 42);
  print('$a:$prev:$afterBump:$shadowed:$afterShadow:$afterQual:$fromExpr:${Config.level}:$topExpr:$top');
}
";

/// #702 regression: unqualified static field writes/reads, statement-context
/// static writes, static setters, and top-level setters work under GC and ARC
/// without shadowing locals or triggering false warnings.
#[test]
fn dart_unqualified_static_writes_static_setters_and_top_level_setters_gc_and_arc(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("osprey_dart_p702_{}", std::process::id()));
    drop(std::fs::remove_dir_all(&root));
    std::fs::create_dir_all(&root)?;
    let file = root.join("main.dart");
    std::fs::write(&file, STATIC_AND_TOP_SETTERS_SOURCE)?;

    let check = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(&file)
        .arg("--check")
        .output()?;
    let check_text = String::from_utf8_lossy(&check.stderr).into_owned()
        + &String::from_utf8_lossy(&check.stdout);
    assert!(check.status.success(), "#702 check failed:\n{check_text}");
    assert!(
        !check_text.contains("This statement computes a value")
            && !check_text.contains("is never used"),
        "#702 unexpected warning on static/setter writes:\n{check_text}"
    );

    for memory in ["gc", "arc"] {
        let out = Command::new(env!("CARGO_BIN_EXE_osprey"))
            .arg(&file)
            .args(["--run", "--quiet", &format!("--memory={memory}")])
            .env("OSPREY_ARC_DEBUG", "1")
            .output()?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "#702 {memory} run failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert_eq!(
            stdout.trim(),
            "3:5:6:99:6:8:18:20:42:42",
            "#702 {memory} output mismatch"
        );
        if memory == "arc" {
            assert!(
                stderr.contains("0 live objects"),
                "#702 ARC leaked:\n{stderr}"
            );
        }
    }

    std::fs::remove_dir_all(&root)?;
    Ok(())
}
