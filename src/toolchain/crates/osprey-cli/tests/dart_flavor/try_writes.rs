//! What a `try` writes, wherever the `try` is ([FLAVOR-DART-THROW]).
use super::effect_execution::assert_flavored_output;

/// `finally` after a normal end, a throw, a caught throw and a jump.
const FINALLY_SOURCE: &str = r"
void boom() => throw 'boom';

int plain(int k) {
  var x = 1;
  var log = <int>[];
  try {
    x = 2 + k;
    log.add(x);
  } finally {
    x = x * 10;
    log.add(x);
  }
  log.add(x);
  print(log);
  return x;
}

int thrown(int k) {
  var x = 1;
  var y = 0;
  try {
    try {
      x = 2 + k;
      boom();
    } finally {
      x = x * 10;
      y = x + 1;
    }
  } catch (_) {
    x++;
  }
  return x + y;
}

int both(int k) {
  var x = k;
  try {
    x++;
    boom();
  } catch (_) {
    x = x * 2;
  } finally {
    x = x + 100;
  }
  return x;
}

int early(int k) {
  var x = k;
  for (var i = 0; i < 3; i++) {
    try {
      x += 1;
      if (x == 2) continue;
      if (x > 5) return x;
      x += 10;
    } finally {
      x += 100;
    }
  }
  return x;
}

void main() {
  print(plain(1));
  print(thrown(1));
  print(both(1));
  print(early(1));
  print(early(5));
  print(early(0 - 20));
}";

/// `finally` reads what the body and the clauses wrote, and what it writes
/// itself is kept; a returned value was read before it ran.
#[test]
fn a_finally_sees_every_write_and_keeps_its_own() {
    assert_flavored_output(
        "dart_finally_writes",
        "dart",
        FINALLY_SOURCE,
        "[3, 30, 30]\n30\n62\n104\n103\n6\n92\n",
    );
}

/// A `try` around closures and in nested, endless, long and method loops.
const PLACES_SOURCE: &str = r"
void boom() => throw 'boom';

class Tap {
  final int Function() read;
  Tap(this.read);
}

int apply(int Function(int) f, int v) => f(v);
Tap make(int k) {
  var x = k;
  var kept = Tap(() => 0);
  try {
    x += 1;
    kept = Tap(() => x);
    boom();
  } catch (_) {
    print(x);
  }
  return kept;
}

List<int> mapped(List<int> xs) {
  var x = 1;
  var out = <int>[];
  for (final e in xs) {
    try {
      x += e;
      out.addAll(xs.map((v) => v * x));
      if (e > 1) boom();
      x = apply((v) => v + x, 5);
    } catch (_) {
      out.add(0 - x);
    }
  }
  return out;
}

int nested(int k) {
  var x = 0;
  var y = 0;
  for (var i = 0; i < k; i++) {
    try {
      x++;
      for (var j = 0; j < 3; j++) {
        try {
          y++;
          if (j == 1) boom();
          y += 10;
        } catch (e) {
          x += 5;
          if (i == 1) rethrow;
        } finally {
          y += 100;
        }
      }
    } catch (_) {
      x += 1000;
    }
  }
  return x * 100000 + y;
}

int inWhile(int k) {
  var n = 0;
  while (true) {
    try {
      n++;
      if (n < k) continue;
      if (n == k) boom();
      break;
    } catch (_) {
      n += 50;
    }
  }
  return n;
}

String word(int k) {
  var s = 'a';
  try {
    s += 'b';
    if (k > 0) return s;
    s += 'c';
    boom();
    return 'no';
  } catch (e) {
    return '$s!';
  }
}

class Counter {
  int total = 0;
  final List<int> xs;
  Counter(this.xs);
  int run() {
    var here = 0;
    for (final x in xs) {
      try {
        here += x;
        total += x;
        if (x == 2) boom();
        here += 10;
      } catch (_) {
        here += total * 100;
      }
    }
    return here;
  }
}

int many(int turns) {
  var all = 0;
  for (var i = 0; i < turns; i++) {
    var x = 0;
    try {
      x = i % 3;
      all += 1;
    } catch (_) {
      all += 100;
    }
    all += x;
  }
  return all;
}

void main() {
  print(make(1).read());
  print(mapped([1, 2]));
  print(nested(2));
  print(inWhile(3));
  print('${word(1)} ${word(0)}');
  print(many(300000));
  final c = Counter([1, 2, 3]);
  print('${c.run()} ${c.total}');
}";

/// A closure kept from a `try` outlives it with the value it saw, a nested
/// `try` writes through to the outer one's locals, and a loop of any length
/// runs in one frame, each turn at the same cost.
#[test]
fn a_try_keeps_its_writes_in_closures_and_every_kind_of_loop() {
    assert_flavored_output(
        "dart_try_places",
        "dart",
        PLACES_SOURCE,
        "2\n2\n[2, 4, 9, 18, -9]\n101200535\n54\nab abc!\n600000\n326 6\n",
    );
}

const FUNCTION_SOURCE: &str = r"
typedef Make = int Function();

class Tap {
  final int Function() onTap;
  Tap(this.onTap);
}

int listed() {
  var fs = <int Function()>[];
  try {
    fs = [() => 7];
  } catch (_) {}
  return fs[0]();
}

int added(int x) {
  final fs = <Make>[];
  try {
    fs.add(() => x);
  } catch (_) {}
  return fs[0]();
}

int mapped(int x) {
  var by = <String, int Function()>{};
  try {
    by = {'a': () => x};
  } catch (_) {}
  final f = by['a'];
  return f == null ? -1 : f();
}

int fields(int x) {
  var taps = <Tap>[];
  var tap = Tap(() => 1);
  try {
    taps = [Tap(() => x)];
    tap = Tap(() => x + 1);
  } catch (_) {}
  return taps[0].onTap() * 10 + tap.onTap();
}

void main() {
  print(listed());
  print(added(5));
  print(mapped(6));
  print(fields(7));
}";

/// A local that holds functions stays a plain binding, so each can still be
/// called after the `try` (#896).
#[test]
fn a_collection_of_functions_written_in_a_try_can_be_called() {
    assert_flavored_output(
        "dart_try_functions",
        "dart",
        FUNCTION_SOURCE,
        "7\n5\n6\n78\n",
    );
}

const THROWN_PAST: &str = r"
class Box {
  final int size;
  Box(this.size);
}

int count(int stop) {
  int? last;
  Box box = Box(1);
  String? note;
  for (var i = 0; i < 4; i++) {
    try {
      last = i;
      box = Box(i * 10);
      note = 'at $i';
      if (i == stop) throw 'stop';
      note = null;
    } catch (_) {
      print('$last ${box.size} $note');
      break;
    } finally {
      last = (last ?? 0) + 100;
    }
  }
  print('$last ${box.size} $note');
  return last ?? -1;
}

void main() {
  print(count(2));
  print(count(9));
  String? name;
  try {
    name = 'set';
    throw 'x';
  } catch (_) {
    print(name);
  }
  print(name?.length);
}
";

/// A `T?` or class-typed local written in a `try` keeps its value past the
/// throw (#896).
#[test]
fn thrown_past_run_as_in_dart() {
    assert_flavored_output(
        "dart_thrown_past",
        "dart",
        THROWN_PAST,
        concat!(
            "2 20 at 2\n",
            "102 20 at 2\n",
            "102\n",
            "103 30 null\n",
            "103\n",
            "set\n",
            "3\n",
        ),
    );
}
