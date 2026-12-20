//! E2E regression tests for Dart property setter assignments (#678):
//! - `set prop(T v)` and `void set prop(T v)` dispatched through an instance field (`_tabController.index = ...`)
//! - Strict Dart left-to-right evaluation order (receiver evaluated once before value)
//! - Expression-context setter assignment (`final x = (c.index = 42);`)
//! - Compound setter assignment (`c.index += 3;`)
//! - A bare `prop = value` inside the class calls its setter; a parameter or local of that name shadows it
//! - Setter values convert like arguments (`int` literal to `double`, `T` to `T?`), and
//!   compound setter assignments yield their value in expression context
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

/// Runs `source` under GC and ARC: both print `expected`, and ARC frees every object.
fn assert_prints_under_gc_and_arc(source: &str, name: &str, expected: &str) -> Checked {
    for memory in ["gc", "arc"] {
        let out = run_dart(source, name, memory)?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "{memory} failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert_eq!(stdout.trim(), expected, "{memory} output mismatch");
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

    assert_prints_under_gc_and_arc(source, "setter", "9:9:4:books:1:RV")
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

#[test]
fn bare_setter_name_inside_its_class_calls_the_setter_unless_shadowed() -> Checked {
    let source = r"// osprey: flavor=dart
class Meter {
  int _v = 0;
  int _writes = 0;
  int get v => _v;
  set v(int x) {
    _v = x * 2;
    _writes = _writes + 1;
  }
  int get writes => _writes;
  void plain() { v = 3; }
  void explicit() { this.v = 4; }
  void compound() { v += 1; }
  int asExpr() { final r = (v = 5); return r; }
  int shadowParam(int v) { v = 99; return v; }
  int shadowLocal() { var v = 1; v = 2; return v; }
}
int free() { var v = 0; v = 41; v += 1; return v; }
void main() {
  final m = Meter();
  m.plain(); print(m.v);
  m.explicit(); print(m.v);
  m.compound(); print(m.v);
  print(m.asExpr()); print(m.v);
  print(m.shadowParam(7)); print(m.shadowLocal()); print(free());
  print('${m.v}:${m.writes}');
}
";
    assert_prints_under_gc_and_arc(source, "implicit-this", "6\n8\n18\n5\n10\n99\n2\n42\n10:4")
}

#[test]
fn setter_values_convert_like_arguments_and_compound_assignments_yield_values() -> Checked {
    let source = r"// osprey: flavor=dart
class Slider {
  double _value = 0;
  int? _ticks;
  double? _hint;
  int _count = 10;
  double get value => _value;
  set value(double x) { _value = x; }
  int? get ticks => _ticks;
  set ticks(int? x) { _ticks = x; }
  double? get hint => _hint;
  set hint(double? x) { _hint = x; }
  int get count => _count;
  set count(int x) { _count = x; }
  double setViaThis() => (this.value = 7);
  double addViaThis() => (this.value += 3);
  int countViaThis() => (this.count = 4);
}
class Panel {
  final Slider _slider;
  String _trace = '';
  Panel(this._slider);
  Slider pick() { _trace = '${_trace}R'; return _slider; }
  Slider get ctrl { _trace = '${_trace}G'; return _slider; }
  int amount(int v) { _trace = '${_trace}V'; return v; }
  String get trace => _trace;
  void bumpThroughGetter() {
    ctrl.count += amount(4);
    final res = (ctrl.value = 6);
    print('bump=$res ${_slider.value} ${_slider.count} $_trace');
  }
}
void main() {
  final s = Slider();
  final p = Panel(s);
  s.value = 3; print(s.value);
  s.value += 1; print(s.value);
  s.value = 2.5; print(s.value);
  final dv = (s.value = 5); print('$dv ${s.value}');
  final dh = (s.hint = 7); print('${dh ?? -1.0} ${s.hint ?? -1.0}');
  final dt = (s.ticks = 9); print('${dt ?? -1} ${s.ticks ?? -1}');
  final dn = (s.ticks = null); print('${dn ?? -1} ${s.ticks ?? -1}');
  s.hint = 4; print(s.hint ?? -1.0);
  final a = (s.count += 5); print('$a ${s.count}');
  final b = (p.pick().count -= p.amount(3)); print('$b ${s.count} ${p.trace}');
  final c = (p.pick().count = p.amount(40)); print('$c ${s.count} ${p.trace}');
  p.pick().count *= p.amount(2); print('${s.count} ${p.trace}');
  s.count++; print(s.count);
  s.count--; s.count--; print(s.count);
  p.bumpThroughGetter();
  print('${s.setViaThis()} ${s.addViaThis()} ${s.value} ${s.countViaThis()} ${s.count}');
}
";
    assert_prints_under_gc_and_arc(
        source,
        "setter-values",
        "3.0\n4.0\n2.5\n5.0 5.0\n7.0 7.0\n9 9\n-1 -1\n4.0\n15 15\n12 12 RV\n40 40 RVRV\n80 RVRVRV\n81\n79\nbump=6.0 6.0 83 RVRVRVGVG\n7.0 10.0 10.0 4 4",
    )
}

/// A nullable field nobody initialises starts as `null`, also in a class
/// whose constructor has an initializer list.
#[test]
fn uninitialised_nullable_fields_start_null_beside_an_initializer_list() -> Checked {
    let source = r"// osprey: flavor=dart
class Codec {
  final int base;
  const Codec(this.base);
}

class Parser {
  Parser({required this.seed, required int extra}) : _codec = Codec(seed + extra);
  final int seed;
  final Codec _codec;
  int? _last;
  String? note;
  final List<int> _seen = <int>[];
  int get base => _codec.base;
  String describe() => '${_last ?? -1}:${note ?? 'none'}:${_seen.length}';
}

void main() {
  final p = Parser(seed: 3, extra: 4);
  final q = Parser(seed: 10, extra: -1);
  print('${p.base} ${p.describe()}');
  print('${q.base} ${q.seed} ${q.describe()}');
}
";
    assert_prints_under_gc_and_arc(source, "null-fields", "7 -1:none:0\n9 10 -1:none:0")
}

/// Named constructors lift non-null arguments (including `int` literals to
/// `double?`, optional nullable defaults, nullable callbacks, and `super.`
/// inherited nullable fields) to `Option<T>` just like unnamed constructors (#718).
#[test]
fn named_constructors_lift_nullable_field_arguments_under_gc_and_arc() -> Checked {
    let source = r"// osprey: flavor=dart
class Box {
  final int? x;
  final double? scale;
  final double weight;
  final String? label;
  final bool flag;
  const Box({required this.x, this.scale, this.weight = 1.0, this.label, this.flag = false});
  const Box.flagged({required this.x, this.scale, this.weight = 2.0, this.label = 'def'})
      : flag = true;
  const Box.optional({this.x, this.scale = 3, this.weight = 4.0, this.label}) : flag = true;
  const Box.computed({required this.x, required int offset, this.scale, this.weight = 5.0, this.label = 'calc'})
      : flag = offset > 0;
}

class Counter {
  int value = 0;
  int bump(int delta) {
    value += delta;
    return value;
  }
}

class FilledButton {
  final int Function(int)? onPressed;
  final String? child;
  final bool tonal;
  const FilledButton({required this.onPressed, required this.child}) : tonal = false;
  const FilledButton.tonal({required this.onPressed, required this.child}) : tonal = true;
}

class Card {
  final double? elevation;
  final String? child;
  final String style;
  const Card({this.elevation, this.child}) : style = 'elevated';
  const Card.filled({this.elevation = 0, this.child}) : style = 'filled';
  const Card.outlined({this.elevation = 1, this.child}) : style = 'outlined';
}

int? maybeInt(int v) => v > 0 ? v : null;

void main() {
  final a = Box(x: 1);
  final b = Box.flagged(x: 1, scale: 5, weight: 7);
  final c = Box.flagged(x: null, label: 'hi');
  final d = Box.flagged(x: maybeInt(9));
  final e = Box.optional();
  final f = Box.optional(x: 2, scale: null, label: 'ok');
  final g = Box.computed(x: 8, offset: 3, scale: 6, weight: 9);
  final h = Box.computed(x: null, offset: 0);
  final counter = Counter();
  final btn1 = FilledButton.tonal(onPressed: (n) => counter.bump(n + 10), child: 'Save');
  final btn2 = FilledButton.tonal(onPressed: null, child: null);
  final card1 = Card.filled(child: 'Body');
  final card2 = Card.outlined(elevation: 4, child: 'Edge');
  final cb1 = btn1.onPressed;
  final cb2 = btn2.onPressed;
  print('${a.x ?? -1} ${a.flag}');
  print('${b.x ?? -1} ${b.scale ?? -1.0} ${b.weight} ${b.label ?? '-'} ${b.flag}');
  print('${c.x ?? -1} ${c.scale ?? -1.0} ${c.weight} ${c.label ?? '-'} ${c.flag}');
  print('${d.x ?? -1} ${d.label ?? '-'} ${d.flag}');
  print('${e.x ?? -1} ${e.scale ?? -1.0} ${e.weight} ${e.label ?? '-'}');
  print('${f.x ?? -1} ${f.scale ?? -1.0} ${f.weight} ${f.label ?? '-'}');
  print('${g.x ?? -1} ${g.scale ?? -1.0} ${g.weight} ${g.label ?? '-'} ${g.flag}');
  print('${h.x ?? -1} ${h.scale ?? -1.0} ${h.weight} ${h.label ?? '-'} ${h.flag}');
  print('${btn1.tonal} ${cb1 != null ? cb1(5) : -1} ${btn1.child ?? '-'}');
  print('${btn2.tonal} ${cb2 != null ? cb2(5) : -1} ${btn2.child ?? '-'}');
  print('${card1.style} ${card1.elevation ?? -1.0} ${card1.child ?? '-'}');
  print('${card2.style} ${card2.elevation ?? -1.0} ${card2.child ?? '-'}');
}
";
    assert_prints_under_gc_and_arc(
        source,
        "named-ctor-nullable",
        "1 false\n1 5.0 7.0 def true\n-1 -1.0 2.0 hi true\n9 def true\n-1 3.0 4.0 -\n2 -1.0 4.0 ok\n8 6.0 9.0 calc true\n-1 -1.0 5.0 calc false\ntrue 15 Save\ntrue -1 -\nfilled 0.0 Body\noutlined 4.0 Edge",
    )
}

/// A bare setter name also reaches a setter the class only promises: one an
/// interface it implements declares, written by the concrete subclass.
#[test]
fn bare_setter_name_reaches_a_setter_declared_by_an_implemented_interface() -> Checked {
    let source = r"// osprey: flavor=dart
abstract class Indexed {
  int get index;
  set index(int v);
}

abstract class Stepper implements Indexed {
  void step() {
    index = index + 1;
  }

  void jump(int by) {
    index += by;
  }
}

class Impl extends Stepper {
  int _i = 0;
  int _writes = 0;
  @override
  int get index => _i;
  @override
  set index(int v) {
    _i = v;
    _writes = _writes + 1;
  }

  int get writes => _writes;
}

void main() {
  final i = Impl();
  i.step();
  i.step();
  i.jump(10);
  print('${i.index} ${i.writes}');
}
";
    assert_prints_under_gc_and_arc(source, "interface-setter", "12 3")
}
