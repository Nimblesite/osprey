//! E2E regression tests for Dart property setter assignments (#678):
//! - `set prop(T v)` and `void set prop(T v)` dispatched through an instance field (`_tabController.index = ...`)
//! - Strict Dart left-to-right evaluation order (receiver evaluated once before value)
//! - Expression-context setter assignment (`final x = (c.index = 42);`)
//! - Compound setter assignment (`c.index += 3;`)
//! - Negative control: assigning to a `final` field on a class without a setter produces
//!   a clear class/field diagnostic even when another class declares `set index`.

#[path = "common/repo_root.rs"]
mod repo_root;

use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

type Checked<T = ()> = Result<T, Box<dyn Error>>;

fn temp_dir(name: &str) -> Checked<PathBuf> {
    let dir = repo_root::repo_root().join(format!(
        "target/dart-setter-tests/{}-{name}",
        std::process::id()
    ));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn run_dart(source: &str, name: &str, memory: &str) -> Checked<Output> {
    let dir = temp_dir(&format!("{name}-{memory}"))?;
    let file = dir.join("main.dart");
    fs::write(&file, source)?;
    let out = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .current_dir(repo_root::repo_root())
        .arg(&file)
        .args(["--run", "--quiet", &format!("--memory={memory}")])
        .env("OSPREY_ARC_DEBUG", "1")
        .output()?;
    drop(fs::remove_dir_all(&dir));
    Ok(out)
}

fn check_dart(source: &str, name: &str) -> Checked<Output> {
    let dir = temp_dir(&format!("{name}-check"))?;
    let file = dir.join("main.dart");
    fs::write(&file, source)?;
    let out = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .current_dir(repo_root::repo_root())
        .arg(&file)
        .arg("--check")
        .output()?;
    drop(fs::remove_dir_all(&dir));
    Ok(out)
}

#[test]
fn dart_property_setter_through_field_and_eval_order_work_under_gc_and_arc() -> Checked {
    let source = r"// osprey: flavor=dart
class ChangeNotifier {
  const ChangeNotifier();
  void notifyListeners() {}
}

class TabController extends ChangeNotifier {
  int _index;
  int _notifications = 0;
  String _tag = 'init';
  final int length;

  TabController({int initialIndex = 0, required this.length}) : _index = initialIndex;

  int get index => _index;
  set index(int value) {
    _index = value;
    _notifications = _notifications + 1;
    notifyListeners();
  }

  String get tag => _tag;
  void set tag(String value) {
    _tag = value;
  }

  int get notifications => _notifications;
}

class BooksHolder {
  final TabController _tabController;
  int _pickCount = 0;
  String _trace = '';

  BooksHolder(this._tabController);

  void selectTab(int selectedIndex) {
    _tabController.index = selectedIndex;
  }

  void bumpTab(int delta) {
    _tabController.index += delta;
  }

  TabController pickController() {
    _pickCount = _pickCount + 1;
    _trace = '${_trace}R';
    return _tabController;
  }

  int computeValue(int v) {
    _trace = '${_trace}V';
    return v;
  }

  void assignWithOrder(int v) {
    pickController().index = computeValue(v);
  }

  int assignAsExpr(int v) {
    final result = (_tabController.index = v);
    return result;
  }

  void setTag(String next) {
    _tabController.tag = next;
  }

  String summary() =>
      '${_tabController.index}:${_tabController.notifications}:${_tabController.tag}:$_pickCount:$_trace';
}

void main() {
  final tc = TabController(length: 3, initialIndex: 0);
  final holder = BooksHolder(tc);
  holder.selectTab(2);
  holder.bumpTab(3);
  holder.assignWithOrder(7);
  final echoed = holder.assignAsExpr(9);
  holder.setTag('books');
  print('$echoed:${holder.summary()}');
}
";

    for memory in ["gc", "arc"] {
        let out = run_dart(source, "setter", memory)?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "{memory} failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert_eq!(
            stdout.trim(),
            "9:9:4:books:1:RV",
            "{memory} output mismatch"
        );
        if memory == "arc" {
            assert!(
                stderr.contains("0 live objects"),
                "ARC leaked objects:\n{stderr}"
            );
        }
    }
    Ok(())
}

#[test]
fn assigning_to_final_field_reports_clear_class_and_field_error_even_with_other_setters() -> Checked
{
    let source = r"// osprey: flavor=dart
class Writable {
  int _index = 0;
  set index(int value) {
    _index = value;
  }
}

class ReadOnlyTab {
  final int index;
  const ReadOnlyTab(this.index);
}

void main() {
  final w = Writable();
  w.index = 1;
  final ro = const ReadOnlyTab(0);
  ro.index = 2;
}
";

    let out = check_dart(source, "final-field")?;
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !out.status.success(),
        "assigning to final field must fail:\n{combined}"
    );
    assert!(
        combined.contains("final field `index` on `ReadOnlyTab`"),
        "expected clear final-field diagnostic naming ReadOnlyTab.index, got:\n{combined}"
    );
    assert!(
        !combined.contains("is not supported yet"),
        "must not emit misleading unsupported-syntax error:\n{combined}"
    );
    Ok(())
}
