//! A closure an object keeps writes the local it captured (#870)
//! ([FLAVOR-DART-LOCAL-SLOTS]).
use super::{assert_dart_project, assert_flavored_output};

/// How almost every Flutter test checks a callback.
#[test]
fn a_callback_kept_in_a_field_writes_a_local() {
    assert_flavored_output("dart_kept_callback", "dart", SIMPLE, "true\n");
}

/// Slots of every kind of type, one per run of a block, compound writes, a
/// callback that outlives its function, loops around and inside a slot's
/// scope, and a slot, a plain local, a cell and a parameter of one name.
#[test]
fn kept_callbacks_write_locals_of_every_type_and_scope() {
    assert_flavored_output("dart_local_slots", "dart", EVERY, EXPECTED);
}

/// Two libraries each keep callbacks over locals of the same types.
#[test]
fn slots_of_one_type_in_two_libraries_stay_apart() -> Result<(), Box<dyn std::error::Error>> {
    assert_dart_project("dart_slot_project", PROJECT, "2 true\n5 true\n")
}

/// Closures that escape through private classes, local bindings, direct
/// returns, lowercase helpers, collections, cascades, or files with unrelated
/// same-named type parameters still write their captured locals.
#[test]
fn escaping_closures_beyond_direct_uppercase_constructors_write_locals() {
    assert_flavored_output(
        "dart_local_slots_permutations",
        "dart",
        PERMUTATIONS,
        PERMUTATIONS_EXPECTED,
    );
}

const PROJECT: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "slots"
source_roots = ["lib"]
dart_sources = ["lib/tap.dart", "lib/main.dart"]
entry = "lib/main.dart"
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/tap.dart",
        r"class Tap {
  final void Function() onTap;
  const Tap(this.onTap);
}

void press(Tap tap) {
  final f = tap.onTap;
  f();
}

String twice() {
  var taps = 0;
  var tapped = false;
  final tap = Tap(() {
    taps++;
    tapped = true;
  });
  press(tap);
  press(tap);
  return '$taps $tapped';
}
",
    ),
    (
        "lib/main.dart",
        r"import 'package:slots/tap.dart';

void main() {
  var taps = 4;
  var tapped = false;
  print(twice());
  press(Tap(() {
    taps++;
    tapped = true;
  }));
  print('$taps $tapped');
}
",
    ),
];

const SIMPLE: &str = r"
class Tap {
  final void Function()? onTap;
  const Tap({this.onTap});
}
void press(Tap tap) {
  final f = tap.onTap;
  if (f != null) {
    f();
  }
}
void main() {
  var tapped = false;
  press(Tap(onTap: () { tapped = true; }));
  print('$tapped');
}
";

const EVERY: &str = r"
class Tap {
  final void Function()? onTap;
  final String label;
  const Tap({this.onTap, this.label = ''});
}

class Field {
  final void Function(String text) onChanged;
  const Field(this.onChanged);
}

class Point {
  final int x;
  const Point(this.x);
}

void press(Tap tap) {
  final f = tap.onTap;
  if (f != null) {
    f();
  }
}

Tap counting(List<int> seen) {
  int taps = 10;
  return Tap(onTap: () {
    taps += 1;
    print('taps $taps ${seen.length}');
  });
}

void main() {
  var tapped = false;
  press(Tap(onTap: () { tapped = true; }));
  print('$tapped');

  int count = 0;
  double total = 0;
  String? last;
  final List<String> log = [];
  var where = Point(0);
  final field = Field((text) {
    count++;
    total += 1.5;
    last = text;
    log.add(text);
    where = Point(count * 10);
  });
  print('$count $total ${last ?? 'none'} ${log.length} ${where.x}');
  field.onChanged('one');
  field.onChanged('two');
  print('$count $total ${last ?? 'none'} ${log.length} ${where.x}');
  count = 40;
  field.onChanged('three');
  print('$count ${log.join(',')}');

  final kept = counting([1, 2]);
  final other = counting([]);
  press(kept);
  press(kept);
  press(other);

  for (final name in ['a', 'b']) {
    int inner = 0;
    final tap = Tap(label: name, onTap: () { inner = inner + 1; });
    press(tap);
    if (name == 'b') {
      press(tap);
    }
    print('${tap.label} $inner');
  }

  int held;
  held = 3;
  press(Tap(onTap: () { held *= 2; }));
  print('$held');

  shadowed(5);
  print('${looped()}');
}

/// A slot, a plain local, a cell and a parameter of one name each keep to
/// their own block.
void shadowed(int n) {
  print('parameter $n');
  {
    int n = 1;
    press(Tap(onTap: () { n = n + 1; }));
    {
      int n = 100;
      print('plain $n');
    }
    {
      int n = 200;
      void bump() { n = n + 1; }
      bump();
      print('cell $n');
    }
    {
      int n = 300;
      press(Tap(onTap: () { n = n + 1; }));
      print('slot $n');
    }
    print('outer slot $n');
  }
  print('parameter $n');
}

/// Loops read and write a slot from outside them.
int looped() {
  int sum = 0;
  final tap = Tap(onTap: () { sum += 10; });
  for (int i = 0; i < 3; i++) {
    press(tap);
    sum += i;
  }
  while (sum < 40) {
    sum += 5;
  }
  return sum;
}
";

const EXPECTED: &str = "true\n0 0.0 none 0 0\n2 3.0 two 2 20\n41 one,two,three\ntaps 11 2\ntaps 12 2\ntaps 11 0\na 1\nb 2\n6\nparameter 5\nplain 100\ncell 201\nslot 301\nouter slot 2\nparameter 5\n43\n";

const PERMUTATIONS: &str = r"
class Tap {
  final void Function()? onTap;
  const Tap({this.onTap});
}

class _PrivateTap {
  final void Function() onTap;
  const _PrivateTap(this.onTap);
}

class Holder {
  void Function()? _cb;
  void Function()? get cb => _cb;
  set onCb(void Function() f) {
    _cb = f;
  }
}

class Box<R> {
  final R value;
  const Box(this.value);
}

class R {
  final int w;
  const R(this.w);
}

void press(Tap tap) {
  final f = tap.onTap;
  if (f != null) {
    f();
  }
}

void pressPrivate(_PrivateTap tap) {
  final f = tap.onTap;
  f();
}

Tap wrapTap(void Function() cb) => Tap(onTap: cb);

_PrivateTap privateCounter() {
  var n = 0;
  return _PrivateTap(() {
    n += 1;
    print('private $n');
  });
}

Tap boundClosureCounter() {
  var n = 10;
  final cb = () {
    n += 5;
    print('bound $n');
  };
  return Tap(onTap: cb);
}

int Function() directCounter(int start) {
  var n = start;
  return () {
    n += 1;
    return n;
  };
}

Tap wrappedCounter() {
  var n = 20;
  return wrapTap(() {
    n += 2;
    print('wrapped $n');
  });
}

List<void Function()> listCounter() {
  var n = 0;
  return [
    () {
      n += 3;
      print('list $n');
    },
  ];
}

Map<String, void Function()> mapCounter() {
  var n = 0;
  return {
    'inc': () {
      n += 4;
      print('map $n');
    },
  };
}

Holder cascadeCounter() {
  var n = 0;
  return Holder()
    ..onCb = () {
      n += 7;
      print('cascade $n');
    };
}

Tap genericNameCollision() {
  var cur = R(1);
  return Tap(onTap: () {
    cur = R(cur.w + 10);
    print('collision ${cur.w}');
  });
}

void main() {
  final priv = privateCounter();
  pressPrivate(priv);
  pressPrivate(priv);

  final bound = boundClosureCounter();
  press(bound);
  press(bound);

  final inc = directCounter(100);
  print('direct ${inc()} ${inc()}');

  final wrapped = wrappedCounter();
  press(wrapped);
  press(wrapped);

  final list = listCounter();
  list[0]();
  list[0]();

  final map = mapCounter();
  final fn = map['inc'];
  if (fn != null) {
    fn();
    fn();
  }

  final holder = cascadeCounter();
  final hcb = holder.cb;
  if (hcb != null) {
    hcb();
    hcb();
  }

  final col = genericNameCollision();
  press(col);
  press(col);
  print('box ${Box<int>(42).value}');
}
";

const PERMUTATIONS_EXPECTED: &str = "\
private 1
private 2
bound 15
bound 20
direct 101 102
wrapped 22
wrapped 24
list 3
list 6
map 4
map 8
cascade 7
cascade 14
collision 11
collision 21
box 42
";

/// Holdout: switch-expression closures, locals inferred from method/field/local
/// chains, top-level closure initializers, mutable field writes, and a generic
/// function whose type parameter collides with a concrete class name.
#[test]
fn holdout_switch_expr_inferred_member_and_generic_fn_collision() {
    assert_flavored_output(
        "dart_local_slots_holdout",
        "dart",
        HOLDOUT,
        HOLDOUT_EXPECTED,
    );
}

const HOLDOUT: &str = r"
class Tap {
  final void Function() onTap;
  const Tap(this.onTap);
}
class Slot {
  void Function() action;
  Slot(this.action);
}
class R {
  final int w;
  const R(this.w);
  R step(int d) => R(w + d);
}
R pickFirst<R>(R a, R _b) => a;
final Tap topFactory = () {
  var hits = 0;
  return Tap(() {
    hits += 1;
    print('top $hits');
  });
}();
Tap switchBranch(int kind, R seed) {
  var cur = seed.step(1);
  var alias = cur;
  final cb = switch (kind) {
    0 => () {
      alias = alias.step(5);
      print('sw0 ${alias.w}');
    },
    _ => () {
      cur = cur.step(9);
      print('sw1 ${cur.w}');
    },
  };
  return Tap(cb);
}
void main() {
  var count = 0;
  final slot = Slot(() { count += 1; });
  slot.action = () {
    count += 10;
    print('mut $count');
  };
  final act = slot.action;
  act();
  act();
  topFactory.onTap();
  topFactory.onTap();
  final a = switchBranch(0, R(2));
  final b = switchBranch(1, R(2));
  a.onTap();
  a.onTap();
  b.onTap();
  final int picked = pickFirst<int>(7, 9);
  print('pick $picked');
}
";

const HOLDOUT_EXPECTED: &str = "mut 10\nmut 20\ntop 1\ntop 2\nsw0 8\nsw0 13\nsw1 12\npick 7\n";
