//! Flutter `State` and the callbacks a widget tree carries ([FLAVOR-DART-STATE]).
use super::assert_flavored_output;

/// Flutter `State<T>` subclasses and `setState(VoidCallback)` lower onto a
/// framework algebraic effect ([FLAVOR-DART-STATE]), running verbatim under
/// both GC and ARC. Index writes into map and list fields update the state
/// ([FLAVOR-DART-MUTABLE-INDEX]). The state outlives a `build`: a callback
/// the widget tree carried away still updates it, and a rebuild with a new
/// widget keeps the fields and swaps only `widget`.
#[test]
fn state_and_set_state_run_under_gc_and_arc() {
    assert_flavored_output(
        "dart_state_setstate",
        "dart",
        r"
class Counter {
  final String title;
  const Counter({required this.title});
}

class _CounterState extends State<Counter> {
  int _counter = 0;
  bool _dark = false;
  Map<String, int> _seen = <String, int>{};
  List<int> _marks = [0, 0];

  void _increment() {
    setState(() {
      _counter = satAdd(_counter, 1);
      _seen['inc'] = _counter;
      _marks[0] += 1;
    });
  }

  void _addFiveAndToggle() {
    setState(() {
      _counter = satAdd(_counter, 5);
      _dark = !_dark;
      this._seen['five'] ??= _counter;
      _seen['five'] ??= 99;
    });
  }

  String describe() {
    return '${widget.title}:$_counter:$_dark:${_seen['inc'] ?? 0}:${_seen['five'] ?? 0}:${_marks[0]}';
  }

  Tap tap() => Tap(_increment);
}

class Tap {
  final void Function() onPressed;
  const Tap(this.onPressed);
}

void _press(void Function() onPressed) {
  onPressed();
}

void main() {
  final w = Counter(title: 'Demo');
  final out = _CounterState_run(w, () {
    final d0 = _CounterState_isDirty();
    final s0 = describe();
    _press(_increment);
    final d1 = _CounterState_isDirty();
    final s1 = describe();
    _press(_increment);
    _press(_addFiveAndToggle);
    final s2 = describe();
    return '$d0|$s0|$d1|$s1|$s2';
  });
  print(out);
  final held = _CounterState_run(w, () => tap());
  held.onPressed();
  held.onPressed();
  final same = _CounterState_run(w, () => describe());
  final rebuilt = _CounterState_run(Counter(title: 'Next'), () {
    _press(held.onPressed);
    return describe();
  });
  print('$same|$rebuilt');
}
",
        "false|Demo:0:false:0:0:0|true|Demo:1:false:1:0:1|Demo:7:true:2:7:2\nDemo:9:true:9:7:4|Next:10:true:10:7:5\n",
    );
}

/// A `setState` callback stored in a nullable widget field travels through a
/// sealed widget tree, its layout and a hit test back to `main`, fires there,
/// and the next build shows the state it changed: the effect checker follows
/// the function through the implicit `T -> T?` lift ([EFFECTS-PROVENANCE]).
#[test]
fn tapped_callback_updates_state_across_builds_under_gc_and_arc() {
    assert_flavored_output(
        "dart_state_tapped_callback",
        "dart",
        r"
typedef VoidCallback = void Function();

sealed class Widget {}

class Text extends Widget {
  final String data;
  const Text(this.data);
}

class Button extends Widget {
  final VoidCallback? onPressed;
  final Widget child;
  const Button({required this.onPressed, required this.child});
}

class Column extends Widget {
  final List<Widget> children;
  const Column({required this.children});
}

class Node {
  final Widget widget;
  final List<Node> children;
  const Node(this.widget, this.children);
}

Node layout(Widget w) {
  return switch (w) {
    Text(data: _) => Node(w, []),
    Button(onPressed: _, child: final c) => Node(w, [layout(c)]),
    Column(children: final cs) => Node(w, mapList(cs, (c) => layout(c))),
  };
}

VoidCallback? tapOf(Widget w) {
  return switch (w) {
    Button(onPressed: final f, child: _) => f,
    _ => null,
  };
}

VoidCallback? hitTest(Node node) {
  final VoidCallback? own = tapOf(node.widget);
  return foldList(node.children, own, (found, child) {
    final VoidCallback? hit = hitTest(child);
    return hit ?? found;
  });
}

String texts(Node node) {
  final own = switch (node.widget) {
    Text(data: final d) => '[$d]',
    _ => '',
  };
  return foldList(node.children, own, (acc, child) => '$acc${texts(child)}');
}

class Counter {
  final String title;
  const Counter({required this.title});
}

class _CounterState extends State<Counter> {
  int _counter = 0;

  void _increment() {
    setState(() {
      _counter++;
    });
  }

  Widget build() {
    return Column(children: [
      Text('${widget.title}:$_counter'),
      Button(onPressed: _increment, child: const Text('+')),
    ]);
  }
}

Node pump() => layout(_CounterState_run(const Counter(title: 'n'), () => build()));

void main() {
  final first = pump();
  final miss = hitTest(layout(const Text('idle')));
  final hit = hitTest(first);
  hit?.call();
  hit?.call();
  final second = pump();
  hit?.call();
  final third = pump();
  print('${texts(first)}|${miss == null}|${hit == null}|${texts(second)}|${texts(third)}');
}
",
        "[n:0][+]|true|false|[n:2][+]|[n:3][+]\n",
    );
}

/// A constructor with a body still stores a `State` app's callbacks: the call
/// site builds the record, so each stored function keeps its own effects,
/// then the body runs on it (#769, the shape of `dart:async`'s `Timer`)
/// ([FLAVOR-DART-CONSTRUCTOR-BODY]).
#[test]
fn constructor_bodies_keep_stored_state_callbacks_under_gc_and_arc() {
    assert_flavored_output(
        "dart_state_ctor_body_callbacks",
        "dart",
        r"
typedef VoidCallback = void Function();

class Scheduler {
  int queued = 0;
  int totalMs = 0;
  String log = '';
  void schedule(Timer t) {
    queued = queued + 1;
    totalMs = totalMs + t.ms;
    log = '$log${t.ms},';
  }
}

final Scheduler scheduler = Scheduler();

class Timer {
  final int ms;
  final VoidCallback? callback;
  final void Function(Timer timer)? periodicCallback;

  Timer(this.ms, this.callback, [this.periodicCallback]) {
    scheduler.schedule(this);
  }

  Timer.periodic(this.ms, this.periodicCallback, [this.callback]) {
    scheduler.schedule(this);
    scheduler.log = '${scheduler.log}p$ms,';
  }

  Timer.quiet(this.ms, this.callback, [this.periodicCallback]);

  void fire() {
    final p = periodicCallback;
    if (p != null) {
      p(this);
    }
    callback?.call();
  }
}

class Clock {
  final String title;
  const Clock({required this.title});
}

class _ClockState extends State<Clock> {
  int ticks = 0;
  bool running = false;

  void tick() {
    setState(() {
      ticks++;
    });
  }

  void toggle() {
    setState(() {
      running = !running;
    });
    final every = Timer.periodic(1000, (Timer _) {
      tick();
    });
    final once = Timer(250, () {
      tick();
      tick();
    });
    final silent = Timer.quiet(5, tick);
    every.fire();
    every.fire();
    once.fire();
    silent.fire();
  }

  String build() {
    toggle();
    return '${widget.title}:$ticks:$running';
  }
}

void main() {
  print(_ClockState_run(const Clock(title: 'clock'), () => build()));
  print('${scheduler.queued} ${scheduler.totalMs} ${scheduler.log}');
  final t = Timer(7, () { print('direct'); });
  t.fire();
  print('${scheduler.queued} ${scheduler.totalMs}');
}
",
        "clock:5:true\n2 1250 1000,p1000,250,\ndirect\n3 1257\n",
    );
}

/// Field shapes Dart allows that once failed to compile: a static field
/// with no initializer (#737), fields initialised with a constructor call or a non-empty list literal
/// (#705, #728), and a nullable `this.x` parameter of a mutable class given a
/// plain value (#743). Each keeps every write under GC and ARC.
#[test]
fn dart_field_initializers_late_and_static_fields_keep_every_write() {
    assert_flavored_output(
        "dart_field_shapes",
        "dart",
        r"
class Counter {
  static int? last;
  static int total = 0;
  static String? label;
}

class C {
  int _v = 0;
  int get v => _v;
  set v(int x) { _v = x; }
  void put(int x) { _v = x; }
}

class B {
  final C c = C();
  final List<int> seeds = [3, 4];
}

class Holder {
  final int a;
  final List<double> scratch = <double>[0.0, 0.5];
  Holder(this.a);
}

class Handler {
  Handler({required int seed, this.note}) : _seed = seed;
  final int _seed;
  final String? note;
  final List<int> _history = <int>[];
  int run() { _history.add(_seed); return _history.length; }
}

void main() {
  print('${Counter.last ?? -1} ${Counter.label ?? 'none'}');
  Counter.last = 4;
  Counter.total = 2;
  Counter.label = 'x';
  Counter.last = Counter.last! + Counter.total;
  print('${Counter.last ?? -1} ${Counter.total} ${Counter.label}');
  final direct = C();
  direct.put(4);
  print(direct.v);
  direct.v = 9;
  print(direct.v);
  final b = B();
  b.c.v = 7;
  print(b.c.v);
  print(B().c.v + b.seeds.length);
  final hold = Holder(2);
  print('${hold.a} ${hold.scratch.length} ${hold.scratch[1]}');
  final named = Handler(seed: 1, note: 'n');
  final plain = Handler(seed: 5);
  print('${named.run()} ${named.run()} ${named.note ?? 'none'}');
  print('${plain.run()} ${plain.note ?? 'none'}');
}",
        "-1 none\n6 2 x\n4\n9\n7\n2\n2 2 0.5\n1 2 n\n1 none\n",
    );
}

/// A top-level or static variable whose initializer is more than plain data
/// runs that initializer once, on first read, as Dart does
/// ([FLAVOR-DART-LAZY-CELLS]): every read sees the same value, reads before
/// the first use see nothing run, and one initializer may read another
/// declared after it.
#[test]
fn dart_top_level_and_static_initializers_run_once_on_first_read() {
    assert_flavored_output(
        "dart_lazy_cells",
        "dart",
        r"
int calls = 0;

int tick() {
  calls = calls + 1;
  return calls;
}

class Box {
  final int n;
  Box(this.n);
}

class Clock {
  static final int started = tick();
  static int laps = tick() * 10;
}

final int first = tick();
final second = tick();
final label = 'v${tick()}';
final List<int> made = [tick(), tick()];
final Box box = Box(tick());
final copy = calls;
final after = later + 1;
final later = tick();
var counted = tick();
const fixed = 3 * 4;
final plain = [1, 2, 3];

void main() {
  print(calls);
  print('${second} ${second} ${first} ${first}');
  print('${label} ${label}');
  print('${made.length + made[0]} ${made[1]}');
  print('${box.n} ${box.n}');
  print('${copy} ${copy}');
  print('${after} ${later} ${after}');
  print('${Clock.started} ${Clock.started}');
  Clock.laps = Clock.laps + 1;
  print('${Clock.laps} ${calls}');
  print(counted);
  counted = counted + 100;
  print('${counted} ${calls}');
  calls = 100;
  print('${copy} ${first} ${box.n} ${calls}');
  print('${fixed} ${plain.length}');
}",
        "0\n1 1 2 2\nv3 v3\n6 5\n6 6\n6 6\n8 7 8\n8 8\n91 9\n10\n110 10\n6 2 6 100\n12 3\n",
    );
}

/// #704: a mutable class's `late` fields (a class type, a list, a `late
/// final`, one set in the constructor body) start unset, take their first
/// write, and raise Dart's `LateInitializationError` on an earlier read.
#[test]
fn dart_late_fields_of_mutable_classes_hold_their_first_write() {
    assert_flavored_output(
        "dart_late_fields",
        "dart",
        r"
class C { int _v = 0; int get v => _v; void put(int x) { _v = x; } }
class H { late C _c; void init() { _c = C(); } void go(int x) { _c.put(x); } int cur() => _c.v; }
class L {
  late List<int> items;
  late final String name;
  late C box;
  L() { box = C(); }
  void open(String n) { name = n; items = [1]; }
  void push(int x) { items.add(x); }
  void reset() { items.clear(); }
  String show() => '$name ${items.length} ${box.v}';
}
class Q { late int n; int get twice => n * 2; void set(int k) { n = k; } }
void main() {
  final h = H(); h.init(); h.go(4); print(h.cur());
  final l = L(); l.box.put(9); l.open('a'); l.push(2); l.push(3); print(l.show());
  l.reset(); l.push(7); print('${l.show()} ${l.items}');
  final q = Q();
  try { print(q.twice); } catch (e) { print('caught $e'); }
  q.set(21); print(q.twice);
  q.set(-4); print(q.twice);
}",
        "4\na 3 9\na 1 9 [7]\ncaught LateInitializationError: Field 'n' has not been initialized.\n42\n-8\n",
    );
}
