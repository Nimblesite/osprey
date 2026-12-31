use super::effect_execution::assert_flavored_output;

/// [FLAVOR-DART-IMPERATIVE]: assignments inside `if` branches reach the code
/// after the `if`, and `while` and C-style `for` loops run with `break`,
/// `continue` and `return`, as stock Dart does, under GC and ARC.
/// [FLAVOR-DART-IF-CASE]: `if (v case p when g)` runs its branch when `p`
/// matches and `g` holds, else its `else`, with `p`'s bindings in scope.
#[test]
fn dart_branch_assignments_and_loops_match_dart() {
    let source = r"
int sumTo(int n) {
  int total = 0;
  int i = 0;
  while (i < n) {
    i++;
    if (i == 3) continue;
    if (i > 7) break;
    total += i;
  }
  return total;
}

int firstSquareOver(int limit) {
  for (int i = 0; i < 100; i++) {
    if (i * i > limit) return i;
  }
  return -1;
}

String classify(int x) {
  String label = 'small';
  if (x > 10) {
    label = 'big';
  } else if (x > 5) {
    label = 'medium';
  }
  return label;
}

int nested(int n) {
  int count = 0;
  for (int i = 0; i < n; i++) {
    int j = 0;
    while (j < i) {
      count += j;
      j++;
    }
  }
  return count;
}

enum Dir { up, down }

String grade(int score, Dir dir) {
  var label = 'none';
  if (score case 100) {
    label = 'perfect';
  } else if (score case final v when v > 50) {
    label = 'pass $v';
  } else {
    label = 'fail';
  }
  if (dir case Dir.up) {
    label = '$label^';
  }
  for (int i = 0; i < 3; i++) {
    if (i case final n when n == score) return '$label@$n';
  }
  return label;
}

int sumLarge() {
  int big = 0;
  for (int k = 0; k < 1000000; k++) {
    big += k;
  }
  return big;
}

void main() {
  int x = 0;
  final bool c = 1 < 2;
  if (c) {
    x = 1;
  }
  int y = 5;
  if (!c) {
    y = 6;
  } else {
    y = y * 2;
  }
  print('$x $y ${sumTo(10)} ${firstSquareOver(50)} ${firstSquareOver(100000)} ${classify(3)} ${classify(7)} ${classify(20)} ${nested(5)} ${sumLarge()}');
  print('${grade(100, Dir.up)} ${grade(60, Dir.down)} ${grade(2, Dir.up)} ${grade(1, Dir.down)}');
}
";
    assert_flavored_output(
        "dart_imperative",
        "dart",
        source,
        "1 10 25 8 -1 small medium big 10 499999500000\nperfect^ pass 60 fail^@2 fail@1\n",
    );
}

/// [FLAVOR-DART-IMPERATIVE]: `for`-`in` walks its list through the same
/// hoisted loop as C-style `for`, so bodies that assign outer locals, nest
/// loops, `switch`, `try`, `break`, `continue` and `return` behave as in
/// stock Dart; nested loops that redeclare a name keep each loop's own.
/// Expected output is `dart run`'s (Dart SDK 3.14.3).
const FOR_IN_SOURCE: &str = r"
int total(List<int> items) {
  var sum = 0;
  var seen = 0;
  for (final int item in items) {
    seen++;
    if (item < 0) {
      continue;
    }
    if (item > 100) {
      break;
    }
    sum += item;
  }
  return sum * 10 + seen;
}

String firstLong(List<String> words, int limit) {
  for (final word in words) {
    if (word.length > limit) {
      return word;
    }
  }
  return 'none';
}

int pairs(List<int> rows, List<int> cols) {
  var count = 0;
  for (final r in rows) {
    for (final c in cols) {
      if (c > r) {
        break;
      }
      count += r * c;
    }
  }
  return count;
}

String grade(List<int> scores) {
  var label = '';
  for (final s in scores) {
    switch (s) {
      case 0:
        label = '${label}z';
      case 1:
        label = '${label}o';
      default:
        label = '${label}m';
    }
  }
  return label;
}

int risky(int n) {
  if (n == 3) {
    throw 'bad $n';
  }
  return n;
}

int guarded(List<int> items) {
  var ok = 0;
  var failed = 0;
  for (final n in items) {
    try {
      ok += risky(n);
    } catch (e) {
      failed++;
    }
  }
  return ok * 100 + failed;
}

String numbered(List<String> words) {
  var out = '';
  for (final (int index, String word) in words.indexed) {
    if (index == 2) {
      break;
    }
    out = '$out$index=$word ';
  }
  return out;
}

int shadow() {
  var total = 0;
  for (var i = 0; i < 3; i++) {
    for (var i = 0; i < 2; i++) {
      total += 1;
    }
    total += i * 10;
  }
  return total;
}

void main() {
  print(total([1, -2, 3, 200, 5]));
  print(total([]));
  print(firstLong(['a', 'bbb', 'cccc'], 2));
  print(firstLong(['a'], 2));
  print(pairs([1, 2, 3], [1, 2, 3]));
  print(grade([0, 1, 7, 0]));
  print(guarded([1, 2, 3, 4, 3]));
  print(shadow());
  print(numbered(['a', 'b', 'c']));
}
";

#[test]
fn dart_for_in_bodies_and_nested_loop_scopes_match_dart() {
    assert_flavored_output(
        "dart_for_each",
        "dart",
        FOR_IN_SOURCE,
        "44\n0\nbbb\nnone\n25\nzomz\n702\n36\n0=a 1=b \n",
    );
}

/// Local and top-level collections keep every in-place write: `add`,
/// `addAll` and `clear` in straight-line code (#750), and index writes and
/// `add` inside `for`, `while` and `for`-`in` loops (#730)
/// ([FLAVOR-DART-IMPERATIVE]).
#[test]
fn dart_collection_writes_in_straight_line_code_and_loops_are_kept() {
    assert_flavored_output(
        "dart_collection_writes",
        "dart",
        r"
final List<int> log = [];
var seen = <String, int>{};

void record(int n) {
  log.add(n);
  seen['n$n'] = n;
}

List<double> fill(List<double>? array) {
  if (array != null) {
    array[0] = 1.5;
    return array;
  } else {
    return [2.5];
  }
}

double touch(List<double>? a) {
  if (a != null) {
    a[0] = 7.5;
  }
  return a?[0] ?? -1.0;
}

void main() {
  print('${fill([0.0, 0.0])[0]} ${fill(null)[0]} ${touch([0.0])} ${touch(null)}');
  List<int> xs = [];
  xs.add(3);
  print(xs.length);
  xs = [...xs, 9];
  print(xs.length);
  xs.addAll([4, 5]);
  print(xs);
  xs.clear();
  print(xs.length);

  final cache = <int, int>{};
  final list = <int>[0, 0, 0];
  final grow = <int>[];
  for (var i = 0; i < 3; i++) {
    cache[i] = i + 10;
    list[i] = i + 20;
    grow.add(i + 30);
  }
  var j = 0;
  while (j < 3) {
    cache[j + 5] = j;
    j++;
  }
  print(cache[2] ?? -1);
  print(list[2]);
  print(grow.length);
  print(cache[7] ?? -1);

  final words = <String>[];
  for (final w in ['a', 'bb', 'ccc']) {
    if (w.length > 1) {
      words.add(w);
    }
  }
  print(words);

  record(1);
  record(2);
  for (var k = 3; k < 5; k++) {
    record(k);
  }
  print('${log.length} ${log.last} ${seen.length} ${seen['n4'] ?? -1}');
}
",
        "1.5 2.5 7.5 -1.0\n1\n2\n[3, 9, 4, 5]\n0\n12\n22\n3\n2\n[bb, ccc]\n4 4 4 4\n",
    );
}

/// A closure or local function that writes a local of its enclosing function
/// writes the one variable every later read sees (#783,
/// [FLAVOR-DART-LOCAL-CELLS]): block and expression lambdas, `+=`, `++`,
/// `-=`, `*=`, list `add` and map index writes, writes inside a loop, early
/// returns past the cell, a fresh cell on every call, and a closure that only
/// reads its local.
#[test]
fn dart_closures_write_the_locals_they_capture() {
    assert_flavored_output(
        "dart_closure_captures",
        "dart",
        r"
int sumAll(List<int> xs) {
  var total = 0;
  xs.forEach((x) {
    total += x;
  });
  return total;
}

String trail(int n) {
  var log = '';
  void step(String s) {
    log = log + s;
  }
  for (var i = 0; i < n; i++) {
    step('$i');
  }
  if (n > 3) {
    return 'long $log';
  }
  return log;
}

void main() {
  var count = 0;
  void bump() { count++; }
  void drop() { count -= 3; }
  bump();
  bump();
  bump();
  drop();
  bump();
  print('count $count');
  final List<int> seen = [];
  [4, 5, 6].forEach((x) => seen.add(x * 2));
  print('seen ${seen.length} ${seen[0]} ${seen[2]}');
  print('sums ${sumAll([1, 2, 3])} ${sumAll([10, 20])} ${sumAll([])}');
  print('trails ${trail(3)} ${trail(5)} ${trail(0)}.');
  var product = 1;
  var calls = 0;
  void times(int k) {
    product *= k;
    calls++;
  }
  times(2);
  times(3);
  product = product + 100;
  times(2);
  print('product $product calls $calls');
  final Map<String, int> tally = {};
  ['a', 'b', 'a'].forEach((w) {
    tally[w] = (tally[w] ?? 0) + 1;
  });
  print('tally ${tally['a']} ${tally['b']} ${tally.length}');
  var reads = 5;
  int peek() => reads;
  print('peek ${peek()} ${reads}');
  var n = 0;
  final add = (int by) {
    n += by;
    return n;
  };
  print('add ${add(2)} ${add(5)} $n');
}",
        "count 1\nseen 3 8 12\nsums 6 30 0\ntrails 012 long 01234 .\nproduct 212 calls 3\ntally 2 1 2\npeek 5 5\nadd 2 7 7\n",
    );
}

/// A typed map literal keeps its `Map<K, V>` type, so `m[k]` reads a `V?`
/// that prints as Dart prints it, and an expression-bodied callback that
/// stores into a captured `List` or `Map` keeps every store (#726,
/// [FLAVOR-DART-LOCAL-CELLS]).
#[test]
fn dart_typed_map_literals_and_lambda_index_writes_match_dart() {
    assert_flavored_output(
        "dart_lambda_index_writes",
        "dart",
        r"
void main() {
  final typed = <String, int>{};
  typed['x'] = (typed['x'] ?? 0) + 1;
  print(typed['x']);
  print(typed['missing']);
  final cache = <int, int>{};
  final colors = [10, 20, 30];
  [5, 6, 7].forEach((tone) => cache[tone] = colors[tone - 5]);
  print('${cache.length} ${cache[6]} ${cache[7]}');
  final names = <String, int>{};
  ['a', 'bb', 'a'].forEach((w) => names[w] = w.length);
  final hits = <String, int>{};
  ['x', 'y', 'x'].forEach((w) => hits[w] = (hits[w] ?? 0) + 1);
  print('${names.length} ${names['bb']} ${hits['x']} ${hits['y']}');
  final List<int> sq = [0, 0, 0];
  [0, 1, 2].forEach((i) => sq[i] = i * i);
  print(sq);
}",
        "1\nnull\n3 20 30\n2 2 2 1\n[0, 1, 4]\n",
    );
}

/// #713: a method whose `else if` chain returns a field kept the field's type
/// through the join; the codegen used to read the `double` back as `i64`.
#[test]
fn dart_methods_returning_fields_from_else_if_chains_keep_their_types() {
    assert_flavored_output(
        "dart_else_if_field_returns",
        "dart",
        r"
class Curve {
  final double low;
  final double high;
  final String name;
  Curve(this.low, this.high, this.name);
  double pick(double level) {
    if (level <= -1.0) {
      return low;
    } else if (level < 0.0) {
      return high;
    }
    return low + high;
  }
  String label(int tier) {
    if (tier == 0) {
      return name;
    } else if (tier == 1) {
      return '$name+';
    } else if (tier == 2) {
      return 'top';
    }
    return '?';
  }
}
void main() {
  final c = Curve(1.5, 2.25, 'soft');
  print('${c.pick(-2.0)} ${c.pick(-0.5)} ${c.pick(0.5)}');
  print('${c.label(0)} ${c.label(1)} ${c.label(2)} ${c.label(9)}');
}",
        "1.5 2.25 3.75\nsoft soft+ top ?\n",
    );
}

/// [FLAVOR-DART-COLLECTION-WRITES] Evaluate Map arguments once per call.
#[test]
fn dart_map_mutators_and_visitors_evaluate_arguments_once() {
    assert_flavored_output(
        "dart_map_single_evaluation",
        "dart",
        r"
String key() {
  print('key');
  return 'x';
}
int Function() initializer() {
  print('make initializer');
  return () { print('insert'); return 7; };
}
void Function(String, int) visitor() {
  print('make visitor');
  return (k, v) => print(v);
}
Map<String, int> emptyMap() {
  print('make map');
  return <String, int>{};
}
void main() {
  emptyMap().forEach(visitor());
  var values = <String, int>{};
  values.putIfAbsent(key(), initializer());
  values.putIfAbsent(key(), initializer());
  values['z'] = 7;
  values.forEach(visitor());
}
",
        "make map\nmake visitor\nkey\nmake initializer\ninsert\nkey\nmake initializer\nmake visitor\n7\n7\n",
    );
}
